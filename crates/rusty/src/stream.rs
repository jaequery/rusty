//! Streaming SSR: `<Suspense>` sections and the chunked body they produce.
//!
//! Runtime-agnostic: only `futures-util`. A page renders its shell (layouts plus
//! everything outside `<Suspense>`) first. Each `<Suspense>` registers its future
//! in the request's registry and leaves a marker in the shell. The renderer then:
//!
//! * **in order** (default; works without JavaScript): sends the shell up to the
//!   first unresolved section, waits for it, sends its content in place and goes
//!   on. Sections still resolve concurrently.
//! * **out of order** (the client sent the `rusty-js=1` cookie): sends the whole
//!   shell with each section's fallback in place, then each section as it
//!   resolves inside a `<template>`, followed by a tiny inline script that
//!   swaps it in.
//!
//! The document's closing `</body></html>` is held back until every section is sent.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use futures_util::stream::{FuturesUnordered, Stream, StreamExt};
use futures_util::FutureExt;

use crate::app::{BoxFuture, ErrorPageFn, IntoPage};
use crate::error::{Error, Result};
use crate::http::{Request, Response};
use crate::view::{escape, IntoView, View};

/// The cookie the inline script sets; its presence selects out-of-order streaming.
pub const JS_COOKIE: &str = "rusty-js=1";

/// Swaps a resolved section (`<template id="rs-c-N">`) into the place marked by
/// `<template data-rs="N">…fallback…<!--/rs:N-->`.
const SWAP_SCRIPT: &str = r#"<script>window.$rs=function(n){var d=document,t=d.getElementById("rs-c-"+n),m=d.querySelector('template[data-rs="'+n+'"]');if(!t||!m)return;var p=m.parentNode,e=m.nextSibling;while(e&&!(e.nodeType===8&&e.data==="/rs:"+n)){var x=e.nextSibling;p.removeChild(e);e=x}if(e)p.removeChild(e);p.replaceChild(t.content,m);t.parentNode.removeChild(t)}</script>"#;

/// Remembers that this browser runs JavaScript, so later pages stream out of order.
const COOKIE_SCRIPT: &str =
    r#"<script>document.cookie="rusty-js=1; path=/; max-age=31536000; SameSite=Lax"</script>"#;

const MARKER_PREFIX: &str = "<!--rusty:suspense:";
const MARKER_SUFFIX: &str = "-->";

type SectionFuture = BoxFuture<'static, Result<View>>;

struct Section {
    id: usize,
    fallback: String,
    future: SectionFuture,
}

#[derive(Default)]
pub(crate) struct Registry {
    next: usize,
    pending: Vec<Section>,
    /// What the render touched, for the page cache (`crate::cache`).
    pub(crate) cache: RenderNotes,
    /// The request's locale: current while the shell and its sections render.
    locale: Option<crate::i18n::Active>,
}

/// What a render did that matters to the page cache.
#[derive(Clone, Debug, Default)]
pub(crate) struct RenderNotes {
    /// Tags of the cached data it read (`rusty::cache::cached`).
    pub(crate) tags: Vec<String>,
    /// The shortest revalidate window of that data, in seconds.
    pub(crate) revalidate: Option<u64>,
    /// It read request headers (its output may differ per visitor), or data cached
    /// with `Some(0)`: it must not be stored.
    pub(crate) uncacheable: bool,
}

pub(crate) type SharedRegistry = Arc<Mutex<Registry>>;

impl Registry {
    // On wasm32 sections hold non-`Send` futures; the Workers runtime is single-threaded.
    #[cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]
    pub(crate) fn shared() -> SharedRegistry {
        Arc::new(Mutex::new(Registry::default()))
    }
}

fn lock(reg: &SharedRegistry) -> std::sync::MutexGuard<'_, Registry> {
    reg.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn has_pending(reg: &SharedRegistry) -> bool {
    !lock(reg).pending.is_empty()
}

/// Renders with `reg` (the shell and its `<Suspense>` sections) see `locale` as the
/// current locale.
pub(crate) fn set_locale(reg: &SharedRegistry, locale: Option<crate::i18n::Active>) {
    lock(reg).locale = locale;
}

/// The cache notes collected while rendering with `reg`.
pub(crate) fn notes(reg: &SharedRegistry) -> RenderNotes {
    lock(reg).cache.clone()
}

/// Updates the notes of the page being rendered on this thread, if any.
pub(crate) fn note(f: impl FnOnce(&mut RenderNotes)) {
    let reg = CURRENT.with(|c| c.borrow().clone());
    if let Some(reg) = reg {
        f(&mut lock(&reg).cache);
    }
}

thread_local! {
    static CURRENT: RefCell<Option<SharedRegistry>> = const { RefCell::new(None) };
}

/// Runs `inner` with `reg` as the current registry on every poll, so
/// `suspense()` calls made while rendering land in this request's registry.
pub(crate) struct Scoped<F> {
    reg: SharedRegistry,
    inner: Pin<Box<F>>,
}

impl<F: Future> Scoped<F> {
    pub(crate) fn new(reg: SharedRegistry, inner: F) -> Self {
        Scoped {
            reg,
            inner: Box::pin(inner),
        }
    }
}

struct Restore(Option<SharedRegistry>);

impl Drop for Restore {
    fn drop(&mut self) {
        let prev = self.0.take();
        CURRENT.with(|c| *c.borrow_mut() = prev);
    }
}

impl<F: Future> Future for Scoped<F> {
    type Output = F::Output;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let prev = CURRENT.with(|c| c.borrow_mut().replace(self.reg.clone()));
        let _restore = Restore(prev);
        let locale = lock(&self.reg).locale;
        match locale {
            Some(locale) => crate::i18n::with_locale(Some(locale), || self.inner.as_mut().poll(cx)),
            None => self.inner.as_mut().poll(cx),
        }
    }
}

fn register(fallback: View, future: SectionFuture) -> View {
    let reg = CURRENT.with(|c| c.borrow().clone());
    let Some(reg) = reg else {
        // Not inside a page render (a `view!` in a unit test): nothing can await
        // the future, so the fallback is all there is.
        return fallback;
    };
    let mut reg = lock(&reg);
    let id = reg.next;
    reg.next += 1;
    reg.pending.push(Section {
        id,
        fallback: fallback.into_string(),
        future,
    });
    View::from_trusted_html(format!("{MARKER_PREFIX}{id}{MARKER_SUFFIX}"))
}

/// A section that renders when `future` resolves: the function form of
/// `<Suspense fallback={..}>..</Suspense>` in `view!`.
///
/// The page's shell is sent without waiting for it. Browsers that run
/// JavaScript see `fallback` first; without JavaScript the response pauses at
/// this point and continues in order. Bots get the fully rendered page.
///
/// `future` must be `'static`: move owned data into it (`let slug =
/// req.param("slug").unwrap_or_default().to_string();`). It may return `View` or
/// `Result<View>`; an error (or a panic) renders the nearest `error.rs` in place
/// of the section.
///
/// Outside a page render (a `view!` evaluated in a unit test), it returns `fallback`.
#[cfg(not(target_arch = "wasm32"))]
pub fn suspense<F>(fallback: impl IntoView, future: F) -> View
where
    F: Future + Send + 'static,
    F::Output: IntoPage,
{
    register(
        fallback.into_view(),
        Box::pin(async move { future.await.into_page() }),
    )
}

/// A section that renders when `future` resolves. See the native docs.
#[cfg(target_arch = "wasm32")]
pub fn suspense<F>(fallback: impl IntoView, future: F) -> View
where
    F: Future + 'static,
    F::Output: IntoPage,
{
    register(
        fallback.into_view(),
        Box::pin(async move { future.await.into_page() }),
    )
}

/// How a page with sections is delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// One buffered body, sections in place (bots, markdown, `App::handle`).
    Buffered,
    /// Sections are placed in document order (no JavaScript needed).
    InOrder,
    /// Fallbacks first, sections swapped in by an inline script.
    OutOfOrder,
}

enum Token {
    Text(String),
    Hole(usize),
}

fn tokenize(html: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find(MARKER_PREFIX) {
        let after = &rest[start + MARKER_PREFIX.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let id = after[..digits].parse::<usize>().ok();
        match (id, after[digits..].starts_with(MARKER_SUFFIX)) {
            (Some(id), true) => {
                if start > 0 {
                    out.push(Token::Text(rest[..start].to_string()));
                }
                out.push(Token::Hole(id));
                rest = &after[digits + MARKER_SUFFIX.len()..];
            }
            _ => {
                let keep = start + MARKER_PREFIX.len();
                out.push(Token::Text(rest[..keep].to_string()));
                rest = &rest[keep..];
            }
        }
    }
    if !rest.is_empty() {
        out.push(Token::Text(rest.to_string()));
    }
    out
}

/// Splits off a trailing `</body></html>` (with whitespace), to send it last.
fn split_suffix(html: &mut String) -> String {
    let lower = html.to_ascii_lowercase();
    let Some(body) = lower.rfind("</body>") else {
        return String::new();
    };
    let tail = lower[body + "</body>".len()..].trim();
    if tail.is_empty() || tail == "</html>" {
        html.split_off(body)
    } else {
        String::new()
    }
}

/// What the renderer needs to turn a failed section into markup.
pub(crate) struct SectionErrors {
    /// The nearest `error.rs`, without layouts.
    pub(crate) page: Option<ErrorPageFn>,
    /// The page file, for logs.
    pub(crate) file: &'static str,
    /// Set when a section failed (the page cache does not store such a page).
    pub(crate) failed: std::sync::atomic::AtomicBool,
}

impl SectionErrors {
    pub(crate) fn new(page: Option<ErrorPageFn>, file: &'static str) -> Self {
        SectionErrors {
            page,
            file,
            failed: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

type Outcome = (usize, std::thread::Result<Result<View>>);

struct Sections {
    reg: SharedRegistry,
    running: FuturesUnordered<BoxFuture<'static, Outcome>>,
    fallbacks: HashMap<usize, String>,
}

impl Sections {
    fn new(reg: SharedRegistry) -> Self {
        let mut s = Sections {
            reg,
            running: FuturesUnordered::new(),
            fallbacks: HashMap::new(),
        };
        s.drain();
        s
    }

    /// Starts sections registered since the last call. Returns whether any were.
    fn drain(&mut self) -> bool {
        let new: Vec<Section> = std::mem::take(&mut lock(&self.reg).pending);
        let any = !new.is_empty();
        for section in new {
            self.fallbacks.insert(section.id, section.fallback);
            let id = section.id;
            let fut = Scoped::new(self.reg.clone(), AssertUnwindSafe(section.future));
            self.running.push(Box::pin(async move {
                (id, AssertUnwindSafe(fut).catch_unwind().await)
            }));
        }
        any
    }

    async fn next(&mut self) -> Option<Outcome> {
        futures_util::future::poll_fn(|cx| loop {
            self.drain();
            let polled = self.running.poll_next_unpin(cx);
            // Sections registered during that poll (nested `<Suspense>`) must run too.
            let added = self.drain();
            match polled {
                Poll::Pending if added => continue,
                other => return other,
            }
        })
        .await
    }
}

async fn section_html(
    outcome: std::thread::Result<Result<View>>,
    id: usize,
    req: &Request,
    errors: &SectionErrors,
) -> String {
    let err = match outcome {
        Ok(Ok(view)) => return view.into_string(),
        Ok(Err(err)) => err,
        Err(panic) => Error::internal(crate::app::panic_message(&panic)),
    };
    errors
        .failed
        .store(true, std::sync::atomic::Ordering::Relaxed);
    eprintln!(
        "rusty: [RUSTY-E050] {} {} ({}): <Suspense> section {id} failed ({}): {}",
        req.method(),
        req.path(),
        errors.file,
        err.status(),
        err.message()
    );
    if let Some(page) = errors.page {
        match AssertUnwindSafe(page(req, &err)).catch_unwind().await {
            Ok(Ok(view)) => return view.into_string(),
            Ok(Err(e)) => eprintln!("rusty: [RUSTY-E050] error.rs failed too: {}", e.message()),
            Err(_) => eprintln!("rusty: [RUSTY-E050] error.rs panicked too"),
        }
    }
    let detail = if err.status() < 500 || crate::dev::is_dev() {
        err.message().to_string()
    } else {
        "This section could not be loaded.".to_string()
    };
    format!(
        "<div role=\"alert\" data-rusty-error=\"{}\">{}</div>",
        err.status(),
        escape(&detail)
    )
}

fn with_fallbacks(html: &str, fallbacks: &HashMap<usize, String>) -> String {
    let mut out = String::with_capacity(html.len());
    for token in tokenize(html) {
        match token {
            Token::Text(t) => out.push_str(&t),
            Token::Hole(id) => {
                let fallback = fallbacks.get(&id).map(String::as_str).unwrap_or("");
                out.push_str(&format!(
                    "<template data-rs=\"{id}\"></template>{fallback}<!--/rs:{id}-->"
                ));
            }
        }
    }
    out
}

/// Renders `shell` and its sections, calling `emit` with each chunk.
///
/// `scripts` go right before the held-back `</body></html>`: the islands loader when any
/// chunk (the shell or a section) rendered a `<rusty-island>`, the JS islands loader when
/// one rendered a `<rusty-js>`, and the navigation runtime. They are module scripts, so
/// they run once the whole document has arrived.
pub(crate) async fn drive(
    mut shell: String,
    reg: SharedRegistry,
    mode: Mode,
    req: &Request,
    errors: &SectionErrors,
    scripts: crate::nav::Scripts,
    mut emit: impl FnMut(String),
) {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    // Atomic only because the future must be `Send`; it never crosses threads concurrently.
    let seen_island = AtomicBool::new(false);
    let seen_js = AtomicBool::new(false);
    let seen = |chunk: &str| {
        if scripts.islands.is_some() && chunk.contains("<rusty-island") {
            seen_island.store(true, Relaxed);
        }
        if chunk.contains(crate::js::MARKER) {
            seen_js.store(true, Relaxed);
        }
    };
    let mut emit = |chunk: String| {
        seen(&chunk);
        emit(chunk)
    };
    let suffix = split_suffix(&mut shell);
    let mut sections = Sections::new(reg);
    match mode {
        Mode::Buffered | Mode::InOrder => {
            let mut queue: VecDeque<Token> = tokenize(&shell).into();
            let mut done: HashMap<usize, String> = HashMap::new();
            let mut cookie_sent = mode == Mode::Buffered;
            loop {
                let mut chunk = String::new();
                while let Some(front) = queue.pop_front() {
                    match front {
                        Token::Text(t) => chunk.push_str(&t),
                        Token::Hole(id) => match done.remove(&id) {
                            Some(html) => {
                                for t in tokenize(&html).into_iter().rev() {
                                    queue.push_front(t);
                                }
                            }
                            None => {
                                queue.push_front(Token::Hole(id));
                                break;
                            }
                        },
                    }
                }
                if queue.is_empty() {
                    emit(chunk);
                    break;
                }
                if !cookie_sent {
                    chunk.push_str(COOKIE_SCRIPT);
                    cookie_sent = true;
                }
                emit(chunk);
                match sections.next().await {
                    Some((id, outcome)) => {
                        let html = section_html(outcome, id, req, errors).await;
                        done.insert(id, html);
                    }
                    None => {
                        // A marker nobody registered (e.g. from `raw()`): drop it.
                        if let Some(Token::Hole(_)) = queue.front() {
                            queue.pop_front();
                        }
                    }
                }
            }
        }
        Mode::OutOfOrder => {
            emit(with_fallbacks(&shell, &sections.fallbacks));
            let mut script_sent = false;
            while let Some((id, outcome)) = sections.next().await {
                let html = section_html(outcome, id, req, errors).await;
                let inner = with_fallbacks(&html, &sections.fallbacks);
                let mut chunk = String::new();
                if !script_sent {
                    chunk.push_str(SWAP_SCRIPT);
                    script_sent = true;
                }
                chunk.push_str(&format!(
                    "<template id=\"rs-c-{id}\">{inner}</template><script>$rs({id})</script>"
                ));
                emit(chunk);
            }
        }
    }
    let tail = scripts.tail(seen_island.load(Relaxed), seen_js.load(Relaxed));
    if !tail.is_empty() {
        emit(tail);
    }
    if !suffix.is_empty() {
        emit(suffix);
    }
}

/// Whether `req` must get a fully buffered page: `HEAD`, `Accept: text/markdown`,
/// client navigations (`x-rusty-nav: 1`: the page is swapped in whole, see `crate::nav`)
/// and crawlers / link-preview bots (by `User-Agent`).
pub fn wants_buffered(req: &Request) -> bool {
    if *req.method() == crate::http::Method::Head || crate::nav::is_nav(req) {
        return true;
    }
    if req
        .header_untracked("accept")
        .is_some_and(|a| a.to_ascii_lowercase().contains("text/markdown"))
    {
        return true;
    }
    let ua = req
        .header_untracked("user-agent")
        .unwrap_or("")
        .to_ascii_lowercase();
    const BOTS: &[&str] = &[
        "bot",
        "crawl",
        "spider",
        "slurp",
        "facebookexternalhit",
        "embedly",
        "preview",
        "lighthouse",
    ];
    BOTS.iter().any(|b| ua.contains(b))
}

/// Whether the client announced JavaScript with the `rusty-js=1` cookie.
pub(crate) fn has_js(req: &Request) -> bool {
    req.headers_untracked()
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("cookie"))
        .flat_map(|(_, v)| v.split(';'))
        .any(|c| c.trim() == JS_COOKIE)
}

type Queue = Arc<Mutex<VecDeque<Vec<u8>>>>;

/// A streaming response body: chunks of bytes, produced as the page's sections
/// resolve. Runtime-agnostic: poll it from any executor (hyper on native,
/// Workers' `ReadableStream` on wasm). Implements [`Stream`].
pub struct BodyStream {
    queue: Queue,
    driver: Option<BoxFuture<'static, ()>>,
}

impl BodyStream {
    /// A stream fed by `drive`, which pushes chunks into the given sink.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new<F, Fut>(drive: F) -> Self
    where
        F: FnOnce(Sink) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let queue: Queue = Arc::default();
        let driver = drive(Sink(queue.clone()));
        BodyStream {
            queue,
            driver: Some(Box::pin(driver)),
        }
    }

    /// A stream fed by `drive`, which pushes chunks into the given sink.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn new<F, Fut>(drive: F) -> Self
    where
        F: FnOnce(Sink) -> Fut,
        Fut: Future<Output = ()> + 'static,
    {
        let queue: Queue = Arc::default();
        let driver = drive(Sink(queue.clone()));
        BodyStream {
            queue,
            driver: Some(Box::pin(driver)),
        }
    }

    fn pop(&self) -> Option<Vec<u8>> {
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
    }
}

/// Where the renderer pushes chunks.
pub(crate) struct Sink(Queue);

impl Sink {
    pub(crate) fn push(&self, chunk: String) {
        if !chunk.is_empty() {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push_back(chunk.into_bytes());
        }
    }
}

impl Stream for BodyStream {
    type Item = Vec<u8>;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Vec<u8>>> {
        loop {
            if let Some(chunk) = self.pop() {
                return Poll::Ready(Some(chunk));
            }
            let Some(driver) = self.driver.as_mut() else {
                return Poll::Ready(None);
            };
            match driver.as_mut().poll(cx) {
                Poll::Ready(()) => self.driver = None,
                Poll::Pending => {
                    if let Some(chunk) = self.pop() {
                        return Poll::Ready(Some(chunk));
                    }
                    return Poll::Pending;
                }
            }
        }
    }
}

/// A response whose body may still be streaming: what [`App::handle_stream`](crate::App::handle_stream) returns.
///
/// `head` carries the status and headers (and the whole body when not streaming).
pub struct StreamResponse {
    head: Response,
    body: Option<BodyStream>,
}

impl StreamResponse {
    /// A fully buffered response.
    pub fn full(response: Response) -> Self {
        StreamResponse {
            head: response,
            body: None,
        }
    }

    pub(crate) fn streaming(head: Response, body: BodyStream) -> Self {
        StreamResponse {
            head,
            body: Some(body),
        }
    }

    /// The status code.
    pub fn status_code(&self) -> u16 {
        self.head.status_code()
    }

    /// A header value, matched case-insensitively.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.head.header_value(name)
    }

    /// Whether the body is a stream (send it with chunked transfer encoding).
    pub fn is_streaming(&self) -> bool {
        self.body.is_some()
    }

    /// The head (status, headers; the full body when not streaming) and the
    /// body stream, if any. When a stream is returned, the head's body is empty.
    pub fn into_parts(self) -> (Response, Option<BodyStream>) {
        (self.head, self.body)
    }

    /// Waits for the whole body and returns a buffered [`Response`].
    pub async fn collect(self) -> Response {
        let Some(mut body) = self.body else {
            return self.head;
        };
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk);
        }
        self.head.body(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_markers() {
        let t = tokenize("a<!--rusty:suspense:3-->b<!--rusty:suspense:x-->");
        let kinds: Vec<String> = t
            .iter()
            .map(|t| match t {
                Token::Text(s) => format!("T{s}"),
                Token::Hole(i) => format!("H{i}"),
            })
            .collect();
        assert_eq!(kinds.concat(), "TaH3Tb<!--rusty:suspense:Tx-->");
    }

    #[test]
    fn splits_suffix() {
        let mut html = "<html><body>x</body>\n</html>\n".to_string();
        assert_eq!(split_suffix(&mut html), "</body>\n</html>\n");
        assert_eq!(html, "<html><body>x");
        let mut frag = "<p>x</p>".to_string();
        assert_eq!(split_suffix(&mut frag), "");
    }

    #[test]
    fn detects_bots_and_js() {
        assert!(wants_buffered(
            &Request::get("/").with_header("User-Agent", "Googlebot/2.1")
        ));
        assert!(wants_buffered(
            &Request::get("/").with_header("accept", "text/markdown")
        ));
        assert!(!wants_buffered(
            &Request::get("/").with_header("user-agent", "curl/8.5")
        ));
        assert!(has_js(
            &Request::get("/").with_header("cookie", "a=b; rusty-js=1")
        ));
        assert!(!has_js(
            &Request::get("/").with_header("cookie", "rusty-js=0")
        ));
    }
}
