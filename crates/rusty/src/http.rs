use std::fmt;
use std::str::FromStr;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::app::Manifest;
use crate::cookie::Cookie;
use crate::error::Error;
use crate::view::View;

/// An HTTP method.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    Other(String),
}

impl Method {
    /// The method name in upper case: `"GET"`.
    pub fn as_str(&self) -> &str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Options => "OPTIONS",
            Method::Other(s) => s,
        }
    }
}

impl FromStr for Method {
    type Err = std::convert::Infallible;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(match s.to_ascii_uppercase().as_str() {
            "GET" => Method::Get,
            "HEAD" => Method::Head,
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            "OPTIONS" => Method::Options,
            other => Method::Other(other.to_string()),
        })
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An incoming request, independent of the server runtime.
#[derive(Clone, Debug)]
pub struct Request {
    method: Method,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    pub(crate) params: Vec<(String, String)>,
    pub(crate) manifest: Option<&'static Manifest>,
    /// Runs page-cache refreshes after the response is sent (set by the server adapter).
    pub(crate) background: Option<crate::cache::Background>,
    /// Cookies to set and the session, shared by every clone of this request.
    pub(crate) state: SharedState,
    /// What the action that answered this request hands to the re-rendered page.
    pub(crate) action: Option<std::sync::Arc<crate::form::ActionData>>,
    /// The active locale (see [`Request::locale`]), set by `App` when the app has locales.
    pub(crate) locale: Option<&'static str>,
    /// Whether the locale came from the path (`/fr/about`), not from detection.
    pub(crate) locale_in_path: bool,
    /// The app's locales, when it has any.
    pub(crate) i18n: Option<&'static crate::i18n::I18n>,
}

/// What a request collects while it is answered: cookies set from pages and
/// handlers, and the loaded session. Shared by the clones of one [`Request`].
#[derive(Default)]
pub(crate) struct RequestState {
    /// Cookies set with [`Request::set_cookie`], added to the response head.
    pub(crate) set_cookies: Vec<Cookie>,
    /// Headers set with [`Request::set_response_header`], added to the response head.
    pub(crate) headers: Vec<(String, String)>,
    /// The response head was built: later cookies and session changes are dropped.
    pub(crate) sent: bool,
    /// The first way the answer depended on the visitor (read headers or cookies, set a
    /// cookie, used the session): such a page cannot be written by `rusty build --static`.
    pub(crate) reads: Option<String>,
    /// It read the `Host` header (fine for a static export, which sets it; not for the cache).
    pub(crate) read_host: bool,
    #[cfg(feature = "sessions")]
    pub(crate) session: Option<crate::session::State>,
}

impl fmt::Debug for RequestState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestState")
            .field("set_cookies", &self.set_cookies)
            .field("headers", &self.headers)
            .field("sent", &self.sent)
            .field("reads", &self.reads)
            .finish_non_exhaustive()
    }
}

pub(crate) type SharedState = std::sync::Arc<std::sync::Mutex<RequestState>>;

pub(crate) fn lock_state(state: &SharedState) -> std::sync::MutexGuard<'_, RequestState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl Request {
    /// A request for `uri` (a path with an optional `?query`).
    pub fn new(method: Method, uri: &str) -> Self {
        let (path, query) = match uri.split_once('?') {
            Some((p, q)) => (p, q),
            None => (uri, ""),
        };
        Request {
            method,
            path: if path.is_empty() {
                "/".into()
            } else {
                path.into()
            },
            query: query.into(),
            headers: Vec::new(),
            body: Vec::new(),
            params: Vec::new(),
            manifest: None,
            background: None,
            state: SharedState::default(),
            action: None,
            locale: None,
            locale_in_path: false,
            i18n: None,
        }
    }

    /// `Request::new(Method::Get, uri)`.
    pub fn get(uri: &str) -> Self {
        Request::new(Method::Get, uri)
    }

    /// Adds a header.
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the body.
    pub fn with_body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// The HTTP method.
    pub fn method(&self) -> &Method {
        &self.method
    }

    /// The path, without the query string: `/blog/hello`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The raw query string, without `?`.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// A decoded query parameter: `?q=rust` gives `query_param("q") == Some("rust")`.
    pub fn query_param(&self, name: &str) -> Option<String> {
        self.query.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k) == name).then(|| percent_decode(v))
        })
    }

    /// A header value, matched case-insensitively.
    ///
    /// Reading a header while a page renders makes that response personal: the page
    /// cache does not store it (`x-rusty-cache: BYPASS`).
    pub fn header(&self, name: &str) -> Option<&str> {
        crate::stream::note(|n| n.uncacheable = true);
        // `rusty build --static` sends the `--host` it was given: reading it is fine there.
        if name.eq_ignore_ascii_case("host") {
            lock_state(&self.state).read_host = true;
        } else {
            self.note_read(|| format!("reads the `{}` header", name.to_ascii_lowercase()));
        }
        self.header_untracked(name)
    }

    /// Records the first way this answer depends on the visitor (see `RequestState::reads`).
    pub(crate) fn note_read(&self, what: impl FnOnce() -> String) {
        let mut state = lock_state(&self.state);
        if state.reads.is_none() {
            state.reads = Some(what());
        }
    }

    /// All headers. Reading them while a page renders makes that response personal
    /// (never cached), like [`Request::header`].
    pub fn headers(&self) -> &[(String, String)] {
        crate::stream::note(|n| n.uncacheable = true);
        self.note_read(|| "reads the request headers".into());
        &self.headers
    }

    /// A header read by the framework itself: never marks the render as personal.
    pub(crate) fn header_untracked(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// All headers, read by the framework itself (see [`Request::header_untracked`]).
    pub(crate) fn headers_untracked(&self) -> &[(String, String)] {
        &self.headers
    }

    /// All cookies the client sent, in order, decoded (see [`crate::cookie::parse`]).
    /// A name may appear more than once.
    ///
    /// Like [`Request::header`], reading cookies while a page renders makes that
    /// response personal: the page cache does not store it.
    pub fn cookies(&self) -> Vec<(String, String)> {
        crate::stream::note(|n| n.uncacheable = true);
        self.note_read(|| "reads cookies".into());
        self.cookies_untracked()
    }

    /// The value of the cookie `name`, decoded. When the client sent the name more
    /// than once, the first one wins (browsers send the most specific path first).
    /// Makes a page render personal (never cached), like [`Request::header`].
    pub fn cookie(&self, name: &str) -> Option<String> {
        crate::stream::note(|n| n.uncacheable = true);
        self.note_read(|| format!("reads the cookie `{name}`"));
        self.cookie_untracked(name)
    }

    pub(crate) fn cookies_untracked(&self) -> Vec<(String, String)> {
        crate::cookie::parse(
            self.headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                .map(|(_, v)| v.as_str()),
        )
    }

    pub(crate) fn cookie_untracked(&self, name: &str) -> Option<String> {
        self.cookies_untracked()
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }

    /// The value of a cookie set with [`Cookie::signed`], if its signature is valid
    /// under `RUSTY_SECRET` (any key in the list). `None` when it is missing,
    /// changed, or the secret is not set (`RUSTY-E095` is logged).
    #[cfg(feature = "sessions")]
    pub fn signed_cookie(&self, name: &str) -> Option<String> {
        let raw = self.cookie(name)?;
        crate::cookie::Keys::from_env()
            .map_err(|e| log_key_error(&e))
            .ok()?
            .verify(name, &raw)
    }

    /// The value of a cookie set with [`Cookie::encrypted`], if it decrypts under
    /// `RUSTY_SECRET`. `None` when it is missing, changed, not UTF-8, or the secret
    /// is not set (`RUSTY-E095` is logged).
    #[cfg(feature = "sessions")]
    pub fn encrypted_cookie(&self, name: &str) -> Option<String> {
        let raw = self.cookie(name)?;
        let plain = crate::cookie::Keys::from_env()
            .map_err(|e| log_key_error(&e))
            .ok()?
            .decrypt(name, &raw)?;
        String::from_utf8(plain).ok()
    }

    /// Sets a cookie on this request's response, from a page, a layout, `metadata()`
    /// or a handler (Next.js `cookies().set`). Setting the same name, path and domain
    /// again replaces it. Makes a page render personal (never cached).
    ///
    /// The cookie is added when the response head is built: in a streamed page that
    /// is after the shell, so a cookie set inside a `<Suspense>` section is dropped
    /// (`RUSTY-E098` is logged). Set it in the page body instead.
    pub fn set_cookie(&self, cookie: Cookie) {
        crate::stream::note(|n| n.uncacheable = true);
        self.note_read(|| format!("sets the cookie `{}`", cookie.name()));
        let mut state = lock_state(&self.state);
        if state.sent {
            eprintln!(
                "rusty: [RUSTY-E098] cookie `{}` was set after the response head was sent (inside a <Suspense> section?); it was dropped",
                cookie.name()
            );
            return;
        }
        state.set_cookies.retain(|c| !c.same_slot(&cookie));
        state.set_cookies.push(cookie);
    }

    /// Sets a header on this request's response (replacing one of the same name), from
    /// `app/middleware.rs` (with [`crate::Next::Continue`], or any other outcome), a
    /// page, a layout or a handler. Makes a page render personal (never cached).
    ///
    /// Like [`Request::set_cookie`], a header set inside a streamed `<Suspense>` section
    /// comes after the response head and is dropped (`RUSTY-E098` is logged).
    ///
    /// A name that is not a header token, a value with a line break or another control
    /// character, and headers the framework owns (`set-cookie`: use [`Request::set_cookie`],
    /// `content-length`, `transfer-encoding`, `connection`, ...) are dropped with
    /// `RUSTY-E114`. The header replaces one of the same name the route set, except
    /// `vary`, whose values are merged.
    pub fn set_response_header(&self, name: impl Into<String>, value: impl Into<String>) {
        crate::stream::note(|n| n.uncacheable = true);
        let (name, value) = (name.into(), value.into());
        if let Err(why) = crate::middleware::check_response_header(&name, &value) {
            eprintln!(
                "rusty: [RUSTY-E114] response header `{}` was not set: {why}",
                name.escape_debug()
            );
            return;
        }
        let mut state = lock_state(&self.state);
        if state.sent {
            eprintln!(
                "rusty: [RUSTY-E098] response header `{}` was set after the response head was sent (inside a <Suspense> section?); it was dropped",
                name.escape_debug()
            );
            return;
        }
        state
            .headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case(&name));
        state.headers.push((name, value));
    }

    /// Whether this request's path matches a route pattern (`/admin`, `/u/:id`,
    /// `/admin/*rest`), the way the router and `MATCHER` match it: empty segments are
    /// ignored and segments are percent-decoded. Use it in `app/middleware.rs` instead of
    /// comparing [`Request::path`], which is the raw path (`//admin`, `/%61dmin` reach the
    /// `/admin` route too).
    pub fn matches(&self, pattern: &str) -> bool {
        let segments: Vec<&str> = self.path.split('/').filter(|s| !s.is_empty()).collect();
        crate::app::match_pattern(&crate::app::parse_pattern(pattern), &segments).is_some()
    }

    /// Serves `path` (and `query`, if given) instead: `Next::Rewrite` from middleware.
    pub(crate) fn rewrite(&mut self, path: &str, query: Option<&str>) {
        self.path = path.to_string();
        if let Some(query) = query {
            self.query = query.to_string();
        }
    }

    /// Deletes the cookie `name` (with `Path=/`) on this request's response.
    pub fn delete_cookie(&self, name: &str) {
        self.set_cookie(Cookie::removal(name));
    }

    /// The same request as a `GET` (the page cache renders `HEAD` as `GET`).
    pub(crate) fn as_get(&self) -> Request {
        let mut req = self.clone();
        req.method = Method::Get;
        req
    }

    /// A dynamic route segment: `param("slug")` for `app/blog/[slug]/page.rs`.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// All dynamic route segments, in path order.
    pub fn params(&self) -> &[(String, String)] {
        &self.params
    }

    /// The raw body.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The body as UTF-8 text (400 if it is not).
    pub fn text(&self) -> Result<&str, Error> {
        std::str::from_utf8(&self.body).map_err(|e| Error::bad_request(e.to_string()))
    }

    /// The body parsed as JSON (400 if it does not parse). For HTML forms use
    /// [`Request::form`] and [`Request::multipart`].
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, Error> {
        serde_json::from_slice(&self.body).map_err(|e| Error::bad_request(e.to_string()))
    }

    /// The active locale, for an app with `[i18n]` in `rusty.toml`: the one in the path
    /// (`/fr/about`), else the `rusty-locale` cookie, else the best `Accept-Language` match,
    /// else the default locale. [`Request::path`] is the path without the locale prefix.
    ///
    /// Reading it never makes a page personal: the page cache keeps one copy per locale.
    /// Without locales it is `"en"`.
    pub fn locale(&self) -> &'static str {
        self.locale
            .or_else(crate::i18n::current_locale)
            .or_else(|| crate::i18n::config().map(|c| c.default_locale()))
            .unwrap_or("en")
    }

    /// The app's locales and this request's locale, when the app has locales.
    pub(crate) fn active_locale(&self) -> Option<crate::i18n::Active> {
        Some((self.i18n?, self.locale?))
    }

    /// The app's route table and files, as generated at build time.
    pub fn manifest(&self) -> &'static Manifest {
        self.manifest.unwrap_or(&Manifest::EMPTY)
    }
}

#[cfg(feature = "sessions")]
fn log_key_error(err: &Error) {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!("rusty: {}", err.message());
    }
}

/// Decodes `%XX` escapes and `+` (as a space).
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// An HTTP response, independent of the server runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    /// An empty response with `status`.
    pub fn new(status: u16) -> Self {
        Response {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// `200 text/html`.
    pub fn html(body: impl Into<String>) -> Self {
        Response::new(200)
            .header("content-type", "text/html; charset=utf-8")
            .body(body.into())
    }

    /// `200 text/plain`.
    pub fn text(body: impl Into<String>) -> Self {
        Response::new(200)
            .header("content-type", "text/plain; charset=utf-8")
            .body(body.into())
    }

    /// `200 application/json`.
    pub fn json<T: Serialize + ?Sized>(value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => Response::new(200)
                .header("content-type", "application/json")
                .body(body),
            Err(e) => Error::internal(e.to_string()).into_response(),
        }
    }

    /// `307` redirect to `location`.
    pub fn redirect(location: &str) -> Self {
        Response::new(307).header("location", location)
    }

    /// Sets the status.
    pub fn status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    /// Sets a header, replacing an existing one with the same name.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name = name.into();
        self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(&name));
        self.headers.push((name, value.into()));
        self
    }

    /// Adds a header, keeping any existing ones with the same name.
    pub fn append_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Adds a `Set-Cookie` header (several cookies give several headers). A cookie
    /// whose name or attributes cannot be sent safely is dropped and `RUSTY-E098` is
    /// logged; its value is percent-encoded, never interpreted.
    pub fn set_cookie(self, cookie: Cookie) -> Self {
        match cookie.to_header_value() {
            Ok(value) => self.append_header("set-cookie", value),
            Err(why) => {
                eprintln!(
                    "rusty: [RUSTY-E098] cookie `{}` was not set: {why}",
                    cookie.name().escape_debug()
                );
                self
            }
        }
    }

    /// Deletes the cookie `name` (with `Path=/`): `Set-Cookie: name=; Max-Age=0`.
    pub fn delete_cookie(self, name: &str) -> Self {
        self.set_cookie(Cookie::removal(name))
    }

    /// Sets the body.
    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// The status code.
    pub fn status_code(&self) -> u16 {
        self.status
    }

    /// A header value, matched case-insensitively.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Every value of a header, matched case-insensitively: `header_values("set-cookie")`.
    pub fn header_values(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// All headers.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The body bytes.
    pub fn body_bytes(&self) -> &[u8] {
        &self.body
    }

    /// The body as text (lossy).
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Splits into parts, for server adapters.
    pub fn into_parts(self) -> (u16, Vec<(String, String)>, Vec<u8>) {
        (self.status, self.headers, self.body)
    }
}

/// JSON response body: `Json(json!({ "hello": "world" }))` or `Json(my_struct)`.
pub struct Json<T>(pub T);

/// Anything a route handler may return.
pub trait IntoResponse {
    /// Converts into a [`Response`].
    fn into_response(self) -> Response;
}

impl IntoResponse for Response {
    fn into_response(self) -> Response {
        self
    }
}

impl IntoResponse for View {
    fn into_response(self) -> Response {
        Response::html(self.into_string())
    }
}

impl IntoResponse for String {
    fn into_response(self) -> Response {
        Response::text(self)
    }
}

impl IntoResponse for &'static str {
    fn into_response(self) -> Response {
        Response::text(self)
    }
}

impl IntoResponse for () {
    fn into_response(self) -> Response {
        Response::new(204)
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        Response::json(&self.0)
    }
}

impl<T: IntoResponse> IntoResponse for (u16, T) {
    fn into_response(self) -> Response {
        self.1.into_response().status(self.0)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        Response::json(&serde_json::json!({
            "error": { "status": self.status(), "message": self.message() }
        }))
        .status(self.status())
    }
}

impl<T: IntoResponse, E: Into<Error>> IntoResponse for Result<T, E> {
    fn into_response(self) -> Response {
        match self {
            Ok(v) => v.into_response(),
            Err(e) => e.into().into_response(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_percent_and_plus() {
        assert_eq!(percent_decode("hello%20world+x"), "hello world x");
        assert_eq!(percent_decode("bad%zz"), "bad%zz");
        assert_eq!(percent_decode("end%2"), "end%2");
        assert_eq!(percent_decode("%C3%A9"), "é");
    }

    #[test]
    fn parses_query() {
        let req = Request::get("/search?q=rust+lang&page=2");
        assert_eq!(req.path(), "/search");
        assert_eq!(req.query_param("q").as_deref(), Some("rust lang"));
        assert_eq!(req.query_param("page").as_deref(), Some("2"));
        assert_eq!(req.query_param("missing"), None);
    }
}
