//! The route table and the request dispatcher. Runtime-agnostic: a server
//! adapter turns its request into a [`Request`] and calls [`App::handle`].

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;

use futures_util::FutureExt;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::http::{percent_decode, Method, Request, Response};
use crate::island::IslandAssets;
use crate::metadata::{inject_head, Metadata};
use crate::stream::{self, BodyStream, Mode, Registry, Scoped, SectionErrors, StreamResponse};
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
/// An `error.rs` page: with its layouts applied for whole-page errors, bare for
/// a failed `<Suspense>` section.
pub type ErrorPageFn = for<'a> fn(&'a Request, &'a Error) -> BoxFuture<'a, Result<View>>;
/// A page's merged `metadata()` chain (generated from `layout.rs` and `page.rs`).
pub type MetadataFn = for<'a> fn(&'a Request) -> BoxFuture<'a, Result<Metadata>>;

/// A page route: its renderer plus the optional metadata chain and nearest `error.rs`.
#[derive(Clone, Copy)]
pub struct Page {
    /// Renders the page with its layouts applied.
    pub render: PageFn,
    /// Resolves the merged metadata of the layouts and the page.
    pub metadata: Option<MetadataFn>,
    /// The nearest `error.rs`, wrapped in the layouts at or above its folder.
    pub error: Option<ErrorPageFn>,
    /// The nearest `error.rs` without layouts, for failed `<Suspense>` sections.
    pub section_error: Option<ErrorPageFn>,
}

impl Page {
    /// A page with no metadata and the app-wide error page.
    pub const fn new(render: PageFn) -> Self {
        Page {
            render,
            metadata: None,
            error: None,
            section_error: None,
        }
    }

    /// Sets the metadata chain.
    pub const fn with_metadata(mut self, metadata: MetadataFn) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Sets the nearest `error.rs`: `page` with layouts, `section` without.
    pub const fn with_error(mut self, page: ErrorPageFn, section: ErrorPageFn) -> Self {
        self.error = Some(page);
        self.section_error = Some(section);
        self
    }
}

/// The handler for one entry of [`Manifest::routes`].
pub enum Handler {
    /// A page (`GET`/`HEAD` only).
    Page(Page),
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
    error_section: Option<ErrorPageFn>,
    islands: Option<IslandAssets>,
    llms_txt: Option<&'static str>,
    routes_json: Option<&'static str>,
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
            error_section: None,
            islands: None,
            llms_txt: None,
            routes_json: None,
        }
    }

    /// Serves `text` at `/llms.txt`. The generated `app()` sets the index built from
    /// `app/` (plus `app/llms.txt`); call this again to replace it.
    pub fn with_llms_txt(mut self, text: &'static str) -> Self {
        self.llms_txt = Some(text);
        self
    }

    /// Serves `json` at `/_rusty/routes.json` under `rusty dev` (`RUSTY_DEV=1`) or when
    /// `RUSTY_EXPOSE_ROUTES=1`. Set by the generated `app()`.
    pub fn with_routes_json(mut self, json: &'static str) -> Self {
        self.routes_json = Some(json);
        self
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

    /// Serves islands with these browser assets: pages whose HTML contains a
    /// `<rusty-island>` get the loader script; other pages get no JavaScript.
    pub fn with_islands(mut self, assets: IslandAssets) -> Self {
        self.islands = Some(assets);
        self
    }

    /// The island assets, when `rusty dev` or `rusty build` compiled `src/islands.rs`.
    pub fn islands(&self) -> Option<&IslandAssets> {
        self.islands.as_ref()
    }

    /// Uses `section` (`app/error.rs` without layouts) when a `<Suspense>` section
    /// fails and the page has no nearer `error.rs`.
    pub fn with_section_error(mut self, section: ErrorPageFn) -> Self {
        self.error_section = Some(section);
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

    /// Answers one request with a fully buffered response: `<Suspense>` sections
    /// are resolved and placed in order. Use [`App::handle_stream`] to stream.
    pub async fn handle(&self, req: Request) -> Response {
        self.respond(req, false).await.collect().await
    }

    /// Answers one request, streaming pages that contain `<Suspense>` sections:
    /// the shell first, each section when its future resolves. `HEAD`, bots and
    /// `Accept: text/markdown` requests still get a buffered body. The stream is
    /// `'static` and runtime-agnostic; server adapters send it chunked.
    pub async fn handle_stream(&self, req: Request) -> StreamResponse {
        self.respond(req, true).await
    }

    async fn respond(&self, mut req: Request, allow_stream: bool) -> StreamResponse {
        req.manifest = Some(self.manifest);
        let is_head = *req.method() == Method::Head;
        if matches!(req.method(), Method::Get | Method::Head) {
            if let Some(response) = self.agent_file(req.path()) {
                return StreamResponse::full(if is_head {
                    response.body(Vec::new())
                } else {
                    response
                });
            }
        }
        let markdown = wants_markdown(&req);
        let mut is_page = false;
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

        let response = match found {
            None => {
                is_page = true;
                StreamResponse::full(self.render_not_found(&req).await)
            }
            Some((i, params)) => {
                req.params = params;
                let info = &self.manifest.routes[i];
                match &self.handlers[i] {
                    Handler::Page(page) => match req.method() {
                        Method::Get | Method::Head => {
                            is_page = true;
                            self.render_page(*page, info, req, allow_stream).await
                        }
                        _ => StreamResponse::full(method_not_allowed("GET, HEAD")),
                    },
                    Handler::Api(methods) => {
                        StreamResponse::full(self.call_api(methods, info, req).await)
                    }
                }
            }
        };
        let response = if is_page {
            negotiate(response, markdown).await
        } else {
            response
        };
        if !is_head {
            return response;
        }
        let (head, body) = response.into_parts();
        match body {
            // Pages answer HEAD buffered (and empty) themselves.
            Some(body) => StreamResponse::streaming(head, body),
            None => StreamResponse::full(head.body(Vec::new())),
        }
    }

    /// `/llms.txt` and `/_rusty/routes.json`.
    fn agent_file(&self, path: &str) -> Option<Response> {
        match path {
            "/llms.txt" => self.llms_txt.map(|text| {
                Response::new(200)
                    .header("content-type", "text/plain; charset=utf-8")
                    .body(text)
            }),
            "/_rusty/routes.json" if routes_exposed() => self.routes_json.map(|json| {
                Response::new(200)
                    .header("content-type", "application/json")
                    .header("cache-control", "no-store")
                    .body(json)
            }),
            _ => None,
        }
    }

    async fn render_page(
        &self,
        page: Page,
        info: &'static RouteInfo,
        req: Request,
        allow_stream: bool,
    ) -> StreamResponse {
        let reg = Registry::shared();
        let render = async {
            let metadata = async {
                match page.metadata {
                    Some(f) => f(&req).await.map(Some),
                    None => Ok(None),
                }
            };
            let (metadata, view) = futures_util::future::join(metadata, (page.render)(&req)).await;
            Ok::<_, Error>((metadata?, view?))
        };
        let result = AssertUnwindSafe(Scoped::new(reg.clone(), render))
            .catch_unwind()
            .await;
        let (metadata, view) = match result {
            Ok(Ok(rendered)) => rendered,
            Ok(Err(err)) if err.status() == 404 => {
                return StreamResponse::full(self.render_not_found(&req).await)
            }
            Ok(Err(err)) => {
                log_error(&req, info.file, &err);
                return StreamResponse::full(self.render_error(&req, err, page.error).await);
            }
            Err(panic) => {
                let err = Error::internal(panic_message(&panic));
                log_error(&req, info.file, &err);
                return StreamResponse::full(self.render_error(&req, err, page.error).await);
            }
        };

        let mut html = view.into_string();
        if let Some(metadata) = metadata {
            let tags = metadata.render();
            let has_title = metadata.title.is_some() || metadata.absolute_title.is_some();
            inject_head(&mut html, &tags, has_title);
        }
        add_doctype(&mut html);
        let is_head = *req.method() == Method::Head;
        if !stream::has_pending(&reg) {
            self.inject_islands(&mut html);
            let response = Response::html(html);
            return StreamResponse::full(if is_head {
                response.body(Vec::new())
            } else {
                response
            });
        }

        let errors = SectionErrors {
            page: page.section_error.or(self.error_section),
            file: info.file,
        };
        if !allow_stream || stream::wants_buffered(&req) {
            let mut body = String::new();
            stream::drive(
                html,
                reg,
                Mode::Buffered,
                &req,
                &errors,
                self.islands,
                |c| body.push_str(&c),
            )
            .await;
            let response = Response::html(body).header("x-rusty-render", "buffered");
            return StreamResponse::full(if is_head {
                response.body(Vec::new())
            } else {
                response
            });
        }
        let mode = if stream::has_js(&req) {
            Mode::OutOfOrder
        } else {
            Mode::InOrder
        };
        let head = Response::html(String::new()).header(
            "x-rusty-render",
            if mode == Mode::OutOfOrder {
                "streamed-out-of-order"
            } else {
                "streamed-in-order"
            },
        );
        let islands = self.islands;
        let body = BodyStream::new(move |sink| async move {
            let req = req;
            stream::drive(html, reg, mode, &req, &errors, islands, |c| sink.push(c)).await;
        });
        StreamResponse::streaming(head, body)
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
                Ok(Ok(view)) => return self.html_response(404, view),
                Ok(Err(err)) => log_error(req, "app/not_found.rs", &err),
                Err(panic) => log_error(
                    req,
                    "app/not_found.rs",
                    &Error::internal(panic_message(&panic)),
                ),
            }
        }
        self.html_response(
            404,
            default_page(404, "This page could not be found.", req.path()),
        )
    }

    async fn render_error(
        &self,
        req: &Request,
        err: Error,
        nearest: Option<ErrorPageFn>,
    ) -> Response {
        let status = if err.status() >= 400 {
            err.status()
        } else {
            500
        };
        if let Some(page) = nearest.or(self.error) {
            match AssertUnwindSafe(page(req, &err)).catch_unwind().await {
                Ok(Ok(view)) => return self.html_response(status, view),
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
        self.html_response(status, default_page(status, &detail, req.path()))
    }
}

/// Whether `/_rusty/routes.json` is served: under `rusty dev`, or with `RUSTY_EXPOSE_ROUTES=1`.
fn routes_exposed() -> bool {
    crate::dev::is_dev() || std::env::var("RUSTY_EXPOSE_ROUTES").is_ok_and(|v| v == "1")
}

/// Whether the client asked for Markdown: `text/markdown` is acceptable (q > 0) and
/// ranked at least as high as `text/html`.
fn wants_markdown(req: &Request) -> bool {
    let Some(accept) = req.header("accept") else {
        return false;
    };
    let quality = |wanted: &str| -> Option<f32> {
        accept.split(',').find_map(|part| {
            let mut pieces = part.split(';');
            let media = pieces.next()?.trim();
            if !media.eq_ignore_ascii_case(wanted) {
                return None;
            }
            let q = pieces
                .filter_map(|p| p.trim().strip_prefix("q="))
                .find_map(|q| q.trim().parse::<f32>().ok())
                .unwrap_or(1.0);
            Some(q)
        })
    };
    match quality("text/markdown") {
        Some(md) if md > 0.0 => quality("text/html").is_none_or(|html| md >= html),
        _ => false,
    }
}

/// Adds `Vary: Accept` to a page response and converts its HTML to Markdown when asked.
/// Markdown requests are always rendered buffered (`stream::wants_buffered`), so a
/// streaming body only reaches here for HTML; it is collected first just in case.
async fn negotiate(response: StreamResponse, markdown: bool) -> StreamResponse {
    let (head, body) = response.into_parts();
    let head = head.header("vary", "Accept");
    let is_html = head
        .header_value("content-type")
        .is_some_and(|t| t.starts_with("text/html"));
    if !markdown || !is_html {
        return match body {
            Some(body) => StreamResponse::streaming(head, body),
            None => StreamResponse::full(head),
        };
    }
    let full = match body {
        Some(body) => StreamResponse::streaming(head, body).collect().await,
        None => head,
    };
    // HEAD keeps its empty body.
    let md = if full.body_bytes().is_empty() {
        String::new()
    } else {
        crate::markdown::html_to_markdown(&full.body_text())
    };
    StreamResponse::full(
        full.header("content-type", "text/markdown; charset=utf-8")
            .body(md),
    )
}

fn method_not_allowed(allow: &str) -> Response {
    Response::text("Method Not Allowed")
        .status(405)
        .header("allow", allow)
}

fn add_doctype(html: &mut String) {
    if html.trim_start().starts_with("<html") {
        html.insert_str(0, "<!DOCTYPE html>");
    }
}

impl App {
    fn html_response(&self, status: u16, view: View) -> Response {
        let mut html = view.into_string();
        add_doctype(&mut html);
        self.inject_islands(&mut html);
        Response::html(html).status(status)
    }

    /// Adds the islands loader to a complete page that renders an island.
    fn inject_islands(&self, html: &mut String) {
        if let Some(assets) = &self.islands {
            crate::island::inject_loader(html, assets);
        }
    }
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

pub(crate) fn panic_message(panic: &Box<dyn std::any::Any + Send>) -> String {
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
