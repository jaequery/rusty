//! `/_rusty/image?url=&w=&q=&f=`: the optimizer endpoint, and the Open Graph image route.
//!
//! The query is checked the same way everywhere (`RUSTY-E160` for a bad or not allowed
//! request). Then:
//!
//! * natively with feature `images`: the source (a `public/` file, or an allowed remote URL)
//!   is resized and encoded on a thread of its own and kept in [`crate::cache`] (memory,
//!   plus disk under `RUSTY_CACHE_DISK`);
//! * on Cloudflare Workers with `RUSTY_IMAGE_RESIZING=cloudflare`: the source is fetched
//!   through Cloudflare Image Resizing (`cf.image`);
//! * otherwise (Workers without Image Resizing, or a native build without `images`): a
//!   `307` to the original file, which is served as it is.

#[cfg(any(
    all(feature = "images", not(target_arch = "wasm32")),
    all(feature = "workers", target_arch = "wasm32")
))]
use super::Accepts;
use super::{allowed_widths, Format, DEFAULT_QUALITY};
use crate::config::config_var;
use crate::http::{Request, Response};
use crate::metadata::{Metadata, OpenGraph, Twitter};
use crate::view::View;

/// A checked optimizer request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) source: Source,
    pub(crate) width: u32,
    pub(crate) quality: u8,
    pub(crate) format: Option<Format>,
    /// `v`: the first characters of the source's content hash, when `<Image>` knew it.
    pub(crate) version: Option<String>,
}

/// Where the source image comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// A file in `public/`: `/hero.jpg`.
    Local(String),
    /// An `http(s)://` URL allowed by `RUSTY_IMAGE_REMOTE_PATTERNS`.
    Remote(String),
}

impl Source {
    fn url(&self) -> &str {
        match self {
            Source::Local(u) | Source::Remote(u) => u,
        }
    }
}

fn refuse(status: u16, message: impl std::fmt::Display) -> Response {
    Response::new(status)
        .header("content-type", "text/plain; charset=utf-8")
        .header("cache-control", "no-store")
        .body(format!("{message}\n"))
}

/// Checks the query of an optimizer request.
pub(crate) fn parse_query(req: &Request, remote_patterns: &[String]) -> Result<Query, Response> {
    let bad = |m: String| refuse(400, format!("[RUSTY-E160] {m}"));
    let url = req
        .query_param("url")
        .filter(|u| !u.is_empty())
        .ok_or_else(|| bad("`url` is required: /_rusty/image?url=/hero.jpg&w=640".into()))?;
    let width: u32 = req
        .query_param("w")
        .and_then(|w| w.parse().ok())
        .ok_or_else(|| bad("`w` (a width in pixels) is required".into()))?;
    let allowed = allowed_widths();
    if !allowed.contains(&width) {
        return Err(bad(format!(
            "width {width} is not allowed; use one of {allowed:?} (RUSTY_IMAGE_SIZES)"
        )));
    }
    let quality = match req.query_param("q") {
        None => DEFAULT_QUALITY,
        Some(q) => q
            .parse::<u8>()
            .ok()
            .filter(|q| (1..=100).contains(q))
            .ok_or_else(|| bad(format!("quality `{q}` must be a number from 1 to 100")))?,
    };
    let format = match req.query_param("f") {
        None => None,
        Some(f) => Some(
            Format::parse(&f)
                .ok_or_else(|| bad(format!("format `{f}` must be avif, webp, jpeg or png")))?,
        ),
    };
    let source = source(&url, remote_patterns).map_err(bad)?;
    Ok(Query {
        source,
        width,
        quality,
        format,
        version: req.query_param("v"),
    })
}

/// A local path in `public/`, or an allowed remote URL.
pub(crate) fn source(url: &str, remote_patterns: &[String]) -> Result<Source, String> {
    if url.starts_with('/') && !url.starts_with("//") {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        let unsafe_segment = path
            .split('/')
            .skip(1)
            .any(|s| s.is_empty() || s == "." || s == ".." || s.contains('\\') || s.contains('\0'));
        if unsafe_segment || path.starts_with("/_rusty/") {
            return Err(format!("`{url}` is not a file in public/"));
        }
        return Ok(Source::Local(path.to_string()));
    }
    if url.starts_with("https://") || url.starts_with("http://") {
        if remote_patterns.iter().any(|p| remote_allowed(url, p)) {
            return Ok(Source::Remote(url.to_string()));
        }
        return Err(format!(
            "`{url}` is not allowed: add its host to RUSTY_IMAGE_REMOTE_PATTERNS (e.g. `https://images.example.com/**`)"
        ));
    }
    Err(format!(
        "`{url}` must be a path in public/ (`/hero.jpg`) or an allowed https:// URL"
    ))
}

/// `RUSTY_IMAGE_REMOTE_PATTERNS`: comma- or space-separated patterns.
pub(crate) fn remote_patterns() -> Vec<String> {
    config_var("RUSTY_IMAGE_REMOTE_PATTERNS")
        .map(|v| {
            v.split([',', ' ', '\n'])
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether `url` matches `pattern`: `[scheme://]host[:port][/path]`. The scheme defaults to
/// `https`. The host may start with `*.` (any subdomain, not the bare domain). The path is
/// exact, or a prefix when it ends with `*` (`/photos/**`, `/photos/*`); no path = any.
pub(crate) fn remote_allowed(url: &str, pattern: &str) -> bool {
    let Some((scheme, authority, path)) = split_url(url) else {
        return false;
    };
    let (p_scheme, p_rest) = match pattern.split_once("://") {
        Some((s, rest)) => (s.to_ascii_lowercase(), rest),
        None => ("https".to_string(), pattern),
    };
    if p_scheme != scheme {
        return false;
    }
    let (p_host, p_path) = match p_rest.find('/') {
        Some(i) => (&p_rest[..i], &p_rest[i..]),
        None => (p_rest, ""),
    };
    let p_host = p_host.to_ascii_lowercase();
    let host_ok = match p_host
        .strip_prefix("*.")
        .or_else(|| p_host.strip_prefix("**."))
    {
        Some(domain) => {
            authority.len() > domain.len() + 1 && authority.ends_with(&format!(".{domain}"))
        }
        None => authority == p_host,
    };
    if !host_ok {
        return false;
    }
    if p_path.is_empty() || p_path == "/**" || p_path == "/*" {
        return true;
    }
    match p_path
        .strip_suffix("/**")
        .or_else(|| p_path.strip_suffix("/*"))
    {
        Some(prefix) => path.starts_with(&format!("{prefix}/")),
        None => match p_path.strip_suffix('*') {
            Some(prefix) => path.starts_with(prefix),
            None => path == p_path,
        },
    }
}

/// `(scheme, authority, path)` of an absolute http(s) URL; `None` with credentials in it.
fn split_url(url: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest[..end].to_ascii_lowercase();
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return None;
    }
    let path = rest[end..].split(['?', '#']).next().unwrap_or("");
    if path.split('/').any(|s| s == ".." || s == ".") {
        return None;
    }
    let path = if path.is_empty() { "/" } else { path };
    Some((scheme.to_ascii_lowercase(), authority, path.to_string()))
}

/// Answers `/_rusty/image`.
pub(crate) async fn serve(req: &Request) -> Response {
    let query = match parse_query(req, &remote_patterns()) {
        Ok(q) => q,
        Err(response) => return response,
    };
    optimize(req, query).await
}

/// A `307` to the original file: what a runtime without an optimizer serves.
#[allow(dead_code)] // unused natively with `images`
fn original(query: &Query) -> Response {
    Response::new(307)
        .header("location", query.source.url())
        .header("cache-control", "public, max-age=3600")
}

#[cfg(all(feature = "images", not(target_arch = "wasm32")))]
async fn optimize(req: &Request, query: Query) -> Response {
    native::optimize(req, query).await
}

#[cfg(all(feature = "workers", target_arch = "wasm32"))]
async fn optimize(req: &Request, query: Query) -> Response {
    if config_var("RUSTY_IMAGE_RESIZING").as_deref() != Some("cloudflare") {
        return original(&query);
    }
    let accepts = Accepts::from_header(req.header_untracked("accept").unwrap_or(""));
    match cloudflare::resize(req, &query, accepts).await {
        Ok(response) => response,
        Err(e) => {
            worker::console_error!("rusty: [RUSTY-E161] Cloudflare Image Resizing failed for {}: {e}; serving the original", query.source.url());
            original(&query)
        }
    }
}

#[cfg(not(any(
    all(feature = "images", not(target_arch = "wasm32")),
    all(feature = "workers", target_arch = "wasm32")
)))]
async fn optimize(_req: &Request, query: Query) -> Response {
    original(&query)
}

#[cfg(all(feature = "images", not(target_arch = "wasm32")))]
mod native {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{refuse, Accepts, Format, Query, Source};
    use crate::cache;
    use crate::config::size_var;
    use crate::http::{Request, Response};

    /// Encodes running at once.
    static RUNNING: AtomicUsize = AtomicUsize::new(0);

    struct Slot;
    impl Drop for Slot {
        fn drop(&mut self) {
            RUNNING.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn max_running() -> usize {
        crate::config::config_var("RUSTY_IMAGE_CONCURRENCY")
            .and_then(|v| v.parse().ok())
            .filter(|&n| n > 0)
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(2, |n| n.get()))
    }

    fn max_pixels() -> u64 {
        crate::config::config_var("RUSTY_IMAGE_MAX_PIXELS")
            .and_then(|v| v.parse().ok())
            .unwrap_or(40_000_000)
    }

    fn dev() -> bool {
        std::env::var("RUSTY_DEV").as_deref() == Ok("1")
    }

    /// The `public/` folder: `$RUSTY_ROOT/public`, else `./public`.
    fn public_dir() -> PathBuf {
        let root = std::env::var("RUSTY_ROOT")
            .map(PathBuf::from)
            .or_else(|_| std::env::current_dir())
            .unwrap_or_default();
        root.join("public")
    }

    fn read_local(path: &str, max_bytes: usize) -> Result<Vec<u8>, Response> {
        let public = public_dir();
        let file = public.join(path.trim_start_matches('/'));
        let not_found = || {
            refuse(
                404,
                format!("[RUSTY-E160] `{path}` is not a file in public/"),
            )
        };
        // Symlinks out of public/ are refused too.
        let (Ok(real), Ok(base)) = (file.canonicalize(), public.canonicalize()) else {
            return Err(not_found());
        };
        if !real.starts_with(&base) || !real.is_file() {
            return Err(not_found());
        }
        let len = real.metadata().map(|m| m.len()).unwrap_or(0);
        if len > max_bytes as u64 {
            return Err(too_large(len, max_bytes));
        }
        std::fs::read(&real).map_err(|_| not_found())
    }

    fn too_large(len: u64, max: usize) -> Response {
        refuse(
            413,
            format!("[RUSTY-E162] the image is {len} bytes, over the limit of {max} (RUSTY_IMAGE_MAX_BYTES)"),
        )
    }

    fn fetch_remote(url: &str, max_bytes: usize) -> Result<Vec<u8>, Response> {
        let failed = |e: String| refuse(502, format!("[RUSTY-E161] GET {url} failed: {e}"));
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(15)))
            // A redirect could leave the allowed hosts.
            .max_redirects(0)
            .build()
            .new_agent();
        let mut response = agent.get(url).call().map_err(|e| failed(e.to_string()))?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(max_bytes as u64 + 1)
            .read_to_vec()
            .map_err(|e| failed(e.to_string()))?;
        if bytes.len() > max_bytes {
            return Err(too_large(bytes.len() as u64, max_bytes));
        }
        Ok(bytes)
    }

    fn served(status: u16, bytes: Vec<u8>, format: Format, cache_control: &str) -> Response {
        Response::new(status)
            .header("content-type", format.mime())
            .header("cache-control", cache_control)
            .header("vary", "Accept")
            .header("x-content-type-options", "nosniff")
            .header(
                "content-security-policy",
                "script-src 'none'; frame-src 'none'; sandbox;",
            )
            .body(bytes)
    }

    pub(super) async fn optimize(req: &Request, query: Query) -> Response {
        let accepts = Accepts::from_header(req.header_untracked("accept").unwrap_or(""));
        // AVIF encodes slowly in debug builds: `rusty dev` prefers WebP.
        let accepts = Accepts {
            avif: accepts.avif && !(dev() && accepts.webp),
            ..accepts
        };
        let class = match query.format {
            Some(f) => f.ext(),
            None if accepts.avif => "a",
            None if accepts.webp => "w",
            None => "o",
        };
        let max_bytes = size_var("RUSTY_IMAGE_MAX_BYTES", 20 << 20);
        let caching = cache::enabled();

        // Remote sources: cached by URL for a day, before fetching anything.
        let remote_key = match &query.source {
            Source::Remote(url) => Some(format!(
                "image:remote:{url}:{}:{}:{class}",
                query.width, query.quality
            )),
            Source::Local(_) => None,
        };
        if let (Some(key), true) = (&remote_key, caching) {
            if let Some(cache::Hit::Fresh(entry)) = cache::lookup(key).await {
                return entry.into_response();
            }
        }

        let source = query.source.clone();
        let loaded = cache::on_thread(move || match &source {
            Source::Local(path) => read_local(path, max_bytes),
            Source::Remote(url) => fetch_remote(url, max_bytes),
        })
        .await;
        let bytes = match loaded {
            Some(Ok(bytes)) => bytes,
            Some(Err(response)) => return response,
            None => return refuse(500, "[RUSTY-E161] reading the image failed"),
        };
        let hash = super::super::content_hash(&bytes);
        let cache_control = if dev() {
            "no-cache".to_string()
        } else {
            match (&query.source, &query.version) {
                // The URL names this exact content: it never changes.
                (Source::Local(_), Some(v)) if hash.starts_with(v.as_str()) && v.len() >= 8 => {
                    "public, max-age=31536000, immutable".to_string()
                }
                (Source::Remote(_), _) => "public, max-age=86400".to_string(),
                _ => "public, max-age=3600".to_string(),
            }
        };
        let key = remote_key
            .unwrap_or_else(|| format!("image:{hash}:{}:{}:{class}", query.width, query.quality));
        if caching {
            if let Some(cache::Hit::Fresh(entry) | cache::Hit::Stale(entry)) =
                cache::lookup(&key).await
            {
                let format = entry
                    .headers
                    .iter()
                    .find(|(k, _)| k == "content-type")
                    .and_then(|(_, v)| v.strip_prefix("image/"))
                    .and_then(Format::parse)
                    .unwrap_or(Format::Jpeg);
                return served(entry.status, entry.body, format, &cache_control);
            }
        }

        if RUNNING.fetch_add(1, Ordering::SeqCst) >= max_running() {
            RUNNING.fetch_sub(1, Ordering::SeqCst);
            return refuse(
                503,
                "[RUSTY-E163] too many images are being resized; try again",
            )
            .header("retry-after", "1");
        }
        let slot = Slot;
        let (width, quality, format) = (query.width, query.quality, query.format);
        let encoded = cache::on_thread(move || {
            let _slot = slot;
            super::super::optimize(&bytes, width, quality, format, accepts, max_pixels())
        })
        .await;
        let optimized = match encoded {
            Some(Ok(o)) => o,
            Some(Err(e)) => {
                if e.status() >= 500 {
                    eprintln!("rusty: {} ({})", e.message(), query.source.url());
                }
                return refuse(e.status(), e.message());
            }
            None => return refuse(500, "[RUSTY-E161] resizing the image panicked"),
        };
        let response = served(200, optimized.bytes, optimized.format, &cache_control);
        if caching {
            if let Some(now) = cache::now_us() {
                cache::store(cache::Entry {
                    key,
                    status: 200,
                    headers: vec![("content-type".into(), optimized.format.mime().into())],
                    created: now,
                    revalidate: matches!(query.source, Source::Remote(_)).then_some(86_400),
                    tags: Vec::new(),
                    body: response.body_bytes().to_vec(),
                })
                .await;
            }
        }
        response
    }
}

#[cfg(all(feature = "workers", target_arch = "wasm32"))]
mod cloudflare {
    use worker::{
        CfProperties, Fetch, RequestInit, ResizeConfig, ResizeFit, ResizeFormat, ResizeQuality,
        ResizeQualityLiteral,
    };

    use super::{Accepts, Format, Query, Source};
    use crate::http::{Request, Response};

    /// Fetches the source through Cloudflare Image Resizing (`cf.image`).
    pub(super) async fn resize(
        req: &Request,
        query: &Query,
        accepts: Accepts,
    ) -> worker::Result<Response> {
        let url = match &query.source {
            Source::Remote(url) => url.clone(),
            Source::Local(path) => {
                let host = req.header_untracked("host").unwrap_or("localhost");
                format!("https://{host}{path}")
            }
        };
        let format = match query.format {
            Some(Format::Avif) => ResizeFormat::Avif,
            Some(Format::Webp) => ResizeFormat::Webp,
            Some(Format::Jpeg) => ResizeFormat::Jpeg,
            Some(Format::Png) => ResizeFormat::Png,
            None if accepts.avif => ResizeFormat::Avif,
            None if accepts.webp => ResizeFormat::Webp,
            None => ResizeFormat::Jpeg,
        };
        let quality = match query.quality {
            90.. => ResizeQualityLiteral::High,
            75..=89 => ResizeQualityLiteral::MediumHigh,
            50..=74 => ResizeQualityLiteral::MediumLow,
            _ => ResizeQualityLiteral::Low,
        };
        let mut init = RequestInit::new();
        init.with_cf_properties(CfProperties {
            image: Some(ResizeConfig {
                width: Some(query.width as usize),
                fit: Some(ResizeFit::ScaleDown),
                format: Some(format),
                quality: Some(ResizeQuality::Literal(quality)),
                ..Default::default()
            }),
            ..Default::default()
        });
        let request = worker::Request::new_with_init(&url, &init)?;
        let mut response = Fetch::Request(request).send().await?;
        let status = response.status_code();
        if status != 200 {
            return Err(worker::Error::RustError(format!("status {status}")));
        }
        let content_type = response
            .headers()
            .get("content-type")?
            .unwrap_or_else(|| "application/octet-stream".into());
        let bytes = response.bytes().await?;
        Ok(Response::new(200)
            .header("content-type", content_type)
            .header("cache-control", "public, max-age=86400")
            .header("vary", "Accept")
            .body(bytes))
    }
}

/// The answer of a generated `opengraph_image.rs` route: the view (SVG markup) rendered to
/// a PNG of `size`, cached like a page (until `revalidate_path` of the page it belongs to).
#[doc(hidden)]
pub async fn og_image_response(
    req: &Request,
    view: crate::Result<View>,
    size: (u32, u32),
) -> Response {
    let view = match view {
        Ok(view) => view,
        Err(e) => {
            eprintln!("rusty: [RUSTY-E164] {} failed: {}", req.path(), e.message());
            return refuse(e.status().max(400), format!("[RUSTY-E164] {}", e.message()));
        }
    };
    #[cfg(feature = "og")]
    {
        let key = format!("og:{}?{}", req.path(), req.query());
        let page = req
            .path()
            .strip_suffix("/opengraph-image")
            .filter(|p| !p.is_empty())
            .unwrap_or("/");
        let caching = crate::cache::enabled();
        if caching {
            if let Some(crate::cache::Hit::Fresh(entry) | crate::cache::Hit::Stale(entry)) =
                crate::cache::lookup(&key).await
            {
                return entry.into_response().header(crate::cache::HEADER, "HIT");
            }
        }
        let started = crate::cache::now_us();
        let png = match super::og::render_png(view.as_str(), size) {
            Ok(png) => png,
            Err(e) => {
                eprintln!("rusty: [RUSTY-E164] {}: {e}", req.path());
                return refuse(500, format!("[RUSTY-E164] {e}"));
            }
        };
        let response = Response::new(200)
            .header("content-type", "image/png")
            .header("cache-control", "public, max-age=3600")
            .body(png);
        if let (true, Some(now)) = (caching, started) {
            let mut entry = crate::cache::Entry::page(
                key,
                &response,
                now,
                None,
                &crate::stream::RenderNotes::default(),
                page,
            );
            entry.headers.retain(|(k, _)| k != crate::cache::HEADER);
            crate::cache::store(entry).await;
            return response.header(crate::cache::HEADER, "MISS");
        }
        response
    }
    #[cfg(not(feature = "og"))]
    {
        let _ = (view, size);
        eprintln!(
            "rusty: [RUSTY-E165] {} needs the `og` feature of rusty: add \"og\" to its features in Cargo.toml (AGENTS.md, \"Optional features\")",
            req.path()
        );
        refuse(
            501,
            "[RUSTY-E165] opengraph_image.rs needs the `og` feature of rusty: add \"og\" to its features in Cargo.toml (AGENTS.md, \"Optional features\")",
        )
    }
}

/// Adds the Open Graph image at `pattern` (`/blog/:slug/opengraph-image`, filled from the
/// request's params) to a page's metadata, unless the page set images itself. Absolute
/// when `RUSTY_SITE_URL` is set (`https://example.com`).
#[doc(hidden)]
pub fn og_metadata(mut meta: Metadata, pattern: &str, req: &Request) -> Metadata {
    let mut path = String::new();
    for segment in pattern.split('/').filter(|s| !s.is_empty()) {
        path.push('/');
        match segment
            .strip_prefix(':')
            .or_else(|| segment.strip_prefix('*'))
        {
            Some(name) => path.push_str(req.param(name).unwrap_or_default()),
            None => path.push_str(segment),
        }
    }
    let url = match config_var("RUSTY_SITE_URL") {
        Some(base) => format!("{}{path}", base.trim_end_matches('/')),
        None => path,
    };
    let og = meta.open_graph.get_or_insert_with(OpenGraph::default);
    if og.images.is_empty() {
        og.images.push(url.clone());
    }
    let tw = meta.twitter.get_or_insert_with(Twitter::default);
    if tw.images.is_empty() {
        tw.images.push(url);
        if tw.card.is_none() {
            tw.card = Some("summary_large_image".into());
        }
    }
    meta
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Method;

    fn get(uri: &str) -> Request {
        Request::new(Method::Get, uri)
    }

    #[test]
    fn checks_the_query() {
        let ok = parse_query(
            &get("/_rusty/image?url=%2Fhero.jpg&w=640&q=80&f=webp&v=abc"),
            &[],
        )
        .unwrap();
        assert_eq!(ok.source, Source::Local("/hero.jpg".into()));
        assert_eq!(
            (ok.width, ok.quality, ok.format),
            (640, 80, Some(Format::Webp))
        );
        assert_eq!(ok.version.as_deref(), Some("abc"));
        let status = |uri: &str| parse_query(&get(uri), &[]).unwrap_err().status_code();
        assert_eq!(status("/_rusty/image?w=640"), 400);
        assert_eq!(status("/_rusty/image?url=/a.jpg"), 400);
        assert_eq!(status("/_rusty/image?url=/a.jpg&w=641"), 400);
        assert_eq!(status("/_rusty/image?url=/a.jpg&w=640&q=0"), 400);
        assert_eq!(status("/_rusty/image?url=/a.jpg&w=640&f=bmp"), 400);
        assert_eq!(status("/_rusty/image?url=/../secret&w=640"), 400);
        assert_eq!(status("/_rusty/image?url=/a/./b.jpg&w=640"), 400);
        assert_eq!(status("/_rusty/image?url=//evil.com/a.jpg&w=640"), 400);
        assert_eq!(status("/_rusty/image?url=/_rusty/image&w=640"), 400);
        assert_eq!(
            status("/_rusty/image?url=https://evil.com/a.jpg&w=640"),
            400
        );
        assert_eq!(status("/_rusty/image?url=file:///etc/passwd&w=640"), 400);
    }

    #[test]
    fn remote_patterns_allow_only_listed_hosts() {
        let p = vec![
            "https://images.example.com/photos/**".to_string(),
            "*.cdn.test".to_string(),
        ];
        let allowed = |u: &str| source(u, &p).is_ok();
        assert!(allowed("https://images.example.com/photos/a.jpg"));
        assert!(allowed("https://images.example.com/photos/x/y.jpg?w=1"));
        assert!(!allowed("https://images.example.com/other/a.jpg"));
        assert!(!allowed("http://images.example.com/photos/a.jpg"));
        assert!(!allowed("https://images.example.com.evil.com/photos/a.jpg"));
        assert!(!allowed("https://user@images.example.com/photos/a.jpg"));
        assert!(!allowed("https://images.example.com/photos/../secret"));
        assert!(allowed("https://a.cdn.test/x.png"));
        assert!(allowed("https://a.b.cdn.test/x.png"));
        assert!(!allowed("https://cdn.test/x.png"));
        assert!(!allowed("https://evilcdn.test/x.png"));
        assert!(remote_allowed(
            "https://x.test:8443/a",
            "https://x.test:8443"
        ));
        assert!(!remote_allowed("https://x.test:8443/a", "https://x.test"));
    }

    #[test]
    fn og_metadata_fills_params_and_keeps_page_images() {
        let mut req = get("/blog/hello");
        req.params = vec![("slug".into(), "hello".into())];
        let meta = og_metadata(Metadata::default(), "/blog/:slug/opengraph-image", &req);
        let html = meta.render();
        assert!(
            html.contains(r#"<meta property="og:image" content="/blog/hello/opengraph-image">"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<meta name="twitter:image" content="/blog/hello/opengraph-image">"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#),
            "{html}"
        );
        let own = Metadata::new().open_graph(OpenGraph {
            images: vec!["/mine.png".into()],
            ..Default::default()
        });
        let html = og_metadata(own, "/opengraph-image", &req).render();
        assert!(
            html.contains(r#"content="/mine.png""#)
                && !html.contains(r#"property="og:image" content="/opengraph-image""#),
            "{html}"
        );
    }
}
