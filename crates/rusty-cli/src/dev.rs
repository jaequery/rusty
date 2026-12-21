//! `rusty dev`: build, run, watch, rebuild, live-reload.
//!
//! The CLI listens on `--port` and proxies to the app, which runs on a private
//! port. That lets the browser stay connected across rebuilds:
//!
//! * `/_rusty/dev/events` is a Server-Sent Events stream: `reload` after a rebuild
//!   (or a failed one), `css` after Tailwind rewrites the stylesheet.
//! * HTML responses get a small reload script injected before `</body>`. The app
//!   itself never ships it. Bodies are passed through chunk by chunk, so streamed
//!   pages (`<Suspense>`) stay streamed.
//! * While the last build failed, every request gets the error overlay (500).
//! * `src/islands.rs` is compiled to WASM before every app build (see `islands.rs`).
//! * `js/` is bundled with esbuild before every app build, and again on every change in
//!   `js/`, `package.json` or the lockfile: then the page reloads without restarting the
//!   app (entry names carry no hash in dev). Bundle errors show in the overlay.
//!
//! With `--json`, stdout carries one JSON object per line instead of the usual messages:
//! `{"event":"ready","url":..}`, `{"event":"change","change":..,"file":..}`,
//! `{"event":"build","ok":true,"ms":..}`, `{"event":"build","ok":false,"diagnostics":[..]}`,
//! `{"event":"css"}`, `{"event":"warning","diagnostics":[..]}` and `{"event":"stopping"}`.

use std::convert::Infallible;
use std::net::{SocketAddr, TcpListener as StdListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{combinators::UnsyncBoxBody, BodyExt, Full, StreamBody};
use hyper::body::Frame;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::client::legacy::Client;
use hyper_util::rt::{TokioExecutor, TokioIo};
use notify::{EventKind, RecursiveMode, Watcher};
use tokio::sync::broadcast;

use crate::diag::{self, Diagnostic};
use crate::{islands, js, npm, project, tailwind, Result};

/// `--json`: print NDJSON events instead of messages.
static JSON: AtomicBool = AtomicBool::new(false);

/// Prints `human` to stdout, or `event` as one JSON line under `--json`.
fn say(human: impl FnOnce() -> String, event: serde_json::Value) {
    if JSON.load(Ordering::Relaxed) {
        println!("{event}");
    } else {
        println!("{}", human());
    }
}

/// The dev-only live reload script (no other JavaScript is added to pages).
const RELOAD_SCRIPT: &str = r#"<script data-rusty-dev>(()=>{let id;const es=new EventSource("/_rusty/dev/events");es.onmessage=e=>{const d=e.data;if(d.startsWith("hello:")){if(id&&id!==d)location.reload();id=d}else if(d==="reload")location.reload();else if(d==="css")for(const l of document.querySelectorAll('link[rel="stylesheet"]')){const u=new URL(l.href);u.searchParams.set("t",Date.now());l.href=u.href}}})()</script>"#;

type Body = UnsyncBoxBody<Bytes, Infallible>;

#[derive(Default)]
struct Status {
    /// Compiler output of the last failed build.
    error: Option<String>,
    /// Port of the running app.
    app_port: Option<u16>,
    /// esbuild output of the last failed JS-only bundle (the app keeps running).
    js_error: Option<String>,
    /// `RUSTY_JS` of the running app: a JS change that alters it needs a rebuild.
    js_env: String,
}

struct Shared {
    status: Mutex<Status>,
    events: broadcast::Sender<String>,
    session: String,
}

/// What the last file change was, passed to the app as environment variables.
#[derive(Clone, Default)]
struct Change {
    description: String,
    file: String,
    rebuild_ms: u128,
}

pub fn run(port: u16, json: bool) -> Result {
    JSON.store(json, Ordering::Relaxed);
    let root = project::root()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(dev(root, port))
}

async fn dev(root: PathBuf, port: u16) -> Result {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| {
        format!("[RUSTY-E012] cannot listen on {addr}: {e}. Is another server running? Try `rusty dev --port {}`", port + 1)
    })?;

    // Tailwind: one build now, then watch mode.
    let mut _tailwind = None;
    match tailwind::build(&root, false).and_then(|_| tailwind::watch(&root)) {
        Ok(child) => _tailwind = child,
        Err(e) => {
            eprintln!("rusty: warning: {e}\nrusty: continuing without Tailwind CSS");
            if JSON.load(Ordering::Relaxed) {
                let d = [Diagnostic::from_message(&e)];
                println!(
                    "{}",
                    serde_json::json!({"event": "warning", "diagnostics": diag::to_json(&d)})
                );
            }
        }
    }

    let (events, _) = broadcast::channel(16);
    let shared = Arc::new(Shared {
        status: Mutex::new(Status::default()),
        events,
        session: format!("{}-{}", std::process::id(), now_ms()),
    });

    say(
        || format!("rusty dev: building {}", root.display()),
        serde_json::json!({"event": "building", "root": root}),
    );
    let mut app: Option<tokio::process::Child> = None;
    rebuild(&root, &shared, &mut app, Change::default()).await;

    // Serve the proxy.
    let server_shared = shared.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let shared = server_shared.clone();
            tokio::spawn(async move {
                let service = service_fn(move |req| {
                    let shared = shared.clone();
                    async move { Ok::<_, Infallible>(handle(req, shared).await) }
                });
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
        }
    });
    say(
        || {
            format!("rusty dev: ready on http://localhost:{port} (watching app/, src/, js/, public/, content/, migrations/ and CSS; Ctrl-C to stop)")
        },
        serde_json::json!({"event": "ready", "url": format!("http://localhost:{port}")}),
    );

    // Watch files.
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = notify::recommended_watcher(tx).map_err(|e| e.to_string())?;
    // content/ (the blog template's posts, compiled in) and migrations/ (applied when
    // the app starts) rebuild and restart the app like source files.
    for dir in [
        "app",
        "src",
        "public",
        "content",
        "migrations",
        ".rusty",
        js::SOURCE_DIR,
    ] {
        let path = root.join(dir);
        if path.exists() {
            let _ = watcher.watch(&path, RecursiveMode::Recursive);
        }
    }
    let _ = watcher.watch(&root.join("Cargo.toml"), RecursiveMode::NonRecursive);
    // The root itself: package.json, the lockfile, and js/ when it is created.
    let _ = watcher.watch(&root, RecursiveMode::NonRecursive);
    let (async_tx, mut async_rx) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for event in rx.into_iter().flatten() {
            if async_tx.send(event).is_err() {
                break;
            }
        }
    });

    let stop = stop_signal();
    tokio::pin!(stop);
    loop {
        let first = tokio::select! {
            _ = &mut stop => break,
            ev = async_rx.recv() => match ev { Some(ev) => ev, None => break },
        };
        // Debounce: gather everything that arrives in the next 150 ms.
        let mut batch = vec![first];
        let deadline = tokio::time::Instant::now() + Duration::from_millis(150);
        while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, async_rx.recv()).await {
            batch.push(ev);
        }
        match classify(&root, &batch) {
            Action::None => {}
            Action::Css => {
                if JSON.load(Ordering::Relaxed) {
                    println!("{}", serde_json::json!({"event": "css"}));
                }
                let _ = shared.events.send("css".into());
            }
            Action::Reload => {
                let _ = shared.events.send("reload".into());
            }
            Action::Js(change) => {
                let js_dir = root.join(js::SOURCE_DIR);
                if js_dir.is_dir() {
                    let _ = watcher.watch(&js_dir, RecursiveMode::Recursive);
                }
                say(
                    || format!("rusty dev: {}, bundling js/", change.description),
                    serde_json::json!({"event": "change", "change": change.description, "file": change.file}),
                );
                rebundle(&root, &shared, &mut app, change).await;
            }
            Action::Rebuild(change) => {
                say(
                    || format!("rusty dev: {}, rebuilding", change.description),
                    serde_json::json!({"event": "change", "change": change.description, "file": change.file}),
                );
                rebuild(&root, &shared, &mut app, change).await;
            }
        }
    }
    say(
        || "rusty dev: stopping".into(),
        serde_json::json!({"event": "stopping"}),
    );
    if let Some(mut child) = app {
        let _ = child.kill().await;
    }
    if let Some(mut child) = _tailwind {
        let _ = child.kill();
    }
    Ok(())
}

/// Ctrl-C, or SIGTERM on Unix (so `kill <pid>` also stops the app and Tailwind).
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

enum Action {
    None,
    Css,
    Reload,
    /// A change in `js/`, `package.json` or the lockfile: bundle again.
    Js(Change),
    Rebuild(Change),
}

/// `package.json` and the lockfiles: a change re-installs and re-bundles.
fn is_package_file(rel: &str) -> bool {
    rel == "package.json"
        || npm::Manager::ALL.iter().any(|m| m.lockfile() == rel)
        || rel == "bun.lockb"
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn classify(root: &Path, batch: &[notify::Event]) -> Action {
    let mut action = Action::None;
    let mut best: Option<(u8, String, &'static str)> = None;
    let mut js_change: Option<(String, &'static str)> = None;
    for ev in batch {
        let verb = match ev.kind {
            EventKind::Create(_) => "Added",
            EventKind::Remove(_) => "Removed",
            EventKind::Modify(notify::event::ModifyKind::Metadata(_)) => continue,
            EventKind::Modify(_) => "Edited",
            _ => continue,
        };
        for path in &ev.paths {
            let r = rel(root, path);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') || name.ends_with('~') || name.ends_with(".swp") {
                continue;
            }
            if r == tailwind::OUTPUT {
                if matches!(action, Action::None) {
                    action = Action::Css;
                }
                continue;
            }
            if r.starts_with(".rusty/") || r.starts_with("target/") {
                continue;
            }
            // CSS sources are Tailwind's job (it is watching); its output triggers `css`.
            if r.ends_with(".css") && r.starts_with("app/") {
                continue;
            }
            if r == js::SOURCE_DIR || r.starts_with("js/") || is_package_file(&r) {
                if js_change.is_none() || verb != "Edited" {
                    js_change = Some((r.clone(), verb));
                }
                continue;
            }
            let rebuild = r.ends_with(".rs")
                || r == "Cargo.toml"
                || ((r.starts_with("content/") || r.starts_with("migrations/")) && !path.is_dir())
                || (r.starts_with("public/") && verb != "Edited")
                || (r.starts_with("app/") && !path.is_dir());
            if rebuild {
                // Prefer an added page/route file over anything else for the description.
                let rank = match (verb, r.ends_with("page.rs") || r.ends_with("route.rs")) {
                    ("Added", true) => 3,
                    (_, true) => 2,
                    _ if r.ends_with(".rs") => 1,
                    _ => 0,
                };
                if best.as_ref().is_none_or(|(b, _, _)| rank > *b) {
                    best = Some((rank, r.clone(), verb));
                }
            } else if r.starts_with("public/") && matches!(action, Action::None) {
                action = Action::Reload;
            }
        }
    }
    match (best, js_change) {
        (Some((_, file, verb)), _) => Action::Rebuild(Change {
            description: format!("{verb} {file}"),
            file,
            rebuild_ms: 0,
        }),
        (None, Some((file, verb))) => Action::Js(Change {
            description: format!("{verb} {file}"),
            file,
            rebuild_ms: 0,
        }),
        (None, None) => action,
    }
}

fn free_port() -> Option<u16> {
    StdListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

async fn rebuild(
    root: &Path,
    shared: &Arc<Shared>,
    app: &mut Option<tokio::process::Child>,
    mut change: Change,
) {
    let started = Instant::now();
    let root_owned = root.to_path_buf();
    let bundled = tokio::task::spawn_blocking(move || js::build(&root_owned, false)).await;
    let js_env = match bundled {
        Ok(Ok(bundle)) => bundle.map(|b| b.env()).unwrap_or_default(),
        Ok(Err(failure)) => {
            eprintln!("{}", failure.text);
            fail(shared, failure.text, failure.diagnostics);
            return;
        }
        Err(e) => {
            fail_coded(shared, e.to_string());
            return;
        }
    };
    let root_owned = root.to_path_buf();
    let built = tokio::task::spawn_blocking(move || islands::build(&root_owned, false)).await;
    let islands_env = match built {
        Ok(Ok(Some(assets))) => assets.env(),
        Ok(Ok(None)) => String::new(),
        // Toolchain not ready: serve the islands as static HTML and say why.
        Ok(Err(islands::Error::Setup(msg))) => {
            eprintln!(
                "rusty dev: warning: {msg}\nrusty dev: islands render on the server but are not interactive"
            );
            String::new()
        }
        Ok(Err(islands::Error::Build(errors))) => {
            let text =
                format!("[RUSTY-E056] src/islands.rs did not build for the browser\n{errors}");
            let diagnostic = Diagnostic::from_message(&text);
            fail(shared, text, vec![diagnostic]);
            return;
        }
        Err(e) => {
            fail_coded(shared, e.to_string());
            return;
        }
    };
    let root_owned = root.to_path_buf();
    let js_env_build = js_env.clone();
    let output = tokio::task::spawn_blocking(move || {
        project::cargo_build(&root_owned, false, &islands_env, &js_env_build)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    change.rebuild_ms = started.elapsed().as_millis();

    let binary = match output {
        Ok(out) => match out.binary {
            Some(b) => b,
            None => {
                fail(shared, out.errors, out.diagnostics);
                return;
            }
        },
        Err(e) => {
            fail_coded(shared, e);
            return;
        }
    };

    if let Some(mut old) = app.take() {
        let _ = old.kill().await;
    }
    let Some(port) = free_port() else {
        fail_coded(shared, "[RUSTY-E013] no free local port for the app".into());
        return;
    };
    let mut cmd = tokio::process::Command::new(&binary);
    cmd.current_dir(root)
        .env("PORT", port.to_string())
        .env("HOST", "127.0.0.1")
        .env("RUSTY_ROOT", root)
        .env("RUSTY_DEV", "1")
        .env("RUSTY_SECRET", dev_secret())
        .env("RUSTY_DEV_CHANGE", &change.description)
        .env("RUSTY_DEV_FILE", &change.file)
        .env(
            "RUSTY_DEV_REBUILD_MS",
            if change.file.is_empty() {
                String::new()
            } else {
                change.rebuild_ms.to_string()
            },
        )
        .kill_on_drop(true);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            fail_coded(
                shared,
                format!("[RUSTY-E025] cannot run {}: {e}", binary.display()),
            );
            return;
        }
    };

    // Ready when the port accepts connections.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        if let Ok(Some(status)) = child.try_wait() {
            fail_coded(
                shared,
                format!("[RUSTY-E026] the app exited during startup ({status}); see the terminal"),
            );
            return;
        }
        if Instant::now() > deadline {
            fail_coded(
                shared,
                "[RUSTY-E027] the app did not start listening within 30 s".into(),
            );
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    {
        let mut status = shared.status.lock().unwrap();
        status.error = None;
        status.js_error = None;
        status.js_env = js_env;
        status.app_port = Some(port);
    }
    *app = Some(child);
    let ms = started.elapsed().as_millis();
    say(
        || {
            if change.description.is_empty() {
                format!("rusty dev: built in {ms} ms")
            } else {
                format!("rusty dev: {} → reloaded in {ms} ms", change.description)
            }
        },
        serde_json::json!({"event": "build", "ok": true, "ms": ms, "change": change.description, "file": change.file}),
    );
    let _ = shared.events.send("reload".into());
}

/// A change in `js/` or the npm packages: bundles again and reloads the page. The app keeps
/// running unless the set of entries changed (their names are compiled into the route table)
/// or the last build failed; then it is a full rebuild.
async fn rebundle(
    root: &Path,
    shared: &Arc<Shared>,
    app: &mut Option<tokio::process::Child>,
    change: Change,
) {
    let started = Instant::now();
    let root_owned = root.to_path_buf();
    let bundled = tokio::task::spawn_blocking(move || js::build(&root_owned, false)).await;
    let bundle = match bundled {
        Ok(Ok(bundle)) => bundle,
        Ok(Err(failure)) => {
            eprintln!("{}", failure.text);
            eprintln!("rusty dev: js/ did not bundle; the browser shows the error until it does");
            if JSON.load(Ordering::Relaxed) {
                println!(
                    "{}",
                    serde_json::json!({"event": "build", "ok": false, "diagnostics": diag::to_json(&failure.diagnostics)})
                );
            }
            shared.status.lock().unwrap().js_error = Some(failure.text);
            let _ = shared.events.send("reload".into());
            return;
        }
        Err(e) => {
            fail_coded(shared, e.to_string());
            return;
        }
    };
    let env = bundle.map(|b| b.env()).unwrap_or_default();
    let needs_rebuild = {
        let mut status = shared.status.lock().unwrap();
        status.js_error = None;
        status.error.is_some() || status.app_port.is_none() || status.js_env != env
    };
    if needs_rebuild {
        rebuild(root, shared, app, change).await;
        return;
    }
    let ms = started.elapsed().as_millis();
    say(
        || format!("rusty dev: {} → bundled in {ms} ms", change.description),
        serde_json::json!({"event": "build", "ok": true, "ms": ms, "change": change.description, "file": change.file}),
    );
    let _ = shared.events.send("reload".into());
}

/// A failure described by one coded CLI message.
fn fail_coded(shared: &Arc<Shared>, message: String) {
    let d = Diagnostic::from_message(&message);
    // Compiler errors are printed as cargo reports them; these come from the CLI itself.
    eprintln!("rusty dev: {}", d.human());
    fail(shared, d.human(), vec![d]);
}

fn fail(shared: &Arc<Shared>, errors: String, diagnostics: Vec<Diagnostic>) {
    eprintln!("rusty dev: build failed; the browser shows the error until the next good build");
    if JSON.load(Ordering::Relaxed) {
        println!(
            "{}",
            serde_json::json!({"event": "build", "ok": false, "diagnostics": diag::to_json(&diagnostics)})
        );
    }
    shared.status.lock().unwrap().error = Some(errors);
    let _ = shared.events.send("reload".into());
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn full(body: impl Into<Bytes>) -> Body {
    Full::new(body.into()).boxed_unsync()
}

async fn handle(
    req: hyper::Request<hyper::body::Incoming>,
    shared: Arc<Shared>,
) -> hyper::Response<Body> {
    if req.uri().path() == "/_rusty/dev/events" {
        return events(&shared);
    }
    let (error, port) = {
        let s = shared.status.lock().unwrap();
        (s.error.clone().or_else(|| s.js_error.clone()), s.app_port)
    };
    if let Some(errors) = error {
        return html(500, &overlay("Build failed", &errors));
    }
    let Some(port) = port else {
        return html(
            503,
            &overlay(
                "Starting",
                "The app has not started yet. This page reloads when it is ready.",
            ),
        );
    };
    proxy(req, port, &shared).await
}

fn events(shared: &Arc<Shared>) -> hyper::Response<Body> {
    let rx = shared.events.subscribe();
    let hello = format!("retry: 300\ndata: hello:{}\n\n", shared.session);
    let stream = futures_util::stream::unfold((Some(hello), rx), |(first, mut rx)| async move {
        if let Some(h) = first {
            return Some((Ok::<_, Infallible>(Frame::data(Bytes::from(h))), (None, rx)));
        }
        loop {
            match rx.recv().await {
                Ok(msg) => {
                    return Some((
                        Ok(Frame::data(Bytes::from(format!("data: {msg}\n\n")))),
                        (None, rx),
                    ));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    hyper::Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(BodyExt::boxed_unsync(StreamBody::new(stream)))
        .expect("valid response")
}

async fn proxy(
    req: hyper::Request<hyper::body::Incoming>,
    port: u16,
    shared: &Arc<Shared>,
) -> hyper::Response<Body> {
    let (parts, body) = req.into_parts();
    let body = match body.collect().await {
        Ok(b) => b.to_bytes(),
        Err(e) => return html(400, &overlay("Bad request", &e.to_string())),
    };
    let client: Client<_, Full<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
    let path = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "/".into());

    // Retry briefly: the app may be restarting.
    let mut port = port;
    let mut last_err = String::new();
    for _ in 0..100 {
        let mut builder = hyper::Request::builder()
            .method(parts.method.clone())
            .uri(format!("http://127.0.0.1:{port}{path}"));
        for (k, v) in parts.headers.iter() {
            builder = builder.header(k, v);
        }
        let Ok(out) = builder.body(Full::new(body.clone())) else {
            break;
        };
        match client.request(out).await {
            Ok(resp) => return inject(resp).await,
            Err(e) => {
                last_err = e.to_string();
                tokio::time::sleep(Duration::from_millis(100)).await;
                let s = shared.status.lock().unwrap();
                if let Some(err) = &s.error {
                    return html(500, &overlay("Build failed", err));
                }
                port = s.app_port.unwrap_or(port);
            }
        }
    }
    html(502, &overlay("The app is not responding", &last_err))
}

async fn inject(resp: hyper::Response<hyper::body::Incoming>) -> hyper::Response<Body> {
    let (mut parts, body) = resp.into_parts();
    let is_html = parts
        .headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if is_html {
        parts.headers.remove("content-length");
    }
    // Forward chunk by chunk (streamed pages stay streamed). In HTML, the reload
    // script goes before the first `</body>`, or at the end if none was seen.
    struct Pass {
        body: hyper::body::Incoming,
        inject: bool,
        done: bool,
    }
    let state = Pass {
        body,
        inject: is_html,
        done: false,
    };
    let stream = futures_util::stream::unfold(state, |mut st| async move {
        if st.done {
            return None;
        }
        loop {
            match st.body.frame().await {
                Some(Ok(frame)) => {
                    let Ok(data) = frame.into_data() else {
                        continue; // trailers
                    };
                    let mut data = data.to_vec();
                    if st.inject {
                        if let Some(i) = find(&data, b"</body>") {
                            data.splice(i..i, RELOAD_SCRIPT.bytes());
                            st.inject = false;
                        }
                    }
                    return Some((Ok::<_, Infallible>(Frame::data(Bytes::from(data))), st));
                }
                // The app closed the stream (or failed mid-way): finish the body.
                Some(Err(_)) | None => {
                    st.done = true;
                    if st.inject {
                        st.inject = false;
                        return Some((
                            Ok(Frame::data(Bytes::from_static(RELOAD_SCRIPT.as_bytes()))),
                            st,
                        ));
                    }
                    return None;
                }
            }
        }
    });
    hyper::Response::from_parts(parts, BodyExt::boxed_unsync(StreamBody::new(stream)))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

fn html(status: u16, body: &str) -> hyper::Response<Body> {
    hyper::Response::builder()
        .status(status)
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "no-store")
        .body(full(body.to_string()))
        .expect("valid response")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn overlay(title: &str, detail: &str) -> String {
    format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{title} · rusty dev</title>
<style>body{{margin:0;background:#0b0b0b;color:#e8e6e1;font:14px/1.6 ui-monospace,SFMono-Regular,Menlo,monospace}}main{{max-width:72rem;margin:0 auto;padding:3rem 2rem}}h1{{font:600 1.5rem system-ui,sans-serif;color:#E8553A;margin:0 0 .25rem}}p{{color:#8a8780;margin:0 0 1.5rem}}pre{{background:#141413;border:1px solid #2a2927;border-left:3px solid #E8553A;padding:1.25rem;overflow:auto;white-space:pre-wrap}}</style></head>
<body><main data-rusty-overlay><h1>{title}</h1><p>rusty dev · fix the file and save; this page reloads by itself.</p><pre>{}</pre></main>{RELOAD_SCRIPT}</body></html>"#,
        escape(detail)
    )
}

/// `RUSTY_SECRET` for the app under `rusty dev`: the one in the environment, else a
/// random one kept for this `rusty dev` run, so sessions survive rebuilds.
pub(crate) fn dev_secret() -> String {
    static SECRET: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SECRET
        .get_or_init(|| match std::env::var("RUSTY_SECRET") {
            Ok(s) if !s.trim().is_empty() => s,
            _ => {
                eprintln!(
                    "rusty: RUSTY_SECRET is not set; signed cookies and sessions use a random secret until `rusty dev` exits"
                );
                random_secret()
            }
        })
        .clone()
}

/// 48 random bytes, base64: a secret for `RUSTY_SECRET`.
pub(crate) fn random_secret() -> String {
    use base64::Engine as _;
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).expect("rusty: the system random number generator failed");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, DataChange, ModifyKind};

    fn ev(kind: EventKind, path: &str) -> notify::Event {
        notify::Event::new(kind).add_path(PathBuf::from("/p").join(path))
    }

    #[test]
    fn classifies_changes() {
        let root = Path::new("/p");
        let added = [
            ev(EventKind::Create(CreateKind::Folder), "app/blog/[slug]"),
            ev(
                EventKind::Create(CreateKind::File),
                "app/blog/[slug]/page.rs",
            ),
            ev(
                EventKind::Modify(ModifyKind::Data(DataChange::Any)),
                "app/blog/[slug]/page.rs",
            ),
        ];
        match classify(root, &added) {
            Action::Rebuild(c) => assert_eq!(c.description, "Added app/blog/[slug]/page.rs"),
            _ => panic!("expected a rebuild"),
        }
        let css = [ev(
            EventKind::Modify(ModifyKind::Data(DataChange::Any)),
            ".rusty/globals.css",
        )];
        assert!(matches!(classify(root, &css), Action::Css));
        let public = [ev(
            EventKind::Modify(ModifyKind::Data(DataChange::Any)),
            "public/logo.svg",
        )];
        assert!(matches!(classify(root, &public), Action::Reload));
        let source_css = [ev(
            EventKind::Modify(ModifyKind::Data(DataChange::Any)),
            "app/globals.css",
        )];
        assert!(matches!(classify(root, &source_css), Action::None));
    }

    #[test]
    fn overlay_escapes_compiler_output() {
        let page = overlay("Build failed", "expected `</p>`, found <span>");
        assert!(page.contains("expected `&lt;/p&gt;`, found &lt;span&gt;"));
        assert!(page.contains("data-rusty-dev"));
    }
}
