//! Static export of the site for hosts that serve files only (Fredrin hosting's static
//! pipeline on Cloudflare Workers): renders every page in-process through the same
//! `rusty_site::app()` and writes plain files. Run it through `scripts/export-site.sh`,
//! which builds the CSS first.
//!
//! ```text
//! cargo run -p rusty-site --example export -- [OUT_DIR] [HOST]
//! ```
//!
//! `OUT_DIR` defaults to `dist` (relative to the current directory, which must be `site/`),
//! `HOST` to the hosted address; it makes canonical and Open Graph URLs absolute.
//!
//! `/` becomes `index.html`, `/docs/routing` becomes `docs/routing.html` (Workers static
//! assets serve it at `/docs/routing`), the 404 page becomes `404.html`. `public/`,
//! `.rusty/globals.css` (as `_rusty/globals.css`) and `AGENTS.md` are copied as they are, and
//! the client navigation runtime is written to `_rusty/nav.js` (static hosting ignores its `?v=`).

use rusty::{Request, Response};
use rusty_site::content::DOCS;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

const DEFAULT_HOST: &str = "rust-next.staging.fredrin.dev";

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "dist".into()));
    let host = args.next().unwrap_or_else(|| DEFAULT_HOST.into());
    if let Err(e) = export(&out, &host) {
        eprintln!("export failed: {e}");
        std::process::exit(1);
    }
}

fn export(out: &Path, host: &str) -> Result<(), String> {
    let css = Path::new(".rusty/globals.css");
    if !css.is_file() {
        return Err(format!(
            "{} is missing: build the CSS first (scripts/export-site.sh does)",
            css.display()
        ));
    }
    if out.exists() {
        std::fs::remove_dir_all(out).map_err(|e| format!("clear {}: {e}", out.display()))?;
    }

    let app = rusty_site::app();
    let mut paths: Vec<String> = vec![
        "/".into(),
        "/docs".into(),
        "/templates".into(),
        "/changelog".into(),
        "/llms.txt".into(),
    ];
    paths.extend(DOCS.iter().map(|d| format!("/docs/{}", d.slug)));

    for path in &paths {
        let res = render(&app, path, host);
        if res.status_code() != 200 {
            return Err(format!("GET {path} answered {}", res.status_code()));
        }
        write(&out.join(file_for(path)), res.body_bytes())?;
    }

    let res = render(&app, "/__rusty_export_not_found", host);
    if res.status_code() != 404 {
        return Err(format!("the 404 page answered {}", res.status_code()));
    }
    write(&out.join("404.html"), res.body_bytes())?;

    copy_dir(Path::new("public"), out)?;
    write(&out.join("_rusty/globals.css"), &read(css)?)?;
    write(&out.join("AGENTS.md"), &read(Path::new("AGENTS.md"))?)?;
    let nav = render(&app, rusty::NAV_SCRIPT_PATH, host);
    if nav.status_code() != 200 {
        return Err(format!(
            "{} answered {}",
            rusty::NAV_SCRIPT_PATH,
            nav.status_code()
        ));
    }
    write(&out.join("_rusty/nav.js"), nav.body_bytes())?;

    println!("exported {} pages to {}", paths.len() + 1, out.display());
    Ok(())
}

fn render(app: &rusty::App, path: &str, host: &str) -> Response {
    block_on(app.handle(Request::get(path).with_header("host", host)))
}

/// The file a URL path is written to.
fn file_for(path: &str) -> String {
    match path.trim_start_matches('/') {
        "" => "index.html".into(),
        p if p.contains('.') => p.into(),
        p => format!("{p}.html"),
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(from).map_err(|e| format!("read {}: {e}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            write(&dst, &read(&src)?)?;
        }
    }
    Ok(())
}

/// Runs a future to completion on this thread. The site's pages do no I/O, so this
/// needs no runtime.
fn block_on<F: Future>(fut: F) -> F::Output {
    struct Thread(std::thread::Thread);
    impl Wake for Thread {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Thread(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut fut = pin!(fut);
    loop {
        if let Poll::Ready(v) = fut.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}
