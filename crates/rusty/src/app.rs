//! The route table and the request dispatcher. Runtime-agnostic: a server
//! adapter turns its request into a [`Request`] and calls [`App::handle`].

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;

use futures_util::FutureExt;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::http::{percent_decode, Method, Request, Response};
use crate::view::View;

/// A boxed future. `Send` on native targets, not on `wasm32`.
#[cfg(not(target_arch = "wasm32"))]
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
/// A boxed future. `Send` on native targets, not on `wasm32`.
#[cfg(target_arch = "wasm32")]
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// A page with its layouts applied (generated from `page.rs`).
pub type PageFn = for<'a> fn(&'a Request) -> BoxFuture<'a, Result<View>>;
/// A method handler from `route.rs`.
pub type ApiFn = fn(Request) -> BoxFuture<'static, Response>;
/// The `error.rs` page with the root layout applied.
pub type ErrorPageFn = for<'a> fn(&'a Request, &'a Error) -> BoxFuture<'a, Result<View>>;

/// The handler for one entry of [`Manifest::routes`].
pub enum Handler {
    /// A page (`GET`/`HEAD` only).
    Page(PageFn),
    /// An API route with one handler per method.
    Api(Vec<(Method, ApiFn)>),
}

/// What a page or layout may return: a [`View`], or `Result<View, E>` for fallible pages.
pub trait IntoPage {
    /// Converts into `Result<View>`.
    fn into_page(self) -> Result<View>;
}

impl IntoPage for View {
    fn into_page(self) -> Result<View> {
        Ok(self)
    }
}

impl<E: Into<Error>> IntoPage for std::result::Result<View, E> {
    fn into_page(self) -> Result<View> {
        self.map_err(Into::into)
    }
}

/// What a route serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RouteKind {
    /// HTML from `page.rs`.
    Page,
    /// Handlers from `route.rs`.
    Api,
}

/// One route, as discovered from the `app/` directory at build time.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct RouteInfo {
    /// The URL pattern: `/blog/:slug`, `/docs/*rest`.
    pub path: &'static str,
    /// Page or API route.
    pub kind: RouteKind,
    /// The source file, relative to the project: `app/blog/[slug]/page.rs`.
    pub file: &'static str,
    /// HTTP methods it answers.
    pub methods: &'static [&'static str],
    /// Dynamic segment names, in order.
    pub params: &'static [&'static str],
    /// Layout files that wrap this page, outermost first.
    pub layouts: &'static [&'static str],
    /// Whether the page or handler is `async`.
    pub is_async: bool,
}

/// Everything `rusty-build` discovered: routes, app files and public files.
#[derive(Debug, Serialize)]
pub struct Manifest {
    /// All routes, sorted by path.
    pub routes: &'static [RouteInfo],
    /// Every file under `app/`, relative to the project, sorted.
    pub files: &'static [&'static str],
    /// Every file under `public/`, relative to the project, sorted.
    pub public: &'static [&'static str],
}

impl Manifest {
    /// A manifest with nothing in it.
    pub const EMPTY: Manifest = Manifest {
        routes: &[],
        files: &[],
        public: &[],
    };

    /// Page routes.
    pub fn pages(&self) -> impl Iterator<Item = &'static RouteInfo> {
        self.routes.iter().filter(|r| r.kind == RouteKind::Page)
    }

    /// API routes.
    pub fn apis(&self) -> impl Iterator<Item = &'static RouteInfo> {
        self.routes.iter().filter(|r| r.kind == RouteKind::Api)
    }

    /// The route defined by `file` (`app/blog/[slug]/page.rs`), if any.
    pub fn route_for_file(&self, file: &str) -> Option<&'static RouteInfo> {
        self.routes.iter().find(|r| r.file == file)
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Segment {
    Static(String),
    Param(String),
    CatchAll(String),
}

impl Segment {
    fn rank(&self) -> u8 {
        match self {
            Segment::Static(_) => 0,
            Segment::Param(_) => 1,
            Segment::CatchAll(_) => 2,
        }
    }
}

fn parse_pattern(pattern: &str) -> Vec<Segment> {
    pattern
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| {
            if let Some(name) = s.strip_prefix(':') {
                Segment::Param(name.to_string())
            } else if let Some(name) = s.strip_prefix('*') {
                Segment::CatchAll(name.to_string())
            } else {
                Segment::Static(s.to_string())
            }
        })
        .collect()
}

fn match_pattern(pattern: &[Segment], path: &[&str]) -> Option<Vec<(String, String)>> {
    let mut params = Vec::new();
    for (i, seg) in pattern.iter().enumerate() {
        match seg {
            Segment::CatchAll(name) => {
                if i >= path.len() {
                    return None;
                }
                let rest: Vec<String> = path[i..].iter().map(|s| percent_decode(s)).collect();
                params.push((name.clone(), rest.join("/")));
                return Some(params);
            }
            Segment::Static(s) => {
                if path.get(i).map(|p| percent_decode(p)) != Some(s.clone()) {
                    return None;
                }
            }
            Segment::Param(name) => {
                let value = path.get(i)?;
                params.push((name.clone(), percent_decode(value)));
            }
        }
    }
    (pattern.len() == path.len()).then_some(params)
}

/// A Rusty application: the generated route table plus its handlers.
///
/// Built by the generated `app()` function. Server adapters call [`App::handle`].
pub struct App {
    manifest: &'static Manifest,
    handlers: Vec<Handler>,
    patterns: Vec<Vec<Segment>>,
    /// Route indexes, most specific first.
    order: Vec<usize>,
    not_found: Option<PageFn>,
    error: Option<ErrorPageFn>,
}

impl App {
    /// `handlers[i]` serves `manifest.routes[i]`.
    ///
    /// # Panics
    /// If the lengths differ or a page route has an API handler (a codegen bug).
    pub fn new(manifest: &'static Manifest, handlers: Vec<Handler>) -> Self {
        assert_eq!(
            manifest.routes.len(),
            handlers.len(),
            "rusty: route table and handlers differ in length"
        );
        let patterns: Vec<Vec<Segment>> = manifest
            .routes
            .iter()
            .map(|r| parse_pattern(r.path))
            .collect();
        let mut order: Vec<usize> = (0..patterns.len()).collect();
        order.sort_by(|&a, &b| {
            let ka: Vec<u8> = patterns[a].iter().map(Segment::rank).collect();
            let kb: Vec<u8> = patterns[b].iter().map(Segment::rank).collect();
            ka.cmp(&kb).then_with(|| patterns[a].cmp(&patterns[b]))
        });
        App {
            manifest,
            handlers,
            patterns,
            order,
            not_found: None,
            error: None,
        }
    }

    /// Uses `page` (from `app/not_found.rs`) for 404s.
    pub fn with_not_found(mut self, page: PageFn) -> Self {
        self.not_found = Some(page);
        self
    }

    /// Uses `page` (from `app/error.rs`) when a page fails.
    pub fn with_error(mut self, page: ErrorPageFn) -> Self {
        self.error = Some(page);
        self
    }

    /// The build-time manifest.
    pub fn manifest(&self) -> &'static Manifest {
        self.manifest
    }

    /// Finds the route for `path`, returning its index and decoded params.
    pub fn match_route(&self, path: &str) -> Option<(&'static RouteInfo, Vec<(String, String)>)> {
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        self.order.iter().find_map(|&i| {
            match_pattern(&self.patterns[i], &segments).map(|p| (&self.manifest.routes[i], p))
        })
    }

    /// Answers one request.
    pub async fn handle(&self, mut req: Request) -> Response {
        req.manifest = Some(self.manifest);
        let is_head = *req.method() == Method::Head;
        let segments: Vec<String> = req
            .path()
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let segments: Vec<&str> = segments.iter().map(String::as_str).collect();

        let found = self
            .order
            .iter()
            .find_map(|&i| match_pattern(&self.patterns[i], &segments).map(|params| (i, params)));

        let mut response = match found {
            None => self.render_not_found(&req).await,
            Some((i, params)) => {
                req.params = params;
                let info = &self.manifest.routes[i];
                match &self.handlers[i] {
                    Handler::Page(page) => match req.method() {
                        Method::Get | Method::Head => self.render_page(*page, info, &req).await,
                        _ => method_not_allowed("GET, HEAD"),
                    },
                    Handler::Api(methods) => self.call_api(methods, info, req).await,
                }
            }
        };
        if is_head {
            response = response.body(Vec::new());
        }
        response
    }

    async fn render_page(&self, page: PageFn, info: &RouteInfo, req: &Request) -> Response {
        let result = AssertUnwindSafe(page(req)).catch_unwind().await;
        match result {
            Ok(Ok(view)) => html_response(200, view),
            Ok(Err(err)) if err.status() == 404 => self.render_not_found(req).await,
            Ok(Err(err)) => {
                log_error(req, info.file, &err);
                self.render_error(req, err).await
            }
            Err(panic) => {
                let err = Error::internal(panic_message(&panic));
                log_error(req, info.file, &err);
                self.render_error(req, err).await
            }
        }
    }

    async fn call_api(
        &self,
        methods: &[(Method, ApiFn)],
        info: &RouteInfo,
        req: Request,
    ) -> Response {
        let wanted = match req.method() {
            Method::Head => Method::Get,
            m => m.clone(),
        };
        let Some((_, handler)) = methods.iter().find(|(m, _)| *m == wanted) else {
            let allow: Vec<&str> = methods.iter().map(|(m, _)| m.as_str()).collect();
            if *req.method() == Method::Options {
                return Response::new(204).header("allow", allow.join(", "));
            }
            return method_not_allowed(&allow.join(", "));
        };
        let method = req.method().clone();
        let path = req.path().to_string();
        match AssertUnwindSafe(handler(req)).catch_unwind().await {
            Ok(response) => {
                if response.status_code() >= 500 {
                    eprintln!(
                        "rusty: [RUSTY-E500] {method} {path} ({}) answered {}",
                        info.file,
                        response.status_code()
                    );
                }
                response
            }
            Err(panic) => {
                let err = Error::internal(panic_message(&panic));
                eprintln!(
                    "rusty: [RUSTY-E500] {method} {path} ({}) panicked: {}",
                    info.file,
                    err.message()
                );
                crate::http::IntoResponse::into_response(err)
            }
        }
    }

    async fn render_not_found(&self, req: &Request) -> Response {
        if let Some(page) = self.not_found {
            match AssertUnwindSafe(page(req)).catch_unwind().await {
                Ok(Ok(view)) => return html_response(404, view),
                Ok(Err(err)) => log_error(req, "app/not_found.rs", &err),
                Err(panic) => log_error(
                    req,
                    "app/not_found.rs",
                    &Error::internal(panic_message(&panic)),
                ),
            }
        }
        html_response(
            404,
            default_page(404, "This page could not be found.", req.path()),
        )
    }

    async fn render_error(&self, req: &Request, err: Error) -> Response {
        let status = if err.status() >= 400 {
            err.status()
        } else {
            500
        };
        if let Some(page) = self.error {
            match AssertUnwindSafe(page(req, &err)).catch_unwind().await {
                Ok(Ok(view)) => return html_response(status, view),
                Ok(Err(e)) => log_error(req, "app/error.rs", &e),
                Err(panic) => {
                    log_error(req, "app/error.rs", &Error::internal(panic_message(&panic)))
                }
            }
        }
        let detail = if status < 500 || crate::dev::is_dev() {
            err.message().to_string()
        } else {
            "Something went wrong while rendering this page.".to_string()
        };
        html_response(status, default_page(status, &detail, req.path()))
    }
}

fn method_not_allowed(allow: &str) -> Response {
    Response::text("Method Not Allowed")
        .status(405)
        .header("allow", allow)
}

fn html_response(status: u16, view: View) -> Response {
    let mut html = view.into_string();
    if html.trim_start().starts_with("<html") {
        html.insert_str(0, "<!DOCTYPE html>");
    }
    Response::html(html).status(status)
}

fn log_error(req: &Request, file: &str, err: &Error) {
    eprintln!(
        "rusty: [RUSTY-E{}] {} {} ({file}): {}",
        err.status(),
        req.method(),
        req.path(),
        err.message()
    );
}

fn panic_message(panic: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = panic.downcast_ref::<&str>() {
        format!("panic: {s}")
    } else if let Some(s) = panic.downcast_ref::<String>() {
        format!("panic: {s}")
    } else {
        "panic".to_string()
    }
}

fn default_page(status: u16, message: &str, path: &str) -> View {
    crate::view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <title>{status} " · rusty"</title>
                <style>"body{background:#0b0b0b;color:#e8e6e1;font:16px/1.5 ui-monospace,monospace;display:grid;place-items:center;min-height:100vh;margin:0}main{max-width:40rem;padding:2rem}h1{color:#E8553A;font-size:3rem;margin:0}"</style>
            </head>
            <body>
                <main>
                    <h1>{status}</h1>
                    <p>{message}</p>
                    <p><code>{path}</code></p>
                </main>
            </body>
        </html>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_beats_dynamic_beats_catch_all() {
        let mut pats = [
            parse_pattern("/docs/*rest"),
            parse_pattern("/docs/:slug"),
            parse_pattern("/docs/intro"),
        ];
        pats.sort_by(|a, b| {
            let ka: Vec<u8> = a.iter().map(Segment::rank).collect();
            let kb: Vec<u8> = b.iter().map(Segment::rank).collect();
            ka.cmp(&kb)
        });
        assert_eq!(pats[0], parse_pattern("/docs/intro"));
        assert_eq!(pats[2], parse_pattern("/docs/*rest"));
    }

    #[test]
    fn matches_params_and_catch_all() {
        let p = parse_pattern("/blog/:slug");
        assert_eq!(
            match_pattern(&p, &["blog", "hello%20world"]),
            Some(vec![("slug".into(), "hello world".into())])
        );
        assert_eq!(match_pattern(&p, &["blog"]), None);
        assert_eq!(match_pattern(&p, &["blog", "a", "b"]), None);
        let c = parse_pattern("/docs/*rest");
        assert_eq!(
            match_pattern(&c, &["docs", "a", "b"]),
            Some(vec![("rest".into(), "a/b".into())])
        );
        assert_eq!(match_pattern(&c, &["docs"]), None);
        assert_eq!(match_pattern(&parse_pattern("/"), &[]), Some(vec![]));
    }
}
