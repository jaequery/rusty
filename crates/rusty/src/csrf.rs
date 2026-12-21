//! Cross-site request forgery protection for Server Actions.
//!
//! An action runs only when the post comes from this site:
//!
//! 1. **Fetch metadata.** `Sec-Fetch-Site`, when the browser sends it, must be
//!    `same-origin` (or `none`: typed by the user). `cross-site` and `same-site` (a sibling
//!    subdomain, e.g. another app on a shared domain) are refused.
//! 2. **Origin.** `Origin`, when sent, must name this host (`Host`, or `X-Forwarded-Host`
//!    behind a proxy), or be listed in `RUSTY_ALLOWED_ORIGINS` (comma-separated origins).
//!    `Origin: null` is refused.
//! 3. **Token.** The form must carry `_rusty_csrf` (or the request the `x-rusty-csrf`
//!    header) matching the visitor's `__Host-rusty-csrf` cookie: a random 256-bit token,
//!    signed with `RUSTY_SECRET`. The field holds the token masked with a fresh one-time pad
//!    for every response, so compressed pages never repeat it. Compared in constant time.
//!
//! [`App`](crate::App) writes the hidden field into every `<form method="post">` whose
//! `action` stays on this site, in every HTML response (after the page cache: a cached page
//! never holds a token), and sets the cookie when the visitor has none. Forms posting to
//! another origin never get the token. Without `RUSTY_SECRET` (outside `rusty dev`) no token
//! can be checked, so actions fail closed with `403` (`RUSTY-E017`, `RUSTY-E095` logged).
//!
//! `#[action(csrf = false)]` turns all of this off for one action (webhooks); `route.rs`
//! handlers are never checked.

use crate::error::Error;
use crate::http::Request;
use crate::stream::StreamResponse;

/// The cookie holding the visitor's signed token.
pub const COOKIE_NAME: &str = "__Host-rusty-csrf";
/// The cookie name on a loopback host (`localhost`, `127.0.0.1`, `[::1]`): browsers refuse
/// `__Host-` (always `Secure`) cookies over plain `http://`, which `rusty dev` and local
/// previews use. Sent without `Secure` there.
pub const LOCAL_COOKIE_NAME: &str = "rusty-csrf";

/// Whether the request names only loopback hosts (local development over plain http). A
/// proxy that forwards `X-Forwarded-Host: example.com` to an app on `127.0.0.1` is not.
fn is_loopback(hosts: &[String]) -> bool {
    !hosts.is_empty()
        && hosts.iter().all(|h| {
            let name = match h.strip_prefix('[') {
                Some(v6) => v6.split(']').next().unwrap_or(""),
                None => h.split(':').next().unwrap_or(""),
            };
            name == "localhost"
                || name.ends_with(".localhost")
                || name
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

/// The token cookie's name for a request to `hosts`.
fn cookie_name(hosts: &[String]) -> &'static str {
    if is_loopback(hosts) {
        LOCAL_COOKIE_NAME
    } else {
        COOKIE_NAME
    }
}
/// The hidden form field carrying the masked token.
pub const FIELD: &str = "_rusty_csrf";
/// The request header that may carry the masked token instead (for `fetch`).
pub const HEADER: &str = "x-rusty-csrf";

fn reject(why: impl std::fmt::Display) -> Error {
    Error::new(
        403,
        format!("[RUSTY-E017] this form post was refused as cross-site: {why}"),
    )
}

/// Checks that `req` (a post to an action) comes from this site: fetch metadata, `Origin`
/// and the token (from `fields`, or the `x-rusty-csrf` header).
pub(crate) fn check(req: &Request, fields: &[(String, String)]) -> Result<(), Error> {
    check_origin(req)?;
    check_token(req, fields)
}

fn check_origin(req: &Request) -> Result<(), Error> {
    if let Some(site) = req.header_untracked("sec-fetch-site") {
        let site = site.trim().to_ascii_lowercase();
        if site != "same-origin" && site != "none" {
            return Err(reject(format!(
                "Sec-Fetch-Site is `{}`",
                site.escape_debug()
            )));
        }
    }
    if let Some(origin) = req.header_untracked("origin") {
        if !origin_allowed(origin, &hosts(req)) {
            return Err(reject(format!(
                "Origin `{}` is not this site (set RUSTY_ALLOWED_ORIGINS to allow another origin)",
                origin.escape_debug()
            )));
        }
    }
    Ok(())
}

/// This site's host names as the request names them: `Host` and `X-Forwarded-Host`
/// (lower case, without a default port).
fn hosts(req: &Request) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(h) = req.header_untracked("host") {
        out.push(normalize_host(h));
    }
    if let Some(h) = req.header_untracked("x-forwarded-host") {
        if let Some(first) = h.split(',').next() {
            out.push(normalize_host(first));
        }
    }
    out.retain(|h| !h.is_empty());
    out
}

fn normalize_host(h: &str) -> String {
    let h = h.trim().to_ascii_lowercase();
    h.strip_suffix(":443")
        .or_else(|| h.strip_suffix(":80"))
        .map(str::to_string)
        .unwrap_or(h)
}

fn origin_allowed(origin: &str, hosts: &[String]) -> bool {
    let origin = origin.trim().trim_end_matches('/');
    if let Some(list) = crate::config::config_var("RUSTY_ALLOWED_ORIGINS") {
        if list
            .split(',')
            .map(|o| o.trim().trim_end_matches('/'))
            .any(|o| !o.is_empty() && o.eq_ignore_ascii_case(origin))
        {
            return true;
        }
    }
    let lower = origin.to_ascii_lowercase();
    let Some(host) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return false;
    };
    if host.is_empty() || host.contains(['/', '@', '\\', '?', '#']) {
        return false;
    }
    hosts.iter().any(|h| *h == normalize_host(host))
}

#[cfg(feature = "sessions")]
fn check_token(req: &Request, fields: &[(String, String)]) -> Result<(), Error> {
    let keys = crate::secret::Keys::from_env().map_err(|e| {
        eprintln!("rusty: {}", e.message());
        reject("RUSTY_SECRET is not set or invalid, so the form token cannot be checked")
    })?;
    let name = cookie_name(&hosts(req));
    let expected =
        cookie_token(&keys, name, req.cookie_untracked(name).as_deref()).ok_or_else(|| {
            reject(format!(
                "the `{name}` cookie is missing or invalid; reload the page and submit again"
            ))
        })?;
    let sent = req
        .header_untracked(HEADER)
        .map(str::to_string)
        .or_else(|| {
            fields
                .iter()
                .find(|(k, _)| k == FIELD)
                .map(|(_, v)| v.clone())
        })
        .ok_or_else(|| reject("the form has no `_rusty_csrf` token"))?;
    let got = unmask(&sent).ok_or_else(|| reject("the form token is malformed"))?;
    if !constant_time_eq(&got, &expected) {
        return Err(reject("the form token does not match this visitor"));
    }
    Ok(())
}

#[cfg(not(feature = "sessions"))]
fn check_token(_req: &Request, _fields: &[(String, String)]) -> Result<(), Error> {
    Err(reject(
        "form tokens need the `sessions` feature of the rusty crate",
    ))
}

#[cfg(feature = "sessions")]
use token::{constant_time_eq, cookie_token, unmask};

#[cfg(feature = "sessions")]
mod token {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;

    use crate::secret::{random_bytes, Keys};

    pub(super) type Token = [u8; 32];

    /// The visitor's token, if the cookie carries one signed under `RUSTY_SECRET`.
    pub(super) fn cookie_token(keys: &Keys, name: &str, cookie: Option<&str>) -> Option<Token> {
        let value = keys.verify(name, cookie?)?;
        URL_SAFE_NO_PAD.decode(value).ok()?.try_into().ok()
    }

    /// A new token and the cookie value carrying it.
    pub(super) fn new_token(keys: &Keys, name: &str) -> (Token, String) {
        let token: Token = random_bytes();
        let value = keys.sign(name, &URL_SAFE_NO_PAD.encode(token));
        (token, value)
    }

    /// The token XOR a fresh pad, with the pad: base64url of `pad || pad ^ token`.
    pub(super) fn mask(token: &Token) -> String {
        let pad: Token = random_bytes();
        let mut out = Vec::with_capacity(64);
        out.extend_from_slice(&pad);
        out.extend(pad.iter().zip(token).map(|(p, t)| p ^ t));
        URL_SAFE_NO_PAD.encode(out)
    }

    pub(super) fn unmask(masked: &str) -> Option<Token> {
        let bytes = URL_SAFE_NO_PAD.decode(masked.trim()).ok()?;
        if bytes.len() != 64 {
            return None;
        }
        let mut token = [0u8; 32];
        for (i, t) in token.iter_mut().enumerate() {
            *t = bytes[i] ^ bytes[32 + i];
        }
        Some(token)
    }

    pub(super) fn constant_time_eq(a: &Token, b: &Token) -> bool {
        let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
        std::hint::black_box(diff) == 0
    }
}

// ------------------------------------------------------------------ injection

/// What the response side needs from the request: the visitor's cookie and this site's hosts.
#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
pub(crate) struct Ctx {
    cookie: Option<String>,
    hosts: Vec<String>,
}

pub(crate) fn context(req: &Request) -> Ctx {
    let hosts = hosts(req);
    Ctx {
        cookie: req.cookie_untracked(cookie_name(&hosts)),
        hosts,
    }
}

/// Writes the token field into the post forms of an HTML response, and sets the cookie
/// when the visitor has none (and the page has a form, or is streamed and may get one).
#[cfg(feature = "sessions")]
pub(crate) fn apply(ctx: Ctx, response: StreamResponse) -> StreamResponse {
    use crate::cookie::Cookie;
    use crate::stream::BodyStream;
    use futures_util::StreamExt;

    let (head, body) = response.into_parts();
    let rebuild = |head, body| match body {
        Some(body) => StreamResponse::streaming(head, body),
        None => StreamResponse::full(head),
    };
    let is_html = head
        .header_value("content-type")
        .is_some_and(|t| t.starts_with("text/html"));
    if !is_html || (body.is_none() && head.body_bytes().is_empty()) {
        return rebuild(head, body);
    }
    let Ok(keys) = crate::secret::Keys::from_env() else {
        return rebuild(head, body);
    };
    let name = cookie_name(&ctx.hosts);
    let (token, new_cookie) = match token::cookie_token(&keys, name, ctx.cookie.as_deref()) {
        Some(token) => (token, None),
        None => {
            let (token, value) = token::new_token(&keys, name);
            (token, Some(value))
        }
    };
    let input = format!(
        "<input type=\"hidden\" name=\"{FIELD}\" value=\"{}\">",
        token::mask(&token)
    );
    let finish = |mut head: crate::http::Response| {
        if let Some(value) = new_cookie.clone() {
            let cookie = Cookie::new(name, value);
            // Plain http on a loopback host: a `Secure` cookie would be refused.
            let cookie = if name == LOCAL_COOKIE_NAME {
                cookie.secure(false)
            } else {
                cookie
            };
            head = head.set_cookie(cookie);
        }
        if head.header_value("cache-control").is_none() {
            head = head.header("cache-control", "private");
        }
        head
    };
    match body {
        None => {
            let html = head.body_text();
            match inject(&html, &input, &ctx.hosts) {
                Some(html) => StreamResponse::full(finish(head).body(html)),
                None => StreamResponse::full(head),
            }
        }
        Some(mut inner) => {
            let hosts = ctx.hosts;
            let wrapped = BodyStream::new(move |sink| async move {
                while let Some(chunk) = inner.next().await {
                    let text = String::from_utf8_lossy(&chunk).into_owned();
                    sink.push(inject(&text, &input, &hosts).unwrap_or(text));
                }
            });
            StreamResponse::streaming(finish(head), wrapped)
        }
    }
}

#[cfg(not(feature = "sessions"))]
pub(crate) fn apply(_ctx: Ctx, response: StreamResponse) -> StreamResponse {
    response
}

/// `html` with `input` inserted right after the start tag of every `<form method="post">`
/// whose `action` stays on this site; `None` when there is no such form. Skips comments
/// and the raw text of `<script>`, `<style>`, `<textarea>` and `<title>`, and reads
/// attribute values with their quotes, so markup inside them is never taken for a form.
#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
pub(crate) fn inject(html: &str, input: &str, hosts: &[String]) -> Option<String> {
    let b = html.as_bytes();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    while let Some(off) = b[i..].iter().position(|&c| c == b'<') {
        i += off;
        if b[i..].starts_with(b"<!--") {
            i = find_from(b, b"-->", i + 4).map_or(b.len(), |e| e + 3);
            continue;
        }
        let start = i + 1;
        if start >= b.len() || !b[start].is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let mut j = start;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'-') {
            j += 1;
        }
        let name = html[start..j].to_ascii_lowercase();
        let (end, attrs) = parse_attrs(html, j);
        match name.as_str() {
            "script" | "style" | "textarea" | "title" => {
                let close = format!("</{name}");
                i = find_ci(b, close.as_bytes(), end).unwrap_or(b.len());
                continue;
            }
            "form" if end <= b.len() && posts_here(&attrs, hosts) => {
                let o = out.get_or_insert_with(|| String::with_capacity(html.len() + 128));
                o.push_str(&html[copied..end]);
                o.push_str(input);
                copied = end;
            }
            _ => {}
        }
        i = end;
    }
    out.map(|mut o| {
        o.push_str(&html[copied..]);
        o
    })
}

/// The attributes of a start tag whose name ends at `from`, and the index just past its `>`.
#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
fn parse_attrs(html: &str, from: usize) -> (usize, Vec<(String, String)>) {
    let b = html.as_bytes();
    let mut attrs = Vec::new();
    let mut k = from;
    loop {
        while k < b.len() && (b[k].is_ascii_whitespace() || b[k] == b'/') {
            k += 1;
        }
        if k >= b.len() {
            return (b.len(), attrs);
        }
        if b[k] == b'>' {
            return (k + 1, attrs);
        }
        let name_start = k;
        while k < b.len() && !b[k].is_ascii_whitespace() && !matches!(b[k], b'=' | b'>' | b'/') {
            k += 1;
        }
        let name = html[name_start..k].to_ascii_lowercase();
        while k < b.len() && b[k].is_ascii_whitespace() {
            k += 1;
        }
        let mut value = String::new();
        if k < b.len() && b[k] == b'=' {
            k += 1;
            while k < b.len() && b[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < b.len() && (b[k] == b'"' || b[k] == b'\'') {
                let quote = b[k];
                let vstart = k + 1;
                k = vstart;
                while k < b.len() && b[k] != quote {
                    k += 1;
                }
                value = html[vstart..k.min(b.len())].to_string();
                k += 1;
            } else {
                let vstart = k;
                while k < b.len() && !b[k].is_ascii_whitespace() && b[k] != b'>' {
                    k += 1;
                }
                value = html[vstart..k].to_string();
            }
        }
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
}

/// Whether a form with `attrs` posts to this site (the first of a repeated attribute wins,
/// as in browsers).
#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
fn posts_here(attrs: &[(String, String)], hosts: &[String]) -> bool {
    let attr = |n: &str| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    attr("method").is_some_and(|m| m.trim().eq_ignore_ascii_case("post"))
        && same_origin_action(attr("action").unwrap_or(""), hosts)
}

/// Whether a form `action` resolves to this origin. Anything unclear counts as another
/// origin (no token): `//host`, `/\host`, a scheme, or an `&` (a character reference could
/// hide `:` or `/`) before the query.
#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
fn same_origin_action(action: &str, hosts: &[String]) -> bool {
    // URL parsing drops tabs and newlines anywhere and trims spaces and controls.
    let a: String = action
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let a = a.trim_matches(|c: char| c <= ' ');
    if a.is_empty() || a.starts_with('?') || a.starts_with('#') {
        return true;
    }
    let path_end = a.find(['?', '#']).unwrap_or(a.len());
    if a[..path_end].contains('&') || a.starts_with('\\') {
        return false;
    }
    if let Some(rest) = a.strip_prefix('/') {
        return !(rest.starts_with('/') || rest.starts_with('\\'));
    }
    let lower = a.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        let host = &rest[..rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len())];
        return !host.is_empty()
            && !host.contains('@')
            && hosts.iter().any(|h| *h == normalize_host(host));
    }
    let first = a.find(['/', '?', '#']).unwrap_or(a.len());
    !a[..first].contains(':')
}

#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
fn find_from(b: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    (from..=b.len().checked_sub(needle.len())?).find(|&i| b[i..].starts_with(needle))
}

#[cfg_attr(not(feature = "sessions"), allow(dead_code))]
fn find_ci(b: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    (from..=b.len().checked_sub(needle.len())?)
        .find(|&i| b[i..i + needle.len()].eq_ignore_ascii_case(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: &str = "<input type=\"hidden\" name=\"_rusty_csrf\" value=\"T\">";

    fn hosts() -> Vec<String> {
        vec!["example.com".to_string()]
    }

    #[test]
    fn injects_into_same_origin_post_forms_only() {
        let html = r#"<form method="post"><input name=a></form><form><b></b></form><FORM METHOD=POST action='/x?a=1&amp;b=2'>"#;
        let out = inject(html, IN, &hosts()).unwrap();
        assert_eq!(out.matches(IN).count(), 2, "{out}");
        assert!(out.starts_with(&format!("<form method=\"post\">{IN}<input")));
        for external in [
            "https://evil.com/x",
            "//evil.com/x",
            "/\\evil.com",
            "\\\\evil.com",
            "https&#58;//evil.com",
            "/&#47;evil.com",
            "javascript:alert(1)",
            "https://example.com@evil.com/",
            " \t//evil.com",
            "/\n/evil.com",
            "http:evil.com",
        ] {
            let html = format!("<form method=post action=\"{external}\"></form>");
            assert_eq!(inject(&html, IN, &hosts()), None, "{external}");
        }
        for local in [
            "",
            "?/create",
            "/items",
            "items/new",
            "https://EXAMPLE.com/x",
            "http://example.com:443/",
        ] {
            let html = format!("<form method=post action=\"{local}\"></form>");
            assert!(inject(&html, IN, &hosts()).is_some(), "{local}");
        }
    }

    #[test]
    fn skips_raw_text_comments_and_attribute_values() {
        for html in [
            "<script>let s = '<form method=post>';</script>",
            "<!-- <form method=post> -->",
            "<textarea><form method=post></textarea>",
            "<div title=\"<form method=post>\"></div>",
            "<form method=get></form>",
        ] {
            assert_eq!(inject(html, IN, &hosts()), None, "{html}");
        }
        let html = "<script>x</SCRIPT><form method=post>";
        assert!(inject(html, IN, &hosts()).unwrap().ends_with(IN));
    }

    #[test]
    fn loopback_hosts_use_the_local_cookie() {
        for h in [
            "localhost:3000",
            "127.0.0.1:8787",
            "[::1]:3000",
            "app.localhost",
        ] {
            assert_eq!(cookie_name(&[normalize_host(h)]), LOCAL_COOKIE_NAME, "{h}");
        }
        for h in [
            "example.com",
            "localhost.example.com",
            "128.0.0.1",
            "evil-localhost.com",
        ] {
            assert_eq!(cookie_name(&[normalize_host(h)]), COOKIE_NAME, "{h}");
        }
        assert_eq!(cookie_name(&[]), COOKIE_NAME);
        let proxied = [
            normalize_host("127.0.0.1:3000"),
            normalize_host("example.com"),
        ];
        assert_eq!(cookie_name(&proxied), COOKIE_NAME);
    }

    #[test]
    fn origins() {
        let h = hosts();
        assert!(origin_allowed("https://example.com", &h));
        assert!(origin_allowed("http://EXAMPLE.com:80", &h));
        assert!(!origin_allowed("https://evil.com", &h));
        assert!(!origin_allowed("null", &h));
        assert!(!origin_allowed("https://example.com.evil.com", &h));
        assert!(!origin_allowed("https://evil.com@example.com", &h));
    }

    #[cfg(feature = "sessions")]
    #[test]
    fn masks_round_trip() {
        let t = [7u8; 32];
        let a = token::mask(&t);
        let b = token::mask(&t);
        assert_ne!(a, b);
        assert_eq!(token::unmask(&a), Some(t));
        assert_eq!(token::unmask("short"), None);
        assert!(token::constant_time_eq(&t, &t));
        assert!(!token::constant_time_eq(&t, &[8u8; 32]));
    }
}

/// For `rusty::test`: the token cookie for a request to `host` and a masked token for it.
/// Reuses the visitor's cookie when it verifies (`existing`), else mints one: returns the
/// cookie name, the new cookie value (when minted) and the masked token to send. `None`
/// when `RUSTY_SECRET` is not usable.
#[cfg(all(feature = "test", feature = "sessions", not(target_arch = "wasm32")))]
pub(crate) fn test_token(
    host: &str,
    existing: impl Fn(&str) -> Option<String>,
) -> Option<(&'static str, Option<String>, String)> {
    let keys = crate::secret::Keys::from_env().ok()?;
    let name = cookie_name(&[normalize_host(host)]);
    let (token, minted) = match token::cookie_token(&keys, name, existing(name).as_deref()) {
        Some(token) => (token, None),
        None => {
            let (token, value) = token::new_token(&keys, name);
            (token, Some(value))
        }
    };
    Some((name, minted, token::mask(&token)))
}
