//! `rusty::test`: test a Rusty app in process, through its real routes (feature `test`).
//!
//! ```ignore
//! // tests/app.rs: add `rusty = { ..., features = ["test"] }` under [dev-dependencies]
//! // and `tokio = { version = "1", features = ["macros", "rt"] }`.
//! use my_app::app;
//!
//! #[tokio::test]
//! async fn home_page_renders() {
//!     let app = rusty::test::app(app());
//!     let res = app.get("/").await;
//!     res.assert_status(200).assert_contains("Welcome");
//!     assert_eq!(res.select("h1").text(), "Welcome");
//!     rusty::assert_snapshot!(res);
//! }
//! ```
//!
//! * [`app`] wraps the generated `app()` in a [`TestApp`]: a client with a cookie jar
//!   (sessions persist across its requests). [`TestApp::get`], [`TestApp::post`], ...
//!   return a [`TestRequest`] to refine (`.json(&v)`, `.form(&[..])`, `.header(..)`,
//!   `.cookie(..)`, `.follow_redirects()`) and `.await`.
//! * Requests go through [`App::handle_stream`] (middleware, page cache, streaming) and
//!   streamed pages are collected in full. Nothing listens on a port: a request takes
//!   microseconds.
//! * `POST`/`PUT`/`PATCH`/`DELETE` carry a valid CSRF token for Server Actions, the way a
//!   page of the app would post (`.without_csrf()` to test the refusal). [`app`] sets a
//!   fixed test `RUSTY_SECRET` for the process when none is set.
//! * [`TestResponse`] has assertions with readable failures (`RUSTY-E132`), CSS selector
//!   queries ([`TestResponse::select`]), [`TestResponse::json`] and
//!   [`TestResponse::markdown`]; [`assert_snapshot!`](crate::assert_snapshot) compares
//!   normalized HTML with `tests/snapshots/` (`RUSTY-E131`).
//! * With feature `db`, [`db()`] gives the test a fresh in-memory SQLite database with
//!   `migrations/` applied, which `rusty::db::db()` returns on the test's thread.
//!
//! The kit needs no async runtime of its own; use `#[tokio::test]` (any executor works).

mod html;
#[doc(hidden)]
pub mod snapshot;

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::app::App;
use crate::http::{Method, Request, Response};

pub use snapshot::Snapshot;

/// The `RUSTY_SECRET` that [`app`] sets when the process has none.
pub const TEST_SECRET: &str = "rusty-test-secret-not-for-production-0123456789";

/// The `Host` test requests carry unless [`TestApp::host`] changes it.
pub const DEFAULT_HOST: &str = "localhost";

/// How many redirects [`TestRequest::follow_redirects`] follows before it gives up.
pub const MAX_REDIRECTS: usize = 10;

/// Wraps an [`App`] (usually the generated `app()`) in a test client.
///
/// Sets `RUSTY_SECRET` to [`TEST_SECRET`] for the whole test process when it is not set, so
/// signed cookies, sessions and CSRF tokens work.
pub fn app(app: App) -> TestApp {
    static SECRET: std::sync::Once = std::sync::Once::new();
    SECRET.call_once(|| {
        if crate::config::config_var("RUSTY_SECRET").is_none() {
            std::env::set_var("RUSTY_SECRET", TEST_SECRET);
        }
    });
    TestApp {
        app: Arc::new(app),
        jar: Arc::new(Mutex::new(Vec::new())),
        host: DEFAULT_HOST.into(),
    }
}

/// A test client for one app: sends requests in process and keeps a cookie jar.
///
/// Clones share the app and the jar.
#[derive(Clone)]
pub struct TestApp {
    app: Arc<App>,
    jar: Arc<Mutex<Vec<(String, String)>>>,
    host: String,
}

impl TestApp {
    /// A `GET` request.
    pub fn get(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::Get, uri)
    }

    /// A `HEAD` request.
    pub fn head(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::Head, uri)
    }

    /// A `POST` request.
    pub fn post(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::Post, uri)
    }

    /// A `PUT` request.
    pub fn put(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::Put, uri)
    }

    /// A `PATCH` request.
    pub fn patch(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::Patch, uri)
    }

    /// A `DELETE` request.
    pub fn delete(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::Delete, uri)
    }

    /// A request with any method.
    pub fn request(&self, method: Method, uri: &str) -> TestRequest<'_> {
        TestRequest {
            client: self,
            method,
            uri: uri.to_string(),
            headers: Vec::new(),
            cookies: Vec::new(),
            body: Vec::new(),
            form: None,
            csrf: true,
            follow: false,
        }
    }

    /// Sends this `Host` header (default `localhost`). A non-loopback host makes the CSRF
    /// cookie `__Host-rusty-csrf` instead of `rusty-csrf`, as in production.
    pub fn host(mut self, host: &str) -> Self {
        self.host = host.to_string();
        self
    }

    /// The wrapped app.
    pub fn inner(&self) -> &App {
        &self.app
    }

    /// The value of a cookie in the jar, decoded like [`Request::cookie`].
    pub fn cookie(&self, name: &str) -> Option<String> {
        let jar = lock(&self.jar);
        let (k, v) = jar.iter().find(|(k, _)| k == name)?;
        crate::cookie::parse([format!("{k}={v}").as_str()])
            .into_iter()
            .next()
            .map(|(_, v)| v)
    }

    /// The names of the cookies in the jar.
    pub fn cookie_names(&self) -> Vec<String> {
        lock(&self.jar).iter().map(|(k, _)| k.clone()).collect()
    }

    /// Puts a cookie in the jar (its value as sent on the wire), for every later request.
    pub fn set_cookie(&self, name: &str, value: &str) {
        let mut jar = lock(&self.jar);
        jar.retain(|(k, _)| k != name);
        jar.push((name.to_string(), value.to_string()));
    }

    /// Empties the jar: the next request is a new visitor.
    pub fn clear_cookies(&self) {
        lock(&self.jar).clear();
    }

    /// Stores the `Set-Cookie` headers of a response; an expired cookie is removed.
    fn store_cookies(&self, res: &Response) {
        let mut jar = lock(&self.jar);
        for header in res.header_values("set-cookie") {
            let mut parts = header.split(';');
            let Some((name, value)) = parts.next().and_then(|p| p.split_once('=')) else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            let expired = parts.any(|attr| {
                let attr = attr.trim().to_ascii_lowercase();
                attr.strip_prefix("max-age=")
                    .is_some_and(|n| n.trim().parse::<i64>().is_ok_and(|n| n <= 0))
                    || attr.ends_with("1970 00:00:00 gmt")
            });
            jar.retain(|(k, _)| k != name);
            if !expired {
                jar.push((name.to_string(), value.to_string()));
            }
        }
    }

    fn cookie_header(&self, extra: &[(String, String)]) -> Option<String> {
        let jar = lock(&self.jar);
        let mut pairs: Vec<String> = jar
            .iter()
            .filter(|(k, _)| !extra.iter().any(|(e, _)| e == k))
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        pairs.extend(extra.iter().map(|(k, v)| format!("{k}={v}")));
        (!pairs.is_empty()).then(|| pairs.join("; "))
    }

    /// The masked CSRF token for a post (minting the visitor's token cookie when the jar
    /// has none). `None` without a usable `RUSTY_SECRET` or the `sessions` feature.
    fn csrf_token(&self) -> Option<String> {
        #[cfg(feature = "sessions")]
        {
            let (name, minted, masked) = crate::csrf::test_token(&self.host, |name| {
                lock(&self.jar)
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
            })?;
            if let Some(value) = minted {
                self.set_cookie(name, &value);
            }
            Some(masked)
        }
        #[cfg(not(feature = "sessions"))]
        None
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A request being built: refine it, then `.await` it for a [`TestResponse`].
#[must_use = "a test request does nothing until it is awaited"]
pub struct TestRequest<'a> {
    client: &'a TestApp,
    method: Method,
    uri: String,
    headers: Vec<(String, String)>,
    cookies: Vec<(String, String)>,
    body: Vec<u8>,
    form: Option<Vec<(String, String)>>,
    csrf: bool,
    follow: bool,
}

impl<'a> TestRequest<'a> {
    /// Adds a header.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// Sends a cookie with this request only (the jar is not changed). Use
    /// [`TestApp::set_cookie`] for every request.
    pub fn cookie(mut self, name: &str, value: &str) -> Self {
        self.cookies.push((name.to_string(), value.to_string()));
        self
    }

    /// A JSON body (`content-type: application/json`).
    pub fn json<T: Serialize + ?Sized>(mut self, value: &T) -> Self {
        self.body =
            serde_json::to_vec(value).expect("[RUSTY-E132] the JSON body does not serialize");
        self.form = None;
        self.set_content_type("application/json")
    }

    /// An urlencoded form body, as a browser posts `<form method="post">`. A Server Action
    /// gets the `_rusty_csrf` field the page's form would carry.
    pub fn form<K: AsRef<str>, V: AsRef<str>>(mut self, fields: &[(K, V)]) -> Self {
        self.form = Some(
            fields
                .iter()
                .map(|(k, v)| (k.as_ref().to_string(), v.as_ref().to_string()))
                .collect(),
        );
        self.set_content_type("application/x-www-form-urlencoded")
    }

    /// A raw body (set `content-type` with [`TestRequest::header`]).
    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self.form = None;
        self
    }

    /// Follows redirects (`301`, `302`, `303`, `307`, `308` to this site, up to
    /// [`MAX_REDIRECTS`]) and returns the last response. `303` (and `301`/`302` after a
    /// post) continue as `GET`, like a browser.
    pub fn follow_redirects(mut self) -> Self {
        self.follow = true;
        self
    }

    /// Sends no CSRF token: tests that a cross-site post is refused (`403`, `RUSTY-E017`).
    pub fn without_csrf(mut self) -> Self {
        self.csrf = false;
        self
    }

    fn set_content_type(mut self, value: &str) -> Self {
        self.headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));
        self.headers.push(("content-type".into(), value.into()));
        self
    }

    /// Sends the request (what `.await` does).
    pub async fn send(self) -> TestResponse {
        let client = self.client;
        let mut method = self.method;
        let mut uri = self.uri;
        let mut headers = self.headers;
        let mut body = self.body;
        let mut form = self.form;
        let mut redirects = Vec::new();
        loop {
            let unsafe_method = !matches!(method, Method::Get | Method::Head | Method::Options);
            let token = (self.csrf && unsafe_method)
                .then(|| client.csrf_token())
                .flatten();
            let mut req_body = body.clone();
            if let Some(fields) = &form {
                let mut pairs: Vec<(String, String)> = fields.clone();
                if let Some(token) = &token {
                    if !pairs.iter().any(|(k, _)| k == crate::csrf::FIELD) {
                        pairs.insert(0, (crate::csrf::FIELD.to_string(), token.clone()));
                    }
                }
                req_body = urlencode(&pairs).into_bytes();
            }
            let mut req = Request::new(method.clone(), &uri).with_body(req_body);
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
                req = req.with_header("host", client.host.clone());
            }
            for (k, v) in &headers {
                req = req.with_header(k.clone(), v.clone());
            }
            if let (Some(token), None) = (&token, &form) {
                req = req.with_header(crate::csrf::HEADER, token.clone());
            }
            if let Some(cookie) = client.cookie_header(&self.cookies) {
                req = req.with_header("cookie", cookie);
            }
            let res = client.app.handle_stream(req).await.collect().await;
            client.store_cookies(&res);
            let label = format!("{method} {uri}");
            let location = res.header_value("location").map(str::to_string);
            let status = res.status_code();
            let next = location
                .filter(|_| self.follow && matches!(status, 301 | 302 | 303 | 307 | 308))
                .and_then(|loc| same_site_path(&loc, &client.host));
            let Some(next) = next else {
                return TestResponse::new(label, res, redirects);
            };
            if redirects.len() >= MAX_REDIRECTS {
                panic!(
                    "[RUSTY-E132] {label}: more than {MAX_REDIRECTS} redirects (last to `{next}`); is there a redirect loop?\n  redirects: {}",
                    redirects.join(" -> ")
                );
            }
            redirects.push(format!("{status} {next}"));
            if status == 303 || (matches!(status, 301 | 302) && method == Method::Post) {
                if method != Method::Head {
                    method = Method::Get;
                }
                body.clear();
                form = None;
                headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));
            }
            uri = next;
        }
    }
}

impl<'a> IntoFuture for TestRequest<'a> {
    type Output = TestResponse;
    type IntoFuture = Pin<Box<dyn Future<Output = TestResponse> + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

/// `/path?q` for a `Location` on this site; `None` for another site.
fn same_site_path(location: &str, host: &str) -> Option<String> {
    if location.starts_with('/') && !location.starts_with("//") {
        return Some(location.to_string());
    }
    let rest = location
        .strip_prefix("http://")
        .or_else(|| location.strip_prefix("https://"))?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    authority
        .eq_ignore_ascii_case(host)
        .then(|| path.to_string())
}

fn urlencode(pairs: &[(String, String)]) -> String {
    let enc = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(b as char)
                }
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    };
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// A response to a test request, with assertions. Derefs to [`Response`]
/// (`status_code`, `header_value`, `header_values`, `body_text`, ...).
#[derive(Clone, Debug)]
pub struct TestResponse {
    label: String,
    response: Response,
    redirects: Vec<String>,
}

impl std::ops::Deref for TestResponse {
    type Target = Response;
    fn deref(&self) -> &Response {
        &self.response
    }
}

impl TestResponse {
    fn new(label: String, response: Response, redirects: Vec<String>) -> Self {
        TestResponse {
            label,
            response,
            redirects,
        }
    }

    /// The status code.
    pub fn status(&self) -> u16 {
        self.response.status_code()
    }

    /// A header value, matched case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.response.header_value(name)
    }

    /// The body as text.
    pub fn text(&self) -> String {
        self.response.body_text()
    }

    /// The redirects followed to get here (`"303 /done"`), when
    /// [`TestRequest::follow_redirects`] was used.
    pub fn redirects(&self) -> &[String] {
        &self.redirects
    }

    /// The response, without the test helpers.
    pub fn into_inner(self) -> Response {
        self.response
    }

    /// The body parsed as JSON; panics (`RUSTY-E132`) when it does not parse as `T`.
    pub fn json<T: DeserializeOwned>(&self) -> T {
        serde_json::from_slice(self.response.body_bytes()).unwrap_or_else(|e| {
            self.fail(&format!(
                "the body is not JSON of the expected type: {e}\n  body: {}",
                excerpt(&self.text(), 400)
            ))
        })
    }

    /// The page as Markdown (what `Accept: text/markdown` would return).
    pub fn markdown(&self) -> String {
        crate::markdown::html_to_markdown(&self.text())
    }

    /// The elements matching a CSS selector (see [`Selection`]). Panics with `RUSTY-E133`
    /// when the selector is not supported.
    pub fn select(&self, selector: &str) -> Selection {
        let parsed = html::Selector::parse(selector)
            .unwrap_or_else(|e| panic!("[RUSTY-E133] invalid CSS selector `{selector}`: {e}"));
        let doc = Arc::new(html::Document::parse(&self.text()));
        let ids = doc.select(&parsed);
        Selection {
            doc,
            ids,
            selector: selector.to_string(),
            label: self.label.clone(),
        }
    }

    /// Panics (`RUSTY-E132`) unless the status is `status`.
    #[track_caller]
    pub fn assert_status(&self, status: u16) -> &Self {
        if self.status() != status {
            let location = self
                .header("location")
                .map(|l| format!("\n  location: {l}"))
                .unwrap_or_default();
            self.fail(&format!(
                "expected status {status}, got {}{location}\n  body: {}",
                self.status(),
                self.body_excerpt()
            ));
        }
        self
    }

    /// Panics (`RUSTY-E132`) unless the header `name` is `value`.
    #[track_caller]
    pub fn assert_header(&self, name: &str, value: &str) -> &Self {
        let got = self.response.header_values(name);
        if !got.contains(&value) {
            let got = if got.is_empty() {
                "it is not set".to_string()
            } else {
                format!(
                    "got {}",
                    got.iter()
                        .map(|v| format!("`{v}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            self.fail(&format!("expected header `{name}: {value}`, {got}"));
        }
        self
    }

    /// Panics (`RUSTY-E132`) unless the body contains `needle`.
    #[track_caller]
    pub fn assert_contains(&self, needle: &str) -> &Self {
        let body = self.text();
        if !body.contains(needle) {
            self.fail(&format!(
                "the body does not contain `{needle}`\n{}",
                closest(&body, needle)
            ));
        }
        self
    }

    /// Panics (`RUSTY-E132`) if the body contains `needle`.
    #[track_caller]
    pub fn assert_not_contains(&self, needle: &str) -> &Self {
        let body = self.text();
        if let Some(at) = body.find(needle) {
            self.fail(&format!(
                "the body contains `{needle}`:\n  {}",
                around(&body, at, needle.len())
            ));
        }
        self
    }

    /// Panics (`RUSTY-E132`) unless the response redirects (`3xx`) to `location`.
    #[track_caller]
    pub fn assert_redirect(&self, location: &str) -> &Self {
        if !(300..400).contains(&self.status()) || self.header("location") != Some(location) {
            self.fail(&format!(
                "expected a redirect to `{location}`, got status {} with location {:?}",
                self.status(),
                self.header("location")
            ));
        }
        self
    }

    /// The body for a failure message: HTML pages as Markdown (their text, without `<head>`).
    fn body_excerpt(&self) -> String {
        let html = self
            .header("content-type")
            .is_some_and(|t| t.starts_with("text/html"));
        if html {
            excerpt(&self.markdown(), 600)
        } else {
            excerpt(&self.text(), 600)
        }
    }

    #[track_caller]
    fn fail(&self, message: &str) -> ! {
        panic!("[RUSTY-E132] {}: {message}", self.label)
    }
}

/// The elements a CSS selector matched in a response (see [`TestResponse::select`]).
#[derive(Clone)]
pub struct Selection {
    doc: Arc<html::Document>,
    ids: Vec<usize>,
    selector: String,
    label: String,
}

impl std::fmt::Debug for Selection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.ids.iter().map(|&id| self.doc.outer_html(id)))
            .finish()
    }
}

impl Selection {
    /// How many elements matched.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Whether nothing matched.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Whether something matched.
    pub fn exists(&self) -> bool {
        !self.ids.is_empty()
    }

    /// The first match's text, whitespace collapsed. Panics (`RUSTY-E132`) when nothing
    /// matched, listing the page's elements.
    #[track_caller]
    pub fn text(&self) -> String {
        self.doc.text(self.first())
    }

    /// Every match's text, whitespace collapsed.
    pub fn texts(&self) -> Vec<String> {
        self.ids.iter().map(|&id| self.doc.text(id)).collect()
    }

    /// An attribute of the first match (decoded). Panics when nothing matched.
    #[track_caller]
    pub fn attr(&self, name: &str) -> Option<String> {
        self.doc.attr(self.first(), name).map(str::to_string)
    }

    /// The attribute `name` of every match that has it.
    pub fn attrs(&self, name: &str) -> Vec<String> {
        self.ids
            .iter()
            .filter_map(|&id| self.doc.attr(id, name).map(str::to_string))
            .collect()
    }

    /// The first match's markup. Panics when nothing matched.
    #[track_caller]
    pub fn html(&self) -> String {
        self.doc.outer_html(self.first())
    }

    /// The markup inside the first match. Panics when nothing matched.
    #[track_caller]
    pub fn inner_html(&self) -> String {
        self.doc.inner_html(self.first())
    }

    /// Panics (`RUSTY-E132`) unless exactly `count` elements matched.
    #[track_caller]
    pub fn assert_count(&self, count: usize) -> &Self {
        if self.len() != count {
            panic!(
                "[RUSTY-E132] {}: expected {count} element(s) matching `{}`, found {}{}",
                self.label,
                self.selector,
                self.len(),
                self.listing()
            );
        }
        self
    }

    /// Panics (`RUSTY-E132`, with a diff) unless the first match's text is `expected`.
    #[track_caller]
    pub fn assert_text(&self, expected: &str) -> &Self {
        let got = self.text();
        if got != expected {
            panic!(
                "[RUSTY-E132] {}: the text of `{}` differs\n{}",
                self.label,
                self.selector,
                snapshot::diff(expected, &got)
            );
        }
        self
    }

    #[track_caller]
    fn first(&self) -> usize {
        match self.ids.first() {
            Some(&id) => id,
            None => panic!(
                "[RUSTY-E132] {}: no element matches `{}`; the page has:\n{}",
                self.label,
                self.selector,
                self.doc.outline(40)
            ),
        }
    }

    fn listing(&self) -> String {
        self.ids
            .iter()
            .take(10)
            .map(|&id| format!("\n  {}", excerpt(&self.doc.outer_html(id), 160)))
            .collect()
    }
}

/// At most `max` characters of `s`, on one line.
fn excerpt(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > max {
        format!(
            "{}… ({} bytes)",
            one.chars().take(max).collect::<String>(),
            s.len()
        )
    } else if one.is_empty() {
        "(empty)".into()
    } else {
        one
    }
}

/// The text around byte `at`.
fn around(s: &str, at: usize, len: usize) -> String {
    let mut start = at.saturating_sub(80);
    while !s.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (at + len + 80).min(s.len());
    while !s.is_char_boundary(end) {
        end += 1;
    }
    format!("…{}…", &s[start..end])
}

/// Where the body comes closest to `needle`: the longest prefix of it that does appear.
fn closest(body: &str, needle: &str) -> String {
    let mut best = None;
    for (i, _) in needle.char_indices().rev() {
        let prefix = &needle[..i];
        if prefix.chars().count() < 4 {
            break;
        }
        if let Some(at) = body.find(prefix) {
            best = Some((prefix, at));
            break;
        }
    }
    match best {
        Some((prefix, at)) => format!(
            "  closest: the body has `{prefix}` but then differs:\n  {}",
            around(body, at, prefix.len())
        ),
        None => format!("  body: {}", excerpt(body, 600)),
    }
}

/// A fresh database for one test (feature `db`): an in-memory SQLite with the `.sql` files
/// of `migrations/` applied (from `CARGO_MANIFEST_DIR`, else the current directory). While
/// the returned [`TestDb`] lives, `rusty::db::db()` returns it on this thread, so the app's
/// pages and handlers use it. Panics with the migration's error (`RUSTY-E089`).
///
/// `#[tokio::test]` runs the test on its own thread, so tests do not see each other's rows.
#[cfg(feature = "db")]
pub fn db() -> TestDb {
    let root = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    db_with_migrations(&root.join("migrations"))
}

/// Like [`db()`] with the migrations of another directory.
#[cfg(feature = "db")]
pub fn db_with_migrations(dir: &std::path::Path) -> TestDb {
    match crate::db::testing::push(dir) {
        Ok(db) => TestDb { db },
        Err(e) => panic!("{}", e.message()),
    }
}

/// A per-test database from [`db()`]. Derefs to [`crate::db::Db`].
#[cfg(feature = "db")]
pub struct TestDb {
    db: crate::db::Db,
}

#[cfg(feature = "db")]
impl std::ops::Deref for TestDb {
    type Target = crate::db::Db;
    fn deref(&self) -> &crate::db::Db {
        &self.db
    }
}

#[cfg(feature = "db")]
impl Drop for TestDb {
    fn drop(&mut self) {
        crate::db::testing::pop(&self.db);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_forms_and_finds_same_site_locations() {
        assert_eq!(
            urlencode(&[("a b".into(), "x&y=é".into())]),
            "a+b=x%26y%3D%C3%A9"
        );
        assert_eq!(same_site_path("/x?y", "localhost").as_deref(), Some("/x?y"));
        assert_eq!(
            same_site_path("http://localhost/a", "localhost").as_deref(),
            Some("/a")
        );
        assert_eq!(same_site_path("//evil.example/a", "localhost"), None);
        assert_eq!(same_site_path("https://evil.example/a", "localhost"), None);
    }

    #[test]
    fn closest_shows_where_the_body_differs() {
        let msg = closest("<h1>Hello world</h1>", "<h1>Hello there</h1>");
        assert!(msg.contains("`<h1>Hello `"), "{msg}");
        assert!(msg.contains("Hello world"), "{msg}");
    }
}
