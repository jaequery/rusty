//! The route table and the request dispatcher. Runtime-agnostic: a server
//! adapter turns its request into a [`Request`] and calls [`App::handle`].

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;

use futures_util::FutureExt;
use serde::Serialize;

use crate::cache;
use crate::error::{Error, Result};
use crate::form::ActionResult;
use crate::http::{lock_state, percent_decode, Method, Request, Response, SharedState};
use crate::island::IslandAssets;
use crate::js::JsModule;
use crate::metadata::{inject_head, Metadata};
use crate::middleware::{Middleware, Next};
use crate::nav::Scripts;
use crate::stream::{
    self, BodyStream, Mode, Registry, RenderNotes, Scoped, SectionErrors, SharedRegistry,
    StreamResponse,
};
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
/// A Server Action from `page.rs` (see [`crate::form`]).
pub type ActionFn = for<'a> fn(&'a Request) -> BoxFuture<'a, Result<ActionResult>>;
/// A dynamic page's `generate_static_params()` (generated from `page.rs`).
pub type StaticParamsFn = fn() -> BoxFuture<'static, Result<Vec<Params>>>;

/// One set of values for a dynamic route's segments, returned by a page's
/// `generate_static_params()`: `Params::from([("slug", "hello-world")])`. A catch-all
/// segment (`[...rest]`) takes the whole rest of the path: `("rest", "guides/intro")`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params(Vec<(String, String)>);

impl Params {
    /// No values yet.
    pub fn new() -> Self {
        Params(Vec::new())
    }

    /// Sets `name` to `value` (replacing an earlier value of `name`).
    pub fn set(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let (name, value) = (name.into(), value.into());
        match self.0.iter_mut().find(|(k, _)| *k == name) {
            Some(slot) => slot.1 = value,
            None => self.0.push((name, value)),
        }
        self
    }

    /// The value of `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every `(name, value)`, in the order they were set.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

impl<K: Into<String>, V: Into<String>> FromIterator<(K, V)> for Params {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        iter.into_iter()
            .fold(Params::new(), |params, (k, v)| params.set(k, v))
    }
}

impl<K: Into<String>, V: Into<String>, const N: usize> From<[(K, V); N]> for Params {
    fn from(pairs: [(K, V); N]) -> Self {
        pairs.into_iter().collect()
    }
}

/// What `generate_static_params()` may return: `Vec<Params>` (or anything that converts
/// into `Params`), or a `Result` of it.
pub trait IntoStaticParams {
    /// Converts into `Result<Vec<Params>>`.
    fn into_static_params(self) -> Result<Vec<Params>>;
}

impl<P: Into<Params>> IntoStaticParams for Vec<P> {
    fn into_static_params(self) -> Result<Vec<Params>> {
        Ok(self.into_iter().map(Into::into).collect())
    }
}

impl<P: Into<Params>, E: Into<Error>> IntoStaticParams for std::result::Result<Vec<P>, E> {
    fn into_static_params(self) -> Result<Vec<Params>> {
        self.map_err(Into::into)?.into_static_params()
    }
}

/// One Server Action of a page: `action` (name `""`, a plain `POST`) or an `#[action]`
/// fn (`POST ?/name`, or a `_action=name` field).
#[derive(Clone, Copy)]
pub struct Action {
    /// `""` for the page's `action` fn, else the fn name.
    pub name: &'static str,
    /// Runs it.
    pub run: ActionFn,
    /// Whether cross-site posts are refused (`#[action(csrf = false)]` turns it off).
    pub csrf: bool,
}

/// A page route: its renderer plus the optional metadata chain, nearest `error.rs`
/// and cache settings.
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
    /// `REVALIDATE` / `DYNAMIC` from `page.rs` (see [`crate::cache`]).
    pub cache: Option<cache::Policy>,
    /// The Server Actions in `page.rs`: the page answers `POST` when there are any.
    pub actions: &'static [Action],
    /// `generate_static_params()` from a dynamic `page.rs`: the param sets prerendered by
    /// `rusty build` and written by `rusty build --static`.
    pub static_params: Option<StaticParamsFn>,
}

impl Page {
    /// A page with no metadata and the app-wide error page.
    pub const fn new(render: PageFn) -> Self {
        Page {
            render,
            metadata: None,
            error: None,
            section_error: None,
            cache: None,
            actions: &[],
            static_params: None,
        }
    }

    /// Sets `generate_static_params()`.
    pub const fn with_static_params(mut self, params: StaticParamsFn) -> Self {
        self.static_params = Some(params);
        self
    }

    /// Sets the Server Actions.
    pub const fn with_actions(mut self, actions: &'static [Action]) -> Self {
        self.actions = actions;
        self
    }

    /// Sets the metadata chain.
    pub const fn with_metadata(mut self, metadata: MetadataFn) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Sets the cache settings (`REVALIDATE` / `DYNAMIC` from `page.rs`).
    pub const fn with_cache(mut self, policy: cache::Policy) -> Self {
        self.cache = Some(policy);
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
    /// Whether the page exports `generate_static_params()`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub static_params: bool,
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
pub(crate) enum Segment {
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

pub(crate) fn parse_pattern(pattern: &str) -> Vec<Segment> {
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

pub(crate) fn match_pattern(pattern: &[Segment], path: &[&str]) -> Option<Vec<(String, String)>> {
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
    js_modules: &'static [JsModule],
    spa: bool,
    llms_txt: Option<&'static str>,
    routes_json: Option<&'static str>,
    middleware: Option<Middleware>,
    i18n: Option<&'static crate::i18n::I18n>,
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
            js_modules: &[],
            spa: true,
            llms_txt: None,
            routes_json: None,
            middleware: None,
            i18n: None,
        }
    }

    /// Serves every page in each of `config`'s locales (`/fr/about`) and detects the
    /// locale of unprefixed URLs. Set by the generated `app()` from `[i18n]` in
    /// `rusty.toml`; see [`crate::i18n`].
    pub fn with_i18n(mut self, config: &'static crate::i18n::I18n) -> Self {
        crate::i18n::install(config);
        self.i18n = Some(config);
        self
    }

    /// The app's locales, if it has any.
    pub fn i18n(&self) -> Option<&'static crate::i18n::I18n> {
        self.i18n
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

    /// Runs `middleware` (from `app/middleware.rs`) before route matching. Set by the
    /// generated `app()`; see [`crate::Next`].
    pub fn with_middleware(mut self, middleware: Middleware) -> Self {
        self.middleware = Some(middleware);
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

    /// Turns client navigation on (the default) or off. When on, every HTML page loads
    /// `/_rusty/nav.js`, which swaps same-site pages in place instead of reloading the
    /// document (see `crate::nav`). Off: pages ship no navigation script and links are
    /// plain links. One page or link opts out with `data-rusty-reload` instead.
    pub fn spa(mut self, on: bool) -> Self {
        self.spa = on;
        self
    }

    /// The scripts added to HTML pages: the islands loader, the JS islands loader and the
    /// navigation runtime.
    fn scripts(&self) -> Scripts {
        Scripts {
            islands: self.islands,
            js: self.js_modules,
            nav: self.spa,
        }
    }

    /// The island assets, when `rusty dev` or `rusty build` compiled `src/islands.rs`.
    pub fn islands(&self) -> Option<&IslandAssets> {
        self.islands.as_ref()
    }

    /// Registers what the build knows about the images in `public/` (intrinsic sizes,
    /// blurred previews and pre-generated variants), for [`Image`](crate::Image). The
    /// generated `app()` calls it with the table from `.rusty/images/manifest.json`.
    pub fn with_images(self, images: &'static [crate::image::ImageInfo]) -> Self {
        crate::image::register(images);
        self
    }

    /// Serves JS islands with these bundled modules (from `js/`, built into `.rusty/js/`):
    /// pages whose HTML contains a `<rusty-js>` get the JS island loader; other pages get no
    /// JavaScript. Set by the generated `app()`.
    pub fn with_js_modules(mut self, modules: &'static [JsModule]) -> Self {
        self.js_modules = modules;
        self
    }

    /// The bundled JS modules, when `rusty dev` or `rusty build` bundled `js/`.
    pub fn js_modules(&self) -> &'static [JsModule] {
        self.js_modules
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

    /// The handler of `manifest().routes[i]`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn handler(&self, i: usize) -> &Handler {
        &self.handlers[i]
    }

    /// Whether client navigation is on (pages load `/_rusty/nav.js`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spa_enabled(&self) -> bool {
        self.spa
    }

    /// The `not_found.rs` page (or the built-in one) for `req`, as a 404 response.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn not_found_page(&self, mut req: Request) -> Response {
        req.manifest = Some(self.manifest);
        self.render_not_found(&req).await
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

    async fn respond(&self, req: Request, allow_stream: bool) -> StreamResponse {
        self.respond_with(req, allow_stream, true).await.0
    }

    /// Answers `req` buffered, for `rusty build` (`crate::export`): no form tokens, and
    /// what the request state recorded: how the answer depends on the visitor, if it does,
    /// and whether it read the `Host` header.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn respond_static(&self, req: Request) -> (Response, Option<String>, bool) {
        let (response, state) = self.respond_with(req, false, false).await;
        let response = response.collect().await;
        let state = lock_state(&state);
        (response, state.reads.clone(), state.read_host)
    }

    async fn respond_with(
        &self,
        mut req: Request,
        allow_stream: bool,
        form_tokens: bool,
    ) -> (StreamResponse, SharedState) {
        req.manifest = Some(self.manifest);
        // A fresh cookie jar and session slot for this request (never one carried in
        // by a reused `Request`).
        req.state = SharedState::default();
        req.action = None;
        let state = req.state.clone();
        let is_head = *req.method() == Method::Head;
        let max_body = crate::form::max_body();
        if req.body().len() > max_body {
            eprintln!(
                "rusty: [RUSTY-E014] {} {}: request body of {} bytes is over the {max_body}-byte limit (RUSTY_MAX_BODY)",
                req.method(),
                req.path(),
                req.body().len()
            );
            return (
                StreamResponse::full(crate::form::body_too_large(max_body)),
                state,
            );
        }
        // `rusty dev`'s template patches: before middleware and routing.
        if let Some(response) = crate::hot::endpoint(&req) {
            return (StreamResponse::full(response), state);
        }
        let csrf = crate::csrf::context(&req);
        self.resolve_locale(&mut req);
        if matches!(req.method(), Method::Get | Method::Head) {
            let image = if req.path() == crate::image::IMAGE_PATH {
                Some(crate::image::serve(&req).await)
            } else {
                None
            };
            if let Some(response) = image.or_else(|| self.agent_file(&req)) {
                let response = if is_head {
                    response.body(Vec::new())
                } else {
                    response
                };
                return (StreamResponse::full(response), state);
            }
        }
        if let Some(redirect) = self.locale_redirect(&req) {
            return (StreamResponse::full(redirect), state);
        }
        let markdown = wants_markdown(&req);
        let locale = req.active_locale();
        let early = crate::i18n::WithLocale::new(locale, self.run_middleware(&mut req)).await;
        {
            // Name middleware as the reader, for `rusty build --static`.
            let mut s = lock_state(&state);
            if let Some(what) = s.reads.take() {
                s.reads = Some(format!("app/middleware.rs {what}"));
            }
        }
        let response = match early {
            Some(early) => early,
            None => {
                // Middleware may have rewritten the path into another locale.
                let locale = req.active_locale();
                crate::i18n::WithLocale::new(locale, self.route(req, allow_stream)).await
            }
        };
        let response = apply_head(&state, response).await;
        // The form token goes in after the page cache: a stored page never holds one.
        let response = if is_head || markdown || !form_tokens {
            response
        } else {
            crate::csrf::apply(csrf, response)
        };
        if !is_head {
            return (response, state);
        }
        let (head, body) = response.into_parts();
        let response = match body {
            // Pages answer HEAD buffered (and empty) themselves.
            Some(body) => StreamResponse::streaming(head, body),
            None => StreamResponse::full(head.body(Vec::new())),
        };
        (response, state)
    }

    /// Matches `req` to a route and answers it (after middleware).
    async fn route(&self, mut req: Request, allow_stream: bool) -> StreamResponse {
        let markdown = wants_markdown(&req);
        // An unprefixed page's locale comes from the cookie or `Accept-Language`.
        let vary = if self.i18n.is_some() && !req.locale_in_path {
            "Accept, Cookie, Accept-Language"
        } else {
            "Accept"
        };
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
                            let lifetime = page
                                .cache
                                .and_then(cache::Policy::lifetime)
                                .filter(|_| cache::enabled());
                            match lifetime {
                                Some(revalidate) => {
                                    self.cached_page(*page, info, req, markdown, revalidate)
                                        .await
                                }
                                None => self.render_page(*page, info, req, allow_stream).await,
                            }
                        }
                        Method::Post if !page.actions.is_empty() => {
                            let (response, rendered) =
                                self.run_action(*page, info, req, allow_stream).await;
                            is_page = rendered;
                            response
                        }
                        _ if !page.actions.is_empty() => {
                            StreamResponse::full(method_not_allowed("GET, HEAD, POST"))
                        }
                        _ => StreamResponse::full(method_not_allowed("GET, HEAD")),
                    },
                    // API routes are not localized: `/fr/api/x` is not `/api/x`.
                    Handler::Api(_) if req.locale_in_path => {
                        is_page = true;
                        StreamResponse::full(self.render_not_found(&req).await)
                    }
                    Handler::Api(methods) => {
                        StreamResponse::full(self.call_api(methods, info, req).await)
                    }
                }
            }
        };
        if is_page {
            negotiate(response, markdown, vary).await
        } else {
            response
        }
    }

    /// Runs `app/middleware.rs` when it applies to `req`. `None`: go on to the route
    /// (`req` may have been rewritten). `Some`: the response to send instead.
    async fn run_middleware(&self, req: &mut Request) -> Option<StreamResponse> {
        let mw = self.middleware.filter(|mw| mw.applies(req.path()))?;
        let outcome = AssertUnwindSafe((mw.run)(req)).catch_unwind().await;
        let next = match outcome {
            Ok(Ok(next)) => next,
            Ok(Err(err)) => return Some(self.middleware_failed(req, mw.file, err).await),
            Err(panic) => {
                let err = Error::internal(panic_message(&panic));
                return Some(self.middleware_failed(req, mw.file, err).await);
            }
        };
        match next {
            Next::Continue => None,
            Next::Redirect(location) => Some(StreamResponse::full(Response::redirect(&location))),
            Next::Respond(response) => Some(StreamResponse::full(response)),
            Next::Rewrite(target) => match crate::middleware::rewrite_target(&target) {
                Ok((path, query)) => {
                    req.rewrite(path, query);
                    None
                }
                Err(why) => {
                    // `why` never contains the target: it may carry cookie or request data.
                    eprintln!(
                        "rusty: [RUSTY-E113] {} {} ({}): {why}",
                        req.method(),
                        req.path(),
                        mw.file
                    );
                    let err = Error::internal("[RUSTY-E113] invalid rewrite target");
                    Some(self.middleware_failed(req, mw.file, err).await)
                }
            },
        }
    }

    /// The response when middleware failed: JSON (like a handler's `Err`) for a URL an
    /// API route serves, else `not_found.rs` for a 404 or the app's `error.rs`.
    async fn middleware_failed(&self, req: &Request, file: &str, err: Error) -> StreamResponse {
        if err.status() != 404 {
            log_error(req, file, &err);
        }
        let api = self
            .match_route(req.path())
            .is_some_and(|(info, _)| info.kind == RouteKind::Api);
        if api {
            let err = if err.status() >= 500 && !crate::dev::is_dev() {
                Error::new(err.status(), "Internal Server Error")
            } else {
                err
            };
            return StreamResponse::full(crate::http::IntoResponse::into_response(err));
        }
        if err.status() == 404 {
            return StreamResponse::full(self.render_not_found(req).await);
        }
        StreamResponse::full(self.render_error(req, err, None).await)
    }

    /// `/llms.txt`, `/_rusty/routes.json` and `/_rusty/nav.js`.
    fn agent_file(&self, req: &Request) -> Option<Response> {
        if req.locale_in_path {
            // `/fr/llms.txt`: the index with French links.
            return match (req.path(), self.i18n, req.locale) {
                ("/llms.txt", Some(config), Some(locale)) => self.llms_txt.map(|text| {
                    Response::new(200)
                        .header("content-type", "text/plain; charset=utf-8")
                        .body(crate::i18n::localize_llms_txt(config, text, locale))
                }),
                _ => None,
            };
        }
        match req.path() {
            crate::nav::NAV_SCRIPT_PATH => Some(crate::nav::serve(req)),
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

    /// Sets `req.locale`: from a leading locale segment (which is taken off the path), else
    /// detected from the `rusty-locale` cookie and `Accept-Language`.
    fn resolve_locale(&self, req: &mut Request) {
        req.locale = None;
        req.locale_in_path = false;
        req.i18n = self.i18n;
        let Some(config) = self.i18n else {
            return;
        };
        if req.path().starts_with("/_rusty/") {
            req.locale = Some(config.default_locale());
            return;
        }
        let (from_path, rest) = config.split(req.path());
        match from_path {
            Some(locale) => {
                let rest = rest.to_string();
                req.rewrite(&rest, None);
                req.locale = Some(locale);
                req.locale_in_path = true;
            }
            None => req.locale = Some(config.detect(req)),
        }
    }

    /// With `prefix_default = true`, an unprefixed page URL (`/`, `/about`) redirects
    /// (`307`) to the detected locale (`/fr`, `/fr/about`). API routes and framework
    /// files are never redirected.
    fn locale_redirect(&self, req: &Request) -> Option<Response> {
        let config = self.i18n.filter(|c| c.prefixes_default())?;
        if req.locale_in_path
            || !matches!(req.method(), Method::Get | Method::Head)
            || req.path().starts_with("/_rusty/")
        {
            return None;
        }
        if self
            .match_route(req.path())
            .is_some_and(|(info, _)| info.kind == RouteKind::Api)
        {
            return None;
        }
        let locale = req.locale.unwrap_or(config.default_locale());
        let mut location = config.localize(req.path(), locale);
        if !req.query().is_empty() {
            location.push('?');
            location.push_str(req.query());
        }
        Some(
            Response::new(307)
                .header("location", location)
                .header("vary", "Cookie, Accept-Language")
                .header("cache-control", "private, no-cache"),
        )
    }

    async fn render_page(
        &self,
        page: Page,
        info: &'static RouteInfo,
        req: Request,
        allow_stream: bool,
    ) -> StreamResponse {
        let reg = Registry::shared();
        let mut html = match render_shell(page, &req, &reg).await {
            Ok(html) => html,
            Err(err) => return self.page_failed(&req, info, page, err).await,
        };
        seal_head(&req);
        let is_head = *req.method() == Method::Head;
        if !stream::has_pending(&reg) {
            self.scripts().inject(&mut html);
            let response = Response::html(html);
            return StreamResponse::full(if is_head {
                response.body(Vec::new())
            } else {
                response
            });
        }

        let errors = SectionErrors::new(page.section_error.or(self.error_section), info.file);
        if !allow_stream || stream::wants_buffered(&req) {
            let body = drive_buffered(html, reg, &req, &errors, self.scripts()).await;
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
        let scripts = self.scripts();
        let body = BodyStream::new(move |sink| async move {
            let req = req;
            stream::drive(html, reg, mode, &req, &errors, scripts, |c| sink.push(c)).await;
        });
        StreamResponse::streaming(head, body)
    }

    /// A page with `REVALIDATE` / `DYNAMIC`: answered from the cache when it can be
    /// (see [`crate::cache`]), with `x-rusty-cache: HIT|MISS|STALE|BYPASS`.
    async fn cached_page(
        &self,
        page: Page,
        info: &'static RouteInfo,
        req: Request,
        markdown: bool,
        revalidate: Option<u64>,
    ) -> StreamResponse {
        let section_error = page.section_error.or(self.error_section);
        // A credentialed request may see a different page: never read or write the cache.
        if req.header_untracked("authorization").is_some() {
            let response = self.render_page(page, info, req, false).await;
            return with_header(response, cache::HEADER, "BYPASS");
        }
        let renderer = CacheRenderer {
            page,
            file: info.file,
            section_error,
            scripts: self.scripts(),
        };
        let key = cache::page_key(&req, markdown);
        // HEAD is rendered (and stored) as GET; `respond` drops the body.
        let render_req = req.as_get();
        match cache::lookup(&key).await {
            Some(cache::Hit::Fresh(entry)) => {
                return StreamResponse::full(entry.into_response().header(cache::HEADER, "HIT"));
            }
            Some(cache::Hit::Stale(entry)) => {
                if let Some(guard) = cache::Refresh::begin(&key) {
                    let job = refresh(renderer, render_req, markdown, revalidate, guard);
                    match &req.background {
                        Some(background) => background.spawn(Box::pin(job)),
                        None => job.await,
                    }
                }
                return StreamResponse::full(entry.into_response().header(cache::HEADER, "STALE"));
            }
            None => {}
        }
        let started = cache::now_us().unwrap_or(0);
        match render_cacheable(renderer, &render_req, markdown).await {
            Ok(rendered) => {
                let status = if rendered.storable {
                    let entry = cache::Entry::page(
                        key,
                        &rendered.response,
                        started,
                        revalidate,
                        &rendered.notes,
                        req.path(),
                    );
                    cache::store(entry).await;
                    "MISS"
                } else {
                    "BYPASS"
                };
                StreamResponse::full(rendered.response.header(cache::HEADER, status))
            }
            Err(err) => self.page_failed(&req, info, page, err).await,
        }
    }

    /// The response when a page's render failed: `not_found.rs` for a 404, else the
    /// nearest `error.rs`.
    async fn page_failed(
        &self,
        req: &Request,
        info: &RouteInfo,
        page: Page,
        err: Error,
    ) -> StreamResponse {
        if err.status() == 404 {
            return StreamResponse::full(self.render_not_found(req).await);
        }
        log_error(req, info.file, &err);
        StreamResponse::full(self.render_error(req, err, page.error).await)
    }

    /// Answers a `POST` to a page with Server Actions: picks the action (`?/name`, a
    /// `_action` field, or the page's `action`), refuses cross-site posts (unless the action
    /// opted out), runs it and turns its [`ActionResult`] into a response. The flag says
    /// whether the page itself was rendered (so it gets `Vary: Accept` and Markdown).
    async fn run_action(
        &self,
        page: Page,
        info: &'static RouteInfo,
        mut req: Request,
        allow_stream: bool,
    ) -> (StreamResponse, bool) {
        let from_query = action_from_query(req.query());
        let exempt = from_query
            .as_deref()
            .and_then(|name| page.actions.iter().find(|a| a.name == name))
            .is_some_and(|a| !a.csrf);
        // The fields carry the token and may name the action; an exempt action (a webhook)
        // may post any body, so it is not read here.
        let fields = if exempt {
            Vec::new()
        } else {
            match req.form_fields() {
                Ok(fields) => fields,
                // Not a form (JSON, ...): no fields, so no token either.
                Err(e) if e.status() == 415 => Vec::new(),
                Err(e) => {
                    log_error(&req, info.file, &e);
                    return (
                        StreamResponse::full(self.render_error(&req, e, page.error).await),
                        false,
                    );
                }
            }
        };
        let name = from_query.unwrap_or_else(|| {
            fields
                .iter()
                .find(|(k, _)| k == crate::form::ACTION_FIELD)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        });
        let Some(action) = page.actions.iter().find(|a| a.name == name) else {
            let err = if name.is_empty() {
                Error::new(
                    400,
                    "[RUSTY-E018] this page has no default `action`; post to `?/<name>` of one of its #[action] fns",
                )
            } else {
                Error::new(
                    404,
                    format!(
                        "[RUSTY-E018] this page has no action `{}`",
                        name.escape_debug()
                    ),
                )
            };
            log_error(&req, info.file, &err);
            let response = self.render_error(&req, err, page.error).await;
            return (StreamResponse::full(response), false);
        };
        if action.csrf {
            if let Err(err) = crate::csrf::check(&req, &fields) {
                log_error(&req, info.file, &err);
                return (
                    StreamResponse::full(self.render_error(&req, err, page.error).await),
                    false,
                );
            }
        }
        let result = match AssertUnwindSafe((action.run)(&req)).catch_unwind().await {
            Ok(result) => result,
            Err(panic) => Err(Error::internal(panic_message(&panic))),
        };
        match result {
            Ok(ActionResult::Redirect(location)) => {
                // `fetch` cannot follow a redirect to another origin: the client navigation
                // runtime gets the location in a header and goes there itself.
                // Only an http(s) URL is handed over: anything else (`javascript:`, `data:`)
                // would run in this origin if the client assigned it.
                let response = if crate::nav::is_nav(&req) && !is_local_path(&location) {
                    let head = Response::new(204);
                    if is_http_url(&location) {
                        head.header("x-rusty-location", location)
                    } else {
                        eprintln!(
                            "rusty: [RUSTY-E500] POST {} ({}): redirect to a non-http(s) location refused",
                            req.path(),
                            info.file
                        );
                        head
                    }
                } else {
                    Response::new(303).header("location", location)
                };
                (StreamResponse::full(response), false)
            }
            Ok(ActionResult::Response(response)) => (StreamResponse::full(response), false),
            Ok(ActionResult::Render { status, mut data }) => {
                if !data.ok {
                    let fields = if exempt {
                        req.form_fields().unwrap_or_default()
                    } else {
                        fields
                    };
                    data.values = fields
                        .into_iter()
                        .filter(|(k, _)| k != crate::csrf::FIELD && k != crate::form::ACTION_FIELD)
                        .collect();
                }
                req.action = Some(std::sync::Arc::new(data));
                let response = self.render_page(page, info, req, allow_stream).await;
                let response = if response.status_code() == 200 {
                    let (head, body) = response.into_parts();
                    let head = head.status(status);
                    match body {
                        Some(body) => StreamResponse::streaming(head, body),
                        None => StreamResponse::full(head),
                    }
                } else {
                    response
                };
                (response, true)
            }
            Err(err) => (self.page_failed(&req, info, page, err).await, false),
        }
    }

    async fn call_api(
        &self,
        methods: &[(Method, ApiFn)],
        info: &RouteInfo,
        req: Request,
    ) -> Response {
        // An explicit `HEAD` handler wins; without one, `HEAD` is answered by `GET`.
        // Either way `respond_with` sends the body empty.
        let find = |wanted: &Method| methods.iter().find(|(m, _)| m == wanted);
        let found = match find(req.method()) {
            None if *req.method() == Method::Head => find(&Method::Get),
            found => found,
        };
        let Some((_, handler)) = found else {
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

/// Renders a page's shell with `reg` as its `<Suspense>` registry: the page in its
/// layouts, the merged metadata in `<head>`, and the doctype. A panic becomes a 500.
async fn render_shell(page: Page, req: &Request, reg: &SharedRegistry) -> Result<String> {
    stream::set_locale(reg, req.active_locale());
    let render = async {
        let metadata = async {
            match page.metadata {
                Some(f) => f(req).await.map(Some),
                None => Ok(None),
            }
        };
        let (metadata, view) = futures_util::future::join(metadata, (page.render)(req)).await;
        Ok::<_, Error>((metadata?, view?))
    };
    let (metadata, view) = match AssertUnwindSafe(Scoped::new(reg.clone(), render))
        .catch_unwind()
        .await
    {
        Ok(rendered) => rendered?,
        Err(panic) => return Err(Error::internal(panic_message(&panic))),
    };
    let mut html = view.into_string();
    let og_locale_set = metadata
        .as_ref()
        .and_then(|m| m.open_graph.as_ref())
        .is_some_and(|og| og.locale.is_some());
    if let Some(metadata) = metadata {
        let tags = metadata.render();
        let has_title = metadata.title.is_some() || metadata.absolute_title.is_some();
        inject_head(&mut html, &tags, has_title);
    }
    localize_document(&mut html, req, og_locale_set);
    add_doctype(&mut html);
    Ok(html)
}

/// For an app with locales: `<html lang>`, and the `hreflang` / `og:locale` tags of a
/// whole document (a fragment without `<html>` is left alone).
fn localize_document(html: &mut String, req: &Request, og_locale_set: bool) {
    let Some((config, locale)) = req.active_locale() else {
        return;
    };
    if !html.contains("<html") {
        return;
    }
    crate::i18n::set_html_lang(html, locale);
    let tags = crate::i18n::head_tags(config, locale, req.path(), req.query(), og_locale_set);
    inject_head(html, &tags, false);
}

/// Resolves every `<Suspense>` section of `html` in place.
async fn drive_buffered(
    html: String,
    reg: SharedRegistry,
    req: &Request,
    errors: &SectionErrors,
    scripts: Scripts,
) -> String {
    let mut body = String::new();
    stream::drive(html, reg, Mode::Buffered, req, errors, scripts, |c| {
        body.push_str(&c)
    })
    .await;
    body
}

/// What renders a page for the cache, outside the `App` (so a background refresh can).
#[derive(Clone, Copy)]
struct CacheRenderer {
    page: Page,
    file: &'static str,
    section_error: Option<ErrorPageFn>,
    scripts: Scripts,
}

/// A page rendered for the cache.
struct Rendered {
    /// The full response (HTML, or Markdown when asked for).
    response: Response,
    /// Tags and windows of the data it read; whether it read headers.
    notes: RenderNotes,
    /// Whether it may be stored: not uncacheable, no failed section, `200`, no `Set-Cookie`.
    storable: bool,
}

/// Renders a page fully buffered, for the cache. Needs no `App`, so a background
/// refresh can run it after the response that triggered it was sent.
async fn render_cacheable(r: CacheRenderer, req: &Request, markdown: bool) -> Result<Rendered> {
    let reg = Registry::shared();
    let mut html = render_shell(r.page, req, &reg).await?;
    seal_head(req);
    let errors = SectionErrors::new(r.section_error, r.file);
    let response = if stream::has_pending(&reg) {
        Response::html(drive_buffered(html, reg.clone(), req, &errors, r.scripts).await)
            .header("x-rusty-render", "buffered")
    } else {
        r.scripts.inject(&mut html);
        Response::html(html)
    };
    let response = negotiate(StreamResponse::full(response), markdown, "Accept")
        .await
        .collect()
        .await;
    let notes = stream::notes(&reg);
    let section_failed = errors.failed.load(std::sync::atomic::Ordering::Relaxed);
    let personal = {
        let state = lock_state(&req.state);
        #[cfg(feature = "sessions")]
        let session = state.session.is_some();
        #[cfg(not(feature = "sessions"))]
        let session = false;
        !state.set_cookies.is_empty() || session
    };
    let storable = !notes.uncacheable
        && !personal
        && !section_failed
        && response.status_code() == 200
        && response.header_value("set-cookie").is_none();
    Ok(Rendered {
        response,
        notes,
        storable,
    })
}

/// Re-renders a stale page and replaces the stored copy. On failure the stale copy
/// stays (and is refreshed again by a later request); a page that turned personal is
/// dropped from the cache.
async fn refresh(
    renderer: CacheRenderer,
    req: Request,
    markdown: bool,
    revalidate: Option<u64>,
    guard: cache::Refresh,
) {
    let key = cache::page_key(&req, markdown);
    let started = cache::now_us().unwrap_or(0);
    let file = renderer.file;
    let rendered = AssertUnwindSafe(render_cacheable(renderer, &req, markdown))
        .catch_unwind()
        .await;
    let failure = match rendered {
        Ok(Ok(r)) if r.storable => {
            let entry =
                cache::Entry::page(key, &r.response, started, revalidate, &r.notes, req.path());
            cache::store(entry).await;
            None
        }
        Ok(Ok(r)) if r.notes.uncacheable => {
            cache::remove(&key).await;
            None
        }
        Ok(Ok(_)) => Some("a <Suspense> section failed".to_string()),
        Ok(Err(err)) => Some(err.message().to_string()),
        Err(panic) => Some(panic_message(&panic)),
    };
    if let Some(why) = failure {
        eprintln!(
            "rusty: [RUSTY-E093] GET {} ({file}): background revalidation failed, still serving the stale copy: {why}",
            req.path()
        );
    }
    drop(guard);
}

/// Marks the response head as decided once a page's shell rendered: cookies and
/// session changes from `<Suspense>` sections are dropped (`RUSTY-E098`), whether
/// the page is then streamed or buffered, so the result never depends on the client.
fn seal_head(req: &Request) {
    lock_state(&req.state).sent = true;
}

/// Saves the session and adds the cookies and response headers set while answering
/// the request (by middleware, a page or a handler) to the response head. Later cookies,
/// headers and session changes (from a streamed `<Suspense>` section) are dropped with
/// `RUSTY-E098`.
async fn apply_head(state: &SharedState, response: StreamResponse) -> StreamResponse {
    #[cfg(feature = "sessions")]
    let session_cookies = crate::session::commit(state).await;
    let (cookies, headers) = {
        let mut state = lock_state(state);
        state.sent = true;
        let cookies = std::mem::take(&mut state.set_cookies);
        let headers = std::mem::take(&mut state.headers);
        // The session cookie the framework computed wins over one set by hand.
        #[cfg(feature = "sessions")]
        let cookies = {
            let mut cookies = cookies;
            cookies.retain(|c| !session_cookies.iter().any(|s| s.same_slot(c)));
            cookies.extend(session_cookies);
            cookies
        };
        (cookies, headers)
    };
    if cookies.is_empty() && headers.is_empty() {
        return response;
    }
    let (mut head, body) = response.into_parts();
    for (name, value) in headers {
        // `vary` is merged, so `Vary: Accept` (Markdown negotiation) is kept.
        let value = match head.header_value(&name) {
            Some(old) if name.eq_ignore_ascii_case("vary") => {
                let mut tokens: Vec<String> =
                    old.split(',').map(|t| t.trim().to_string()).collect();
                for t in value.split(',').map(str::trim) {
                    if !t.is_empty() && !tokens.iter().any(|o| o.eq_ignore_ascii_case(t)) {
                        tokens.push(t.to_string());
                    }
                }
                tokens.join(", ")
            }
            _ => value,
        };
        head = head.header(name, value);
    }
    for cookie in cookies {
        head = head.set_cookie(cookie);
    }
    match body {
        Some(body) => StreamResponse::streaming(head, body),
        None => StreamResponse::full(head),
    }
}

/// Sets a header on a (buffered or streaming) response.
fn with_header(response: StreamResponse, name: &str, value: &str) -> StreamResponse {
    let (head, body) = response.into_parts();
    let head = head.header(name, value);
    match body {
        Some(body) => StreamResponse::streaming(head, body),
        None => StreamResponse::full(head),
    }
}

/// Whether `/_rusty/routes.json` is served: under `rusty dev`, or with `RUSTY_EXPOSE_ROUTES=1`.
fn routes_exposed() -> bool {
    crate::dev::is_dev() || std::env::var("RUSTY_EXPOSE_ROUTES").is_ok_and(|v| v == "1")
}

/// Whether the client asked for Markdown: `text/markdown` is acceptable (q > 0) and
/// ranked at least as high as `text/html`.
fn wants_markdown(req: &Request) -> bool {
    let Some(accept) = req.header_untracked("accept") else {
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
async fn negotiate(response: StreamResponse, markdown: bool, vary: &str) -> StreamResponse {
    let (head, body) = response.into_parts();
    let head = head.header("vary", vary);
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

/// Whether `location` is a path on this site (`/x`, `?q`), not `//host` or a URL.
fn is_local_path(location: &str) -> bool {
    match location.strip_prefix('/') {
        Some(rest) => !rest.starts_with('/') && !rest.starts_with('\\'),
        None => location.starts_with('?'),
    }
}

/// Whether `location` is an absolute `http:` / `https:` URL.
fn is_http_url(location: &str) -> bool {
    let l = location.trim_start().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// The action named by the query: `?/create` (SvelteKit style) gives `create`.
fn action_from_query(query: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let key = pair.split('=').next().unwrap_or("");
        let key = percent_decode(key);
        key.strip_prefix('/').map(str::to_string)
    })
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
        if let (Some(_), Some(locale)) = (self.i18n, crate::i18n::current_locale()) {
            crate::i18n::set_html_lang(&mut html, locale);
        }
        add_doctype(&mut html);
        self.scripts().inject(&mut html);
        Response::html(html).status(status)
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
