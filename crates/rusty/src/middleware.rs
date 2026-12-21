//! Middleware: `app/middleware.rs`, run before route matching (Next.js `middleware.ts`).
//!
//! ```ignore
//! use rusty::prelude::*;
//!
//! pub const MATCHER: &[&str] = &["/admin", "/admin/*rest"];
//!
//! pub async fn middleware(req: &Request) -> Result<Next> {
//!     // MATCHER already limits it to /admin; inside, branch with `req.matches`,
//!     // never by comparing `req.path()` (it is the raw path: `//admin`, `/%61dmin`).
//!     let session = req.session().await?;
//!     if session.get::<bool>("admin") != Some(true) {
//!         return Ok(Next::Redirect(format!("/login?next={}", req.path())));
//!     }
//!     req.set_response_header("x-frame-options", "DENY");
//!     Ok(Next::Continue)
//! }
//! ```
//!
//! [`App::respond`](crate::App) runs it once per request, after the framework's own
//! files (`/llms.txt`, `/_rusty/*`) and before the page cache. Server adapters serve
//! static files (`public/`, `/_rusty/globals.css`, island assets, `/AGENTS.md`) before
//! the app, so middleware never sees those either.

use crate::app::BoxFuture;
use crate::error::{Error, Result};
use crate::http::{Request, Response};

/// What middleware decides for a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Go on to the route. Headers set with [`Request::set_response_header`] and
    /// cookies set with [`Request::set_cookie`] are added to its response.
    Continue,
    /// Answer `307 Temporary Redirect` to this location (a path or a full URL).
    Redirect(String),
    /// Serve the route for this path (`/path?query`) instead, keeping the URL the
    /// client asked for. The route is matched once more; middleware does not run again.
    Rewrite(String),
    /// Answer with this response; no route runs.
    Respond(Response),
}

/// What `middleware()` may return: a [`Next`], or `Result<Next, E>`, where an
/// error renders the app's `error.rs` (or `not_found.rs` for a 404).
pub trait IntoNext {
    /// Converts into `Result<Next>`.
    fn into_next(self) -> Result<Next>;
}

impl IntoNext for Next {
    fn into_next(self) -> Result<Next> {
        Ok(self)
    }
}

impl<E: Into<Error>> IntoNext for std::result::Result<Next, E> {
    fn into_next(self) -> Result<Next> {
        self.map_err(Into::into)
    }
}

/// The generated adapter around `app/middleware.rs`'s `middleware` function.
pub type MiddlewareFn = for<'a> fn(&'a mut Request) -> BoxFuture<'a, Result<Next>>;

/// `app/middleware.rs`: the function and the paths it runs for.
#[derive(Clone, Copy)]
pub struct Middleware {
    /// The source file, relative to the project: `app/middleware.rs`.
    pub file: &'static str,
    /// The generated adapter.
    pub run: MiddlewareFn,
    /// `MATCHER`: route patterns (`/admin`, `/admin/*rest`, `/u/:id`); `None` runs for
    /// every path.
    pub matcher: Option<&'static [&'static str]>,
}

impl Middleware {
    /// Middleware from `file` that runs for every path.
    pub const fn new(file: &'static str, run: MiddlewareFn) -> Self {
        Middleware {
            file,
            run,
            matcher: None,
        }
    }

    /// Runs only for paths matching one of `patterns` (route syntax).
    pub const fn with_matcher(mut self, patterns: &'static [&'static str]) -> Self {
        self.matcher = Some(patterns);
        self
    }

    /// Whether it runs for `path`: never for `/_rusty/*` (framework files), else when
    /// there is no matcher or one of its patterns matches.
    pub fn applies(&self, path: &str) -> bool {
        if is_internal(path) {
            return false;
        }
        let Some(patterns) = self.matcher else {
            return true;
        };
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        patterns
            .iter()
            .any(|p| crate::app::match_pattern(&crate::app::parse_pattern(p), &segments).is_some())
    }
}

fn is_internal(path: &str) -> bool {
    path == "/_rusty" || path.starts_with("/_rusty/")
}

/// Checks a rewrite target: a same-site path (`/x`, `/x?q`), not `//host`, not a
/// framework path. Returns `(path, query)`. The error never contains the target (it
/// may carry cookie or request data, and is logged).
pub(crate) fn rewrite_target(
    target: &str,
) -> std::result::Result<(&str, Option<&str>), &'static str> {
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
        return Err("`Next::Rewrite` must be a path on this site starting with `/`; use `Next::Redirect` for other sites");
    }
    if path.contains('#') || query.is_some_and(|q| q.contains('#')) {
        return Err("`Next::Rewrite` must not contain a fragment");
    }
    if is_internal(path) {
        return Err("`Next::Rewrite`: `/_rusty/*` is reserved for the framework");
    }
    Ok((path, query))
}

/// Whether `name: value` can be sent as a response header set by
/// [`Request::set_response_header`]: a token name that the framework does not own,
/// and a value without control characters (other than tab).
pub(crate) fn check_response_header(
    name: &str,
    value: &str,
) -> std::result::Result<(), &'static str> {
    let token = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if !token {
        return Err("the name is not a valid header name");
    }
    if value.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f) {
        return Err("the value contains a line break or another control character");
    }
    const RESERVED: &[&str] = &[
        "set-cookie",
        "content-length",
        "transfer-encoding",
        "connection",
        "keep-alive",
        "upgrade",
        "trailer",
        "te",
    ];
    if RESERVED.iter().any(|r| name.eq_ignore_ascii_case(r)) {
        return Err("the framework sets this header (use `set_cookie` for cookies)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noop(_: &mut Request) -> BoxFuture<'_, Result<Next>> {
        Box::pin(async { Ok(Next::Continue) })
    }

    #[test]
    fn default_matcher_runs_everywhere_but_framework_files() {
        let mw = Middleware::new("app/middleware.rs", noop);
        assert!(mw.applies("/"));
        assert!(mw.applies("/admin/users"));
        assert!(mw.applies("/_rustyish"));
        assert!(!mw.applies("/_rusty"));
        assert!(!mw.applies("/_rusty/nav.js"));
        assert!(!mw.applies("/_rusty/islands/x.wasm"));
    }

    #[test]
    fn matcher_uses_route_patterns() {
        let mw = Middleware::new("app/middleware.rs", noop).with_matcher(&[
            "/admin",
            "/admin/*rest",
            "/u/:id/settings",
            "/_rusty/*rest",
        ]);
        assert!(mw.applies("/admin"));
        assert!(mw.applies("/admin/"));
        assert!(mw.applies("/admin/users/7"));
        assert!(mw.applies("/u/42/settings"));
        assert!(!mw.applies("/administrator"));
        assert!(!mw.applies("/u/42"));
        assert!(!mw.applies("/"));
        // Framework files are skipped even when a pattern matches them.
        assert!(!mw.applies("/_rusty/nav.js"));
        let none = Middleware::new("app/middleware.rs", noop).with_matcher(&[]);
        assert!(!none.applies("/"));
    }

    #[test]
    fn checks_response_headers() {
        assert!(check_response_header("x-frame-options", "DENY").is_ok());
        assert!(check_response_header("x-a", "tab\tok").is_ok());
        assert!(check_response_header("x-a", "a\r\nset-cookie: x=1").is_err());
        assert!(check_response_header("bad name", "v").is_err());
        assert!(check_response_header("", "v").is_err());
        assert!(check_response_header("Set-Cookie", "a=1").is_err());
        assert!(check_response_header("content-length", "1").is_err());
    }

    #[test]
    fn checks_rewrite_targets() {
        assert_eq!(rewrite_target("/a/b"), Ok(("/a/b", None)));
        assert_eq!(rewrite_target("/a?x=1"), Ok(("/a", Some("x=1"))));
        for bad in [
            "a",
            "",
            "//evil.example/x",
            "https://evil.example/",
            "/\\evil",
            "/a#frag",
            "/_rusty/nav.js",
        ] {
            let why = rewrite_target(bad).unwrap_err();
            assert!(bad.len() < 3 || !why.contains(bad), "{why}");
        }
    }
}
