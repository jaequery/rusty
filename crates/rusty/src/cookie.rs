//! Cookies: parsing the `Cookie` request header and building `Set-Cookie`.
//!
//! ```ignore
//! use rusty::cookie::{Cookie, SameSite};
//!
//! // In a page or layout (Next.js `cookies().set`): added to this response.
//! req.set_cookie(Cookie::new("theme", "dark").max_age(60 * 60 * 24 * 365));
//! let theme = req.cookie("theme"); // Option<String>
//!
//! // In a route.rs handler, on the response itself.
//! Response::json(&body).set_cookie(Cookie::new("seen", "1")).delete_cookie("old");
//! ```
//!
//! Secure defaults: `Path=/`, `HttpOnly`, `SameSite=Lax`, and `Secure` everywhere
//! except under `rusty dev` (plain http on localhost). Names starting with `__Host-` or
//! `__Secure-` are always `Secure`; `__Host-` cookies must keep `Path=/` and no
//! `Domain`. Values are percent-encoded when set and decoded when read, so any text
//! round-trips. Signed and encrypted values need `RUSTY_SECRET` (feature `sessions`,
//! see [`Keys`]).

use std::fmt::Write as _;

#[cfg(feature = "sessions")]
pub use crate::secret::Keys;

/// The `SameSite` attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSite {
    /// Sent only on same-site requests.
    Strict,
    /// Sent on same-site requests and top-level navigations (the default).
    Lax,
    /// Sent on every request; forces `Secure`.
    None,
}

impl SameSite {
    fn as_str(self) -> &'static str {
        match self {
            SameSite::Strict => "Strict",
            SameSite::Lax => "Lax",
            SameSite::None => "None",
        }
    }
}

/// A cookie to set, built with secure defaults. See the [module docs](self).
#[derive(Clone, PartialEq, Eq)]
pub struct Cookie {
    name: String,
    value: String,
    path: Option<String>,
    domain: Option<String>,
    max_age: Option<i64>,
    expires: Option<u64>,
    secure: Option<bool>,
    http_only: bool,
    same_site: Option<SameSite>,
}

impl std::fmt::Debug for Cookie {
    // Never prints the value: it may be a session ID or a secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cookie")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .field("path", &self.path)
            .field("domain", &self.domain)
            .field("max_age", &self.max_age)
            .field("expires", &self.expires)
            .field("secure", &self.secure)
            .field("http_only", &self.http_only)
            .field("same_site", &self.same_site)
            .finish()
    }
}

impl Cookie {
    /// A cookie with `Path=/`, `HttpOnly`, `SameSite=Lax` and `Secure` (except under
    /// `rusty dev`). Without [`Cookie::max_age`] or [`Cookie::expires_at`] it lasts
    /// until the browser closes.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Cookie {
            name: name.into(),
            value: value.into(),
            path: Some("/".into()),
            domain: None,
            max_age: None,
            expires: None,
            secure: None,
            http_only: true,
            same_site: Some(SameSite::Lax),
        }
    }

    /// A cookie that deletes `name` (empty value, `Max-Age=0`). Its `Path` and
    /// `Domain` must match the cookie being deleted (the default `Path=/` usually does).
    pub fn removal(name: impl Into<String>) -> Self {
        Cookie::new(name, "").max_age(0).expires_at(0)
    }

    /// The name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value, as given (before percent-encoding).
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Sets `Path` (default `/`).
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Sets `Domain`. Leave it unset (the default) to keep the cookie to this host only.
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    /// Sets `Max-Age` in seconds; `0` deletes the cookie.
    pub fn max_age(mut self, seconds: u64) -> Self {
        self.max_age = Some(i64::try_from(seconds).unwrap_or(i64::MAX));
        self
    }

    /// Sets `Expires` to a Unix time in seconds.
    pub fn expires_at(mut self, unix_seconds: u64) -> Self {
        self.expires = Some(unix_seconds);
        self
    }

    /// Forces `Secure` on or off. By default it is on, except under `rusty dev`.
    /// `__Host-` / `__Secure-` names and `SameSite=None` are always `Secure`.
    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = Some(secure);
        self
    }

    /// Sets `HttpOnly` (default on: scripts cannot read the cookie).
    pub fn http_only(mut self, http_only: bool) -> Self {
        self.http_only = http_only;
        self
    }

    /// Sets `SameSite` (default `Lax`).
    pub fn same_site(mut self, same_site: SameSite) -> Self {
        self.same_site = Some(same_site);
        self
    }

    /// Signs the value with `RUSTY_SECRET` (HMAC-SHA256, bound to the cookie name).
    /// Read it back with [`Request::signed_cookie`](crate::Request::signed_cookie).
    /// Fails with `RUSTY-E095` / `RUSTY-E096` when the secret is missing or too short.
    #[cfg(feature = "sessions")]
    pub fn signed(mut self) -> crate::Result<Self> {
        self.value = Keys::from_env()?.sign(&self.name, &self.value);
        Ok(self)
    }

    /// Encrypts the value with `RUSTY_SECRET` (XChaCha20-Poly1305, bound to the cookie
    /// name): the browser can neither read nor change it. Read it back with
    /// [`Request::encrypted_cookie`](crate::Request::encrypted_cookie).
    #[cfg(feature = "sessions")]
    pub fn encrypted(mut self) -> crate::Result<Self> {
        self.value = Keys::from_env()?.encrypt(&self.name, self.value.as_bytes());
        Ok(self)
    }

    /// Whether `other` sets the same cookie (same name, path and domain).
    pub(crate) fn same_slot(&self, other: &Cookie) -> bool {
        self.name == other.name && self.path == other.path && self.domain == other.domain
    }

    /// The `Set-Cookie` header value, or why the cookie cannot be set (`RUSTY-E098`).
    pub fn to_header_value(&self) -> Result<String, String> {
        if !is_token(&self.name) {
            return Err("its name is empty or has characters a cookie name cannot have".into());
        }
        let host_prefix = has_prefix(&self.name, "__Host-");
        let secure = host_prefix
            || has_prefix(&self.name, "__Secure-")
            || self.same_site == Some(SameSite::None)
            || self.secure.unwrap_or(!crate::dev::is_dev());
        if host_prefix && (self.domain.is_some() || self.path.as_deref() != Some("/")) {
            return Err("a `__Host-` cookie needs `Path=/` and no `Domain`".into());
        }
        let mut out = String::with_capacity(self.name.len() + self.value.len() + 64);
        out.push_str(&self.name);
        out.push('=');
        encode_value(&self.value, &mut out);
        if let Some(path) = &self.path {
            if !is_attr_value(path) {
                return Err("its `Path` has `;` or control characters".into());
            }
            let _ = write!(out, "; Path={path}");
        }
        if let Some(domain) = &self.domain {
            let ok = !domain.is_empty()
                && domain
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
            if !ok {
                return Err("its `Domain` is not a host name".into());
            }
            let _ = write!(out, "; Domain={domain}");
        }
        if let Some(max_age) = self.max_age {
            let _ = write!(out, "; Max-Age={max_age}");
        }
        if let Some(expires) = self.expires {
            out.push_str("; Expires=");
            http_date(expires, &mut out);
        }
        if secure {
            out.push_str("; Secure");
        }
        if self.http_only {
            out.push_str("; HttpOnly");
        }
        if let Some(same_site) = self.same_site {
            let _ = write!(out, "; SameSite={}", same_site.as_str());
        }
        Ok(out)
    }
}

fn has_prefix(name: &str, prefix: &str) -> bool {
    // Browsers match the prefixes case-insensitively.
    name.len() >= prefix.len()
        && name.is_char_boundary(prefix.len())
        && name[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// An RFC 7230 token: the characters a cookie name may have.
fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_graphic()
                && !matches!(
                    b,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                        | b'{'
                        | b'}'
                )
        })
}

/// An attribute value: printable ASCII or space, no `;`.
fn is_attr_value(s: &str) -> bool {
    s.bytes()
        .all(|b| (b == b' ' || b.is_ascii_graphic()) && b != b';')
}

/// RFC 6265 `cookie-octet`, minus `%` (the escape character).
fn is_cookie_octet(b: u8) -> bool {
    matches!(b, 0x21 | 0x23..=0x24 | 0x26..=0x2B | 0x2D..=0x3A | 0x3C..=0x5B | 0x5D..=0x7E)
}

fn encode_value(value: &str, out: &mut String) {
    for &b in value.as_bytes() {
        if is_cookie_octet(b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
}

/// Decodes `%XX` escapes (not `+`). Invalid escapes are kept as they are.
fn decode_value(value: &str) -> String {
    if !value.contains('%') {
        return value.to_string();
    }
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(b) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses `Cookie` header values into `(name, value)` pairs, in order.
///
/// Pairs are split on `;`; whitespace around names and values is trimmed, a value
/// wrapped in double quotes is unquoted, and `%XX` escapes are decoded. Pairs with
/// no `=` or a name that is not a token are skipped. Duplicate names are all kept,
/// in order: browsers send the most specific path first, so the first one wins in
/// [`Request::cookie`](crate::Request::cookie).
pub fn parse<'a>(headers: impl IntoIterator<Item = &'a str>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for header in headers {
        for pair in header.split(';') {
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            let name = name.trim();
            if !is_token(name) {
                continue;
            }
            let value = value.trim();
            let value = match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                Some(inner) => inner,
                None => value,
            };
            out.push((name.to_string(), decode_value(value)));
        }
    }
    out
}

/// Formats a Unix time as an IMF-fixdate: `Thu, 01 Jan 1970 00:00:00 GMT`.
fn http_date(secs: u64, out: &mut String) {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Cap at year 9999 so the year always has four digits.
    let secs = secs.min(253_402_300_799);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    // Howard Hinnant's civil-from-days.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let _ = write!(
        out,
        "{}, {day:02} {} {year:04} {:02}:{:02}:{:02} GMT",
        DAYS[(days % 7) as usize],
        MONTHS[(month - 1) as usize],
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_edge_cases() {
        let got = parse([
            r#"a=1; b="quoted value"; bad; =nope; c=x=y;  d = spaced ; e=%E2%9C%93; a=2"#,
            "f=",
        ]);
        let want: Vec<(String, String)> = [
            ("a", "1"),
            ("b", "quoted value"),
            ("c", "x=y"),
            ("d", "spaced"),
            ("e", "✓"),
            ("a", "2"),
            ("f", ""),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        assert_eq!(got, want);
        assert_eq!(decode_value("100%"), "100%");
        assert_eq!(decode_value("%zz%4"), "%zz%4");
    }

    #[test]
    fn serializes_with_secure_defaults() {
        let c = Cookie::new("theme", "dark mode; x\r\n").to_header_value();
        assert_eq!(
            c.unwrap(),
            "theme=dark%20mode%3B%20x%0D%0A; Path=/; Secure; HttpOnly; SameSite=Lax"
        );
        let round = parse(["theme=dark%20mode%3B%20x%0D%0A"]);
        assert_eq!(round[0].1, "dark mode; x\r\n");
    }

    #[test]
    fn rejects_bad_names_and_attributes() {
        assert!(Cookie::new("a b", "1").to_header_value().is_err());
        assert!(Cookie::new("a;b", "1").to_header_value().is_err());
        assert!(Cookie::new("", "1").to_header_value().is_err());
        assert!(Cookie::new("a", "1")
            .path("/x; Domain=evil")
            .to_header_value()
            .is_err());
        assert!(Cookie::new("a", "1")
            .domain("evil.com; Secure")
            .to_header_value()
            .is_err());
        assert!(Cookie::new("__Host-a", "1")
            .domain("x.com")
            .to_header_value()
            .is_err());
        assert!(Cookie::new("__Host-a", "1")
            .path("/app")
            .to_header_value()
            .is_err());
        let forced = Cookie::new("__Host-a", "1").secure(false).to_header_value();
        assert!(forced.unwrap().contains("; Secure"));
        let none = Cookie::new("a", "1")
            .secure(false)
            .same_site(SameSite::None);
        assert!(none.to_header_value().unwrap().contains("; Secure"));
    }

    #[test]
    fn removal_expires_in_the_past() {
        assert_eq!(
            Cookie::removal("a").to_header_value().unwrap(),
            "a=; Path=/; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Secure; HttpOnly; SameSite=Lax"
        );
        let mut s = String::new();
        http_date(1_700_000_000, &mut s);
        assert_eq!(s, "Tue, 14 Nov 2023 22:13:20 GMT");
    }

    #[test]
    fn debug_hides_the_value() {
        let dbg = format!("{:?}", Cookie::new("sid", "secret-value"));
        assert!(!dbg.contains("secret-value"));
    }
}
