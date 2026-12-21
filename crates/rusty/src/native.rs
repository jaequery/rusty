//! The native server: tokio + hyper. Used by `rusty dev`, `rusty start` and Docker.
//!
//! Serves, in order:
//! 1. `/_rusty/globals.css` from `.rusty/globals.css` (the Tailwind output),
//! 2. `/_rusty/islands/rusty_islands-*` from `.rusty/islands/` (hashed island assets, cached forever),
//! 3. `/_rusty/js/*` from `.rusty/js/` (the bundled `js/` entries; cached forever outside
//!    `rusty dev`, where entry names carry no hash),
//! 4. `/_rusty/images/*` from `.rusty/images/` (the image copies `rusty build` wrote, cached forever),
//! 5. `/AGENTS.md` from the project root,
//! 6. files in `public/` at `/`,
//! 7. the app's routes (and `/_rusty/image`, the image optimizer). Pages with `<Suspense>` sections are sent with chunked
//!    transfer encoding as they render (see [`App::handle_stream`]).

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Component as PathComponent, Path, PathBuf};
use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, Limited, StreamBody};
use hyper::body::Frame;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use crate::app::App;
use crate::http::{Method, Request, Response};
use crate::stream::StreamResponse;

/// The body type the native server sends: buffered or streamed.
type Body = UnsyncBoxBody<Bytes, Infallible>;

/// The default largest request body the server reads (10 MiB). Set `RUSTY_MAX_BODY`
/// to change it (see [`crate::form::max_body`]).
pub const MAX_BODY: usize = crate::form::DEFAULT_MAX_BODY;

/// Where and what to serve.
#[derive(Clone, Debug)]
pub struct ServeConfig {
    /// Address to bind. From `HOST` (default `127.0.0.1`) and `PORT` (default `3000`).
    pub addr: SocketAddr,
    /// The project root holding `public/` and `.rusty/`. From `RUSTY_ROOT` (default: the current directory).
    pub root: PathBuf,
}

impl ServeConfig {
    /// Reads `HOST`, `PORT` and `RUSTY_ROOT`.
    pub fn from_env() -> std::io::Result<Self> {
        let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let port: u16 = match std::env::var("PORT") {
            Ok(p) => p.parse().map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("[RUSTY-E010] PORT must be a number, got `{p}`"),
                )
            })?,
            Err(_) => 3000,
        };
        let addr: SocketAddr = format!("{host}:{port}")
            .parse()
            .or_else(|_| format!("[{host}]:{port}").parse())
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("[RUSTY-E011] HOST must be an IP address, got `{host}`"),
                )
            })?;
        let root = match std::env::var("RUSTY_ROOT") {
            Ok(r) => PathBuf::from(r),
            Err(_) => std::env::current_dir()?,
        };
        Ok(ServeConfig { addr, root })
    }
}

/// Runs `app` on the native server until Ctrl-C. Configured from the environment
/// (see [`ServeConfig::from_env`]). Exits the process with status 1 if the server cannot start.
pub fn run(app: App) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--healthcheck") => std::process::exit(healthcheck()),
        Some("--prerender") | Some("--export") => std::process::exit(build_step(app, &args)),
        _ => {}
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("rusty: failed to start the tokio runtime");
    let result = runtime.block_on(async {
        let config = ServeConfig::from_env()?;
        #[cfg(feature = "sessions")]
        crate::secret::check_at_startup().map_err(std::io::Error::other)?;
        #[cfg(feature = "db")]
        migrate_on_start(&config.root)?;
        serve(app, config).await
    });
    if let Err(err) = result {
        eprintln!("rusty: {err}");
        std::process::exit(1);
    }
}

/// `<app binary> --prerender` and `<app binary> --export <dir> [--trailing-slash] [--host
/// <host>]`, run by `rusty build` and `rusty build --static` (see [`crate::export`]). Prints
/// one JSON report on stdout (`{"ok": bool, ...}`) and returns the exit code.
fn build_step(app: App, args: &[String]) -> i32 {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("rusty: cannot start the tokio runtime: {e}");
            return 1;
        }
    };
    let root = match std::env::var("RUSTY_ROOT") {
        Ok(r) => PathBuf::from(r),
        Err(_) => std::env::current_dir().unwrap_or_default(),
    };
    #[cfg(feature = "db")]
    if let Err(e) = migrate_on_start(&root) {
        eprintln!("rusty: {e}");
        return 1;
    }
    let report = runtime.block_on(async {
        if args[0] == "--prerender" {
            let done = crate::export::prerender(&app).await;
            serde_json::json!({ "ok": true, "prerender": done })
        } else {
            let mut opts = crate::export::Options::new(&root);
            let mut out = None;
            let mut rest = args[1..].iter();
            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--trailing-slash" => opts.trailing_slash = true,
                    "--host" => opts.host = rest.next().cloned().unwrap_or(opts.host),
                    dir => out = Some(PathBuf::from(dir)),
                }
            }
            let out = out.unwrap_or_else(|| root.join("dist"));
            match crate::export::export(&app, &opts, &out).await {
                Ok(report) => serde_json::json!({ "ok": true, "export": report }),
                Err(problems) => serde_json::json!({ "ok": false, "problems": problems }),
            }
        }
    });
    println!("{report}");
    if report["ok"] == true {
        0
    } else {
        1
    }
}

/// Applies pending `migrations/*.sql` before the server listens (feature `db`),
/// unless `RUSTY_MIGRATE=0`.
#[cfg(feature = "db")]
fn migrate_on_start(root: &Path) -> std::io::Result<()> {
    let dir = root.join("migrations");
    if std::env::var("RUSTY_MIGRATE").as_deref() == Ok("0") || !dir.is_dir() {
        return Ok(());
    }
    let applied =
        crate::db::migrate(&dir).map_err(|e| std::io::Error::other(e.message().to_string()))?;
    for name in applied {
        println!("rusty: applied migrations/{name}");
    }
    Ok(())
}

/// `<app binary> --healthcheck`: requests `GET /` (or `RUSTY_HEALTHCHECK_PATH`) from
/// the server on `127.0.0.1:$PORT` and returns the exit code: 0 for a 2xx or 3xx
/// answer within 5 seconds, 1 otherwise. For container health checks in images
/// without a shell or curl (the generated Dockerfile uses it).
fn healthcheck() -> i32 {
    use std::io::{Read, Write};
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    let path = std::env::var("RUSTY_HEALTHCHECK_PATH").unwrap_or_else(|_| "/".into());
    let timeout = std::time::Duration::from_secs(5);
    let result = (|| -> std::io::Result<u16> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = std::net::TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nUser-Agent: rusty-healthcheck\r\nConnection: close\r\n\r\n"
        )?;
        let mut head = [0u8; 64];
        let mut len = 0;
        while len < 12 {
            let n = stream.read(&mut head[len..])?;
            if n == 0 {
                break;
            }
            len += n;
        }
        let line = String::from_utf8_lossy(&head[..len]);
        line.split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| std::io::Error::other(format!("not an HTTP response: {line:?}")))
    })();
    match result {
        Ok(status) if (200..400).contains(&status) => 0,
        Ok(status) => {
            eprintln!("rusty: healthcheck: GET {path} answered {status}");
            1
        }
        Err(e) => {
            eprintln!("rusty: healthcheck: GET {path} on port {port} failed: {e}");
            1
        }
    }
}

/// Serves `app` until Ctrl-C.
pub async fn serve(app: App, config: ServeConfig) -> std::io::Result<()> {
    let listener = TcpListener::bind(config.addr).await.map_err(|e| {
        std::io::Error::new(
            e.kind(),
            format!("[RUSTY-E012] cannot listen on {}: {e}", config.addr),
        )
    })?;
    let local = listener.local_addr()?;
    let routes = app.manifest().routes.len();
    // Under `rusty dev` the CLI prints its own address (it proxies this one).
    if !crate::dev::is_dev() {
        println!("rusty: ready on http://{local} ({routes} routes)");
    }

    let state = Arc::new(State {
        app,
        root: config.root,
    });
    let shutdown = tokio::signal::ctrl_c();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                println!("rusty: shutting down");
                return Ok(());
            }
            accepted = listener.accept() => {
                let (stream, _) = match accepted {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("rusty: accept failed: {e}");
                        continue;
                    }
                };
                let state = state.clone();
                tokio::spawn(async move {
                    let service = service_fn(move |req| {
                        let state = state.clone();
                        async move { Ok::<_, Infallible>(state.respond(req).await) }
                    });
                    let _ = http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        }
    }
}

struct State {
    app: App,
    root: PathBuf,
}

impl State {
    async fn respond(&self, req: hyper::Request<hyper::body::Incoming>) -> hyper::Response<Body> {
        let method: Method = req.method().as_str().parse().unwrap_or(Method::Get);
        let uri = req
            .uri()
            .path_and_query()
            .map(|pq| pq.as_str().to_string())
            .unwrap_or_else(|| "/".into());
        let path = req.uri().path().to_string();

        if matches!(method, Method::Get | Method::Head) {
            if let Some(resp) = self.static_file(&path).await {
                let resp = if method == Method::Head {
                    resp.body(Vec::new())
                } else {
                    resp
                };
                return to_hyper(resp);
            }
        }

        let mut request = Request::new(method.clone(), &uri);
        for (name, value) in req.headers() {
            if let Ok(v) = value.to_str() {
                request = request.with_header(name.as_str(), v);
            }
        }
        let limit = crate::form::max_body();
        let declared = req
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        if declared.is_some_and(|n| n > limit as u64) {
            eprintln!("rusty: [RUSTY-E014] {method} {path}: request body is over the {limit}-byte limit (RUSTY_MAX_BODY)");
            return to_hyper(crate::form::body_too_large(limit));
        }
        let body = match Limited::new(req.into_body(), limit).collect().await {
            Ok(b) => b.to_bytes(),
            Err(_) => {
                eprintln!("rusty: [RUSTY-E014] {method} {path}: request body is over the {limit}-byte limit (RUSTY_MAX_BODY)");
                return to_hyper(crate::form::body_too_large(limit));
            }
        };
        let mut request = request.with_body(body.to_vec());
        // Stale cached pages are re-rendered after the response is sent.
        request.background = Some(crate::cache::Background::new(|job| {
            tokio::spawn(job);
        }));
        stream_to_hyper(self.app.handle_stream(request).await)
    }

    async fn static_file(&self, path: &str) -> Option<Response> {
        let mut cache = "no-cache";
        let file = if path == "/_rusty/globals.css" {
            self.root.join(".rusty").join("globals.css")
        } else if let Some(name) = path
            .strip_prefix(crate::ISLANDS_URL_PREFIX)
            .filter(|n| n.starts_with("rusty_islands-"))
        {
            // Content-hashed names: a new build means a new URL. Manifests are not served.
            cache = "public, max-age=31536000, immutable";
            safe_join(&self.root.join(".rusty").join("islands"), name)?
        } else if let Some(name) = path
            .strip_prefix(crate::JS_URL_PREFIX)
            .filter(|n| !n.starts_with("manifest"))
        {
            // `rusty build` hashes every file name; `rusty dev` keeps entries as `<name>.js`.
            if std::env::var("RUSTY_DEV").as_deref() != Ok("1") {
                cache = "public, max-age=31536000, immutable";
            }
            safe_join(&self.root.join(".rusty").join("js"), name)?
        } else if let Some(name) = path
            .strip_prefix(crate::image::IMAGES_URL_PREFIX)
            .filter(|n| !n.starts_with("manifest"))
        {
            // The resized copies `rusty build` wrote: content-hashed names.
            cache = "public, max-age=31536000, immutable";
            safe_join(&self.root.join(".rusty").join("images"), name)?
        } else if path == "/AGENTS.md" {
            self.root.join("AGENTS.md")
        } else {
            safe_join(&self.root.join("public"), path)?
        };
        let meta = tokio::fs::metadata(&file).await.ok()?;
        if !meta.is_file() {
            return None;
        }
        let bytes = tokio::fs::read(&file).await.ok()?;
        Some(
            Response::new(200)
                .header("content-type", content_type(&file))
                .header("cache-control", cache)
                .body(bytes),
        )
    }
}

/// Joins a URL path onto `base`, refusing `..`, absolute and empty paths.
fn safe_join(base: &Path, url_path: &str) -> Option<PathBuf> {
    let decoded = crate::http::percent_decode(url_path.trim_start_matches('/'));
    if decoded.is_empty() || decoded.contains('\\') || decoded.contains('\0') {
        return None;
    }
    let rel = Path::new(&decoded);
    if !rel
        .components()
        .all(|c| matches!(c, PathComponent::Normal(_)))
    {
        return None;
    }
    Some(base.join(rel))
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn to_hyper(resp: Response) -> hyper::Response<Body> {
    stream_to_hyper(StreamResponse::full(resp))
}

fn stream_to_hyper(resp: StreamResponse) -> hyper::Response<Body> {
    let (head, stream) = resp.into_parts();
    let (status, headers, body) = head.into_parts();
    let mut builder = hyper::Response::builder().status(status);
    for (k, v) in headers {
        builder = builder.header(k, v);
    }
    let body = match stream {
        // No content-length: hyper sends `transfer-encoding: chunked`, one chunk per section.
        Some(stream) => StreamBody::new(
            stream.map(|chunk| Ok::<_, Infallible>(Frame::data(Bytes::from(chunk)))),
        )
        .boxed_unsync(),
        None => Full::new(Bytes::from(body)).boxed_unsync(),
    };
    builder.body(body).unwrap_or_else(|_| {
        let mut r = hyper::Response::new(
            Full::new(Bytes::from_static(b"Internal Server Error")).boxed_unsync(),
        );
        *r.status_mut() = hyper::StatusCode::INTERNAL_SERVER_ERROR;
        r
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_refuses_traversal() {
        let base = Path::new("/srv/public");
        assert_eq!(
            safe_join(base, "/fonts/inter.woff2"),
            Some(PathBuf::from("/srv/public/fonts/inter.woff2"))
        );
        assert_eq!(safe_join(base, "/../secret"), None);
        assert_eq!(safe_join(base, "/a/%2e%2e/%2e%2e/secret"), None);
        assert_eq!(safe_join(base, "/"), None);
        assert_eq!(safe_join(base, "/a\\b"), None);
    }
}
