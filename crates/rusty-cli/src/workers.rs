//! `rusty build --target workers` and `rusty preview --target workers`.
//!
//! The Worker is the app's library (`src/lib.rs`) compiled to wasm32 by
//! `worker-build` (workers-rs). `rusty` emits everything wrangler needs:
//!
//! ```text
//! .rusty/workers/build/index.js       the Worker module (+ index_bg.wasm)
//! .rusty/preview/{build,assets}/      the same two from `rusty preview`: dev profile, no wasm-opt
//! .rusty/workers/assets/              public/**, _rusty/globals.css, _rusty/islands/*, _rusty/js/**, AGENTS.md
//! deploy/                             the committed deploy bundle: worker/ + assets/ + rusty-bundle.json
//! dist/                               what wrangler serves: a copy of deploy/ (`npm run build` makes the same)
//! wrangler.jsonc                      written once if missing, then yours to edit
//! ```
//!
//! Fredrin hosting builds with JavaScript only (no cargo, no wasm32 target), so the Rust
//! build happens ahead of time: `deploy/` is committed, and the template's `npm run build`
//! (`scripts/hosting-build.mjs`, plain Node) checks it against the sources
//! ([`source_hash`], the same algorithm in JS) and copies it to `dist/`.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{islands, js, project, tailwind, Result};

/// The `worker-build` release this CLI is tested with (matches `worker = 0.9`).
pub const WORKER_BUILD_VERSION: &str = "0.9.0";
/// The wrangler release `rusty preview` runs through `npx` when none is installed.
pub const WRANGLER_VERSION: &str = "4.176.0";
/// The `compatibility_date` written into a new `wrangler.jsonc`.
pub const COMPATIBILITY_DATE: &str = "2026-12-01";

/// Output directory, relative to the project root.
pub const OUT_DIR: &str = ".rusty/workers";
/// The Worker module wrangler runs.
pub const MAIN: &str = ".rusty/workers/build/index.js";
/// The static assets directory.
pub const ASSETS: &str = ".rusty/workers/assets";
/// The committed deploy bundle, relative to the project root.
pub const BUNDLE: &str = "deploy";
/// The bundle's manifest, inside [`BUNDLE`].
pub const BUNDLE_MANIFEST: &str = "rusty-bundle.json";
/// What wrangler serves: the bundle copied by `npm run build` (or by `rusty build --target workers`).
pub const DIST: &str = "dist";
/// The Worker module in [`DIST`], as `wrangler.jsonc` names it.
pub const DIST_MAIN: &str = "dist/worker/index.js";
/// The static assets in [`DIST`], as `wrangler.jsonc` names them.
pub const DIST_ASSETS: &str = "dist/assets";
/// The bundle format `scripts/hosting-build.mjs` understands.
const BUNDLE_FORMAT: u32 = 1;
/// What [`source_hash`] reads: these files and every file under these directories.
const SOURCE_FILES: &[&str] = &["Cargo.toml", "Cargo.lock", "build.rs", "rusty.toml"];
const SOURCE_DIRS: &[&str] = &["app", "src", "public", "js", "messages", "content"];

/// Set by `rusty preview` for the `wrangler dev` it starts. Together with the
/// one-shot [`PREBUILT_MARKER`], it lets wrangler's first `build.command` run
/// (`rusty build --target workers`) reuse the build `preview` just made; the
/// rebuilds wrangler runs on file changes build for real.
const PREBUILT_ENV: &str = "RUSTY_WORKERS_PREBUILT";
/// Written by `rusty preview` after building, removed by the first build it skips.
const PREBUILT_MARKER: &str = ".rusty/workers/prebuilt";

/// Where a preview build goes, relative to the project root: `build/` and `assets/`.
pub const PREVIEW_DIR: &str = ".rusty/preview";

/// Builds the Worker. Returns the project root.
pub fn build() -> Result<PathBuf> {
    build_in(&project::root()?)
}

/// Builds the Worker for `rusty preview` in [`PREVIEW_DIR`]: the dev profile, so it shares
/// what `rusty dev` compiled, and no wasm-opt. Never touches `deploy/` or `dist/`, which
/// only hold optimized builds.
pub fn build_preview(root: &Path) -> Result {
    crate::release::check(root)?;
    let _lock = lock(root);
    compile(root, false)?;
    println!("rusty: built {PREVIEW_DIR}/ for local preview (not optimized; `rusty build --target workers` makes the one to deploy)");
    Ok(())
}

/// [`build`] for the project in `root`.
pub fn build_in(root: &Path) -> Result<PathBuf> {
    let root = root.to_path_buf();
    crate::release::check(&root)?;
    // `rusty dev`, the pre-commit hook and a person may all refresh deploy/: one at a time.
    let _lock = lock(&root);
    let marker = root.join(PREBUILT_MARKER);
    if std::env::var(PREBUILT_ENV).is_ok_and(|v| v == "1")
        && std::fs::remove_file(&marker).is_ok()
        && root.join(MAIN).is_file()
    {
        println!("rusty: Worker already built by `rusty preview`");
        return Ok(root);
    }
    let (id, source) = compile(&root, true)?;
    let wasm = root.join(OUT_DIR).join("build/index_bg.wasm");
    let size = std::fs::metadata(&wasm).map(|m| m.len()).unwrap_or(0);
    println!(
        "rusty: built {MAIN} ({} KiB of wasm) and {ASSETS}/",
        size / 1024
    );
    let files = write_bundle(&root, &id, &source)?;
    println!("rusty: wrote {BUNDLE}/ ({files} files; commit it: Fredrin hosting deploys it with `npm run build`, no Rust)");
    if source_hash(&root) != source {
        eprintln!("rusty: warning: [RUSTY-E108] a source file changed while the Worker was compiling, so {BUNDLE}/ is already out of date: run the build again");
    }
    crate::hosting::check_size(&root)?;
    if sync_dist(&root)? {
        println!("rusty: copied {BUNDLE}/ to {DIST}/ (what wrangler.jsonc serves)");
    } else {
        println!("rusty: left {DIST}/ alone: it holds other files (a `rusty build --static` export?); `npm run build` copies {BUNDLE}/ there");
    }

    let config = root.join("wrangler.jsonc");
    if has_config(&root) {
        println!("rusty: using your wrangler config (rusty never overwrites it)");
        if let Some(hint) = config_hint(&root) {
            println!("{hint}");
        }
    } else {
        let name = worker_name(&root);
        std::fs::write(&config, wrangler_config(&name))
            .map_err(|e| format!("write {}: {e}", config.display()))?;
        println!("rusty: wrote wrangler.jsonc (Worker `{name}`, D1 bound as DB, R2 as FILES)");
    }
    println!("rusty: run it locally with `rusty preview --target workers`");
    Ok(root)
}

/// The steps of every Worker build: CSS, JS bundles, islands, the wasm and the static assets,
/// in [`OUT_DIR`] (`release`) or [`PREVIEW_DIR`]. Returns the build id and the source hash.
fn compile(root: &Path, release: bool) -> Result<(String, String)> {
    if !root.join("src/lib.rs").is_file() {
        return Err(
            "[RUSTY-E080] a Workers build needs the app in a library: move `mod ...;` and `rusty::routes!();` from src/main.rs into src/lib.rs, make src/main.rs `fn main() { rusty::run(<crate_name>::app()); }`, and add `[lib] crate-type = [\"cdylib\", \"rlib\"]` to Cargo.toml (see AGENTS.md, \"Cloudflare Workers\")"
                .into(),
        );
    }

    let program = ensure_toolchain(root)?;
    tailwind::build(root, true)?;
    println!("rusty: built {} (minified)", tailwind::OUTPUT);

    // JS bundles (release): their hashed names reach the route table through `RUSTY_JS`,
    // and the files ship as static assets under `_rusty/js/`.
    let js_env = match js::build(root, true) {
        Ok(Some(bundle)) => {
            println!(
                "rusty: bundled js/ → {}/ ({} KiB of entries)",
                js::ASSETS_DIR,
                bundle.bytes / 1024
            );
            bundle.env()
        }
        Ok(None) => String::new(),
        Err(failure) => return Err(failure.text),
    };

    // Islands: the browser WASM is built first; its hashed names reach the Worker's
    // route table through `RUSTY_ISLANDS`, and the files ship as static assets.
    let islands_env = match islands::build(root, release) {
        Ok(Some(assets)) => {
            println!(
                "rusty: built islands → {}/{} ({} KiB of wasm)",
                islands::ASSETS_DIR,
                assets.wasm,
                assets.wasm_bytes / 1024
            );
            assets.env()
        }
        Ok(None) => String::new(),
        Err(islands::Error::Setup(msg)) => return Err(msg),
        Err(islands::Error::Build(msg)) => {
            return Err(format!(
                "[RUSTY-E056] src/islands.rs did not build for the browser\n{msg}"
            ))
        }
    };
    // Cargo.lock as this build leaves it (a new app has none, a new dependency is not in it
    // yet), so the build id and the source hash below see the files the Worker is built from.
    sync_cargo_lock(root);
    let id = build_id(root);
    // Taken before compiling: when a file changes meanwhile, the bundle must read as stale.
    let source = source_hash(root);
    worker_build(root, &program, &islands_env, &js_env, &id, release)?;
    copy_assets(root, release)?;
    Ok((id, source))
}

/// Held while a bundle is built: an exclusive SQLite transaction on `.rusty/bundle.lock`,
/// which every platform releases when the process ends. `None` when it cannot be taken
/// (the build goes on: the lock only orders builds).
fn lock(root: &Path) -> Option<rusqlite::Connection> {
    std::fs::create_dir_all(root.join(".rusty")).ok()?;
    let db = rusqlite::Connection::open(root.join(".rusty/bundle.lock")).ok()?;
    if db.execute_batch("BEGIN EXCLUSIVE").is_ok() {
        return Some(db);
    }
    eprintln!("rusty: waiting for another build of {BUNDLE}/ to finish");
    db.busy_timeout(std::time::Duration::from_secs(900)).ok()?;
    db.execute_batch("BEGIN EXCLUSIVE").ok()?;
    Some(db)
}

/// Whether the project has a wrangler config.
fn has_config(root: &Path) -> bool {
    ["wrangler.jsonc", "wrangler.json", "wrangler.toml"]
        .iter()
        .any(|name| root.join(name).exists())
}

/// Lets cargo write what is missing from Cargo.lock (never upgrading what is there).
fn sync_cargo_lock(root: &Path) {
    let _ = project::cargo_command()
        .args(["metadata", "--format-version", "1"])
        .current_dir(root)
        .stdout(std::process::Stdio::null())
        .status();
}

/// Whether the wasm32 standard library is installed for the project's toolchain.
fn has_wasm_target(root: &Path) -> bool {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    Command::new(rustc)
        .current_dir(root)
        .args(["--print", "target-libdir", "--target", islands::TARGET])
        .output()
        .is_ok_and(|out| {
            out.status.success()
                && std::fs::read_dir(String::from_utf8_lossy(&out.stdout).trim())
                    .is_ok_and(|mut dir| dir.next().is_some())
        })
}

/// Where [`ensure_toolchain`] installs the pinned worker-build.
fn cached_worker_build() -> Option<PathBuf> {
    let dir = tailwind::cache_dir().ok()?;
    Some(dir.join(format!("worker-build-{WORKER_BUILD_VERSION}")))
}

/// The worker-build to run, if there is one: `RUSTY_WORKER_BUILD`, PATH, then the cache.
fn find_worker_build() -> Option<String> {
    if let Ok(program) = std::env::var("RUSTY_WORKER_BUILD") {
        return Some(program);
    }
    let cached = || {
        let name = format!("worker-build{}", std::env::consts::EXE_SUFFIX);
        Some(cached_worker_build()?.join("bin").join(name)).filter(|p| p.is_file())
    };
    on_path("worker-build")
        .or_else(cached)
        .map(|p| p.to_string_lossy().into_owned())
}

/// Whether a Worker can be built without installing anything (what `rusty dev` requires
/// before it refreshes `deploy/` on its own).
pub fn toolchain_ready(root: &Path) -> bool {
    has_wasm_target(root) && find_worker_build().is_some()
}

/// Installs what a Worker build needs and is missing: the wasm32 target (rustup) and the
/// pinned worker-build (into the per-user cache). Returns the worker-build to run.
fn ensure_toolchain(root: &Path) -> Result<String> {
    if !has_wasm_target(root) {
        eprintln!("rusty: installing the {} target", islands::TARGET);
        let _ = Command::new("rustup")
            .args(["target", "add", islands::TARGET])
            .current_dir(root)
            .stdout(std::process::Stdio::null())
            .status();
        if !has_wasm_target(root) {
            return Err(format!(
                "[RUSTY-E081] the {0} target is not installed: run `rustup target add {0}`",
                islands::TARGET
            ));
        }
    }
    if let Some(program) = find_worker_build() {
        return Ok(program);
    }
    let install = format!("cargo install worker-build --version {WORKER_BUILD_VERSION} --locked");
    if let Some(dir) = cached_worker_build() {
        eprintln!("rusty: installing worker-build {WORKER_BUILD_VERSION} (once per machine, a few minutes)");
        let _ = project::cargo_command()
            .args(["install", "worker-build", "--version"])
            .args([WORKER_BUILD_VERSION, "--locked", "--quiet", "--root"])
            .arg(&dir)
            // Not the project's target directory or toolchain settings.
            .current_dir(std::env::temp_dir())
            .env_remove("CARGO_TARGET_DIR")
            .stdout(std::process::Stdio::null())
            .status();
    }
    find_worker_build().ok_or_else(|| {
        format!("[RUSTY-E081] worker-build could not be installed (errors above): run `{install}`, or set RUSTY_WORKER_BUILD")
    })
}

/// What `deploy/` holds, compared with the sources (the check `npm run build` makes).
#[derive(Debug, PartialEq, Eq)]
pub enum BundleState {
    Missing(String),
    Stale,
    Fresh,
}

pub fn bundle_state(root: &Path) -> BundleState {
    let bundle = root.join(BUNDLE);
    let Some(manifest) = std::fs::read_to_string(bundle.join(BUNDLE_MANIFEST))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return BundleState::Missing(format!("{BUNDLE}/{BUNDLE_MANIFEST} is missing"));
    };
    let files = manifest["files"].as_array().cloned().unwrap_or_default();
    if let Some(gone) = files
        .iter()
        .filter_map(|f| f.as_str())
        .find(|f| !bundle.join(f).is_file())
    {
        return BundleState::Missing(format!("{BUNDLE}/{gone} is missing"));
    }
    let npm_ok = match manifest["npm"].as_str() {
        Some(npm) => npm == npm_hash(root),
        None => true,
    };
    if npm_ok && manifest["source"].as_str() == Some(source_hash(root).as_str()) {
        BundleState::Fresh
    } else {
        BundleState::Stale
    }
}

/// Rebuilds a committed `deploy/` that no longer matches the sources, in a process of its own
/// with its output on stderr. `Ok(false)`: nothing to do (no bundle, or an up-to-date one).
pub fn refresh(root: &Path) -> Result<bool> {
    if !root.join(BUNDLE).join(BUNDLE_MANIFEST).is_file()
        || bundle_state(root) == BundleState::Fresh
    {
        return Ok(false);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let status = Command::new(exe)
        .args(["build", "--target", "workers"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(std::io::stderr())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(true)
    } else {
        Err(format!(
            "[RUSTY-E108] {BUNDLE}/ is out of date and could not be rebuilt (errors above)"
        ))
    }
}

/// The output directory of a `release` or preview build.
fn out_dir(release: bool) -> &'static str {
    if release {
        OUT_DIR
    } else {
        PREVIEW_DIR
    }
}

fn worker_build(
    root: &Path,
    program: &str,
    islands: &str,
    js: &str,
    build_id: &str,
    release: bool,
) -> Result {
    let out = format!("{}/build", out_dir(release));
    let (profile, args): (_, &[&str]) = if release {
        ("release", &["--release"])
    } else {
        ("dev", &["--dev", "--no-opt"])
    };
    println!("rusty: compiling to wasm32 with {program} ({profile})");
    // The images in public/ and their resized copies (served as static assets).
    let images = crate::project::prepare_images(root, true);
    let status = Command::new(program)
        .args(args)
        .args(["--out-dir", &out])
        .env(crate::release::VERSION_ENV, crate::release::VERSION)
        .env("RUSTY_IMAGES", images)
        .env("RUSTY_INPUTS", rusty_build::optional_inputs(root))
        // Namespaces the page cache (Cache API keys): a new build never serves pages
        // stored by an old one. Stable while the sources are unchanged.
        .env("RUSTY_BUILD_ID", build_id)
        .current_dir(root)
        .env("RUSTY_ISLANDS", islands)
        .env("RUSTY_JS", js)
        .status()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!(
                    "[RUSTY-E081] `{program}` not found. Install it with `cargo install worker-build --version {WORKER_BUILD_VERSION} --locked` and the target with `rustup target add wasm32-unknown-unknown` (or set RUSTY_WORKER_BUILD)"
                )
            } else {
                format!("[RUSTY-E081] cannot run `{program}`: {e}")
            }
        })?;
    if !status.success() {
        return Err(format!(
            "[RUSTY-E082] worker-build failed ({status}); errors above. A missing target needs `rustup target add wasm32-unknown-unknown`; crates that only build natively (tokio, rusqlite) must stay out of the wasm32 build"
        ));
    }
    Ok(())
}

/// Copies `public/**`, the compiled CSS, the island assets, the JS bundles and `AGENTS.md` into the assets directory,
/// at the same URLs the native server serves them from.
fn copy_assets(root: &Path, release: bool) -> Result {
    let assets = root.join(out_dir(release)).join("assets");
    if assets.exists() {
        std::fs::remove_dir_all(&assets).map_err(|e| format!("clear {}: {e}", assets.display()))?;
    }
    std::fs::create_dir_all(&assets).map_err(|e| format!("create {}: {e}", assets.display()))?;
    let public = root.join("public");
    if public.is_dir() {
        copy_dir(&public, &assets)?;
    }
    let css = root.join(tailwind::OUTPUT);
    if css.is_file() {
        let dest = assets.join("_rusty");
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        std::fs::copy(&css, dest.join("globals.css")).map_err(|e| e.to_string())?;
    }
    // The two hashed files of the islands build just made (not the manifests, nor the
    // dev build's files), at the URLs the native server serves them from.
    let islands_dir = root.join(islands::ASSETS_DIR);
    let manifest = std::fs::read_to_string(islands_dir.join("manifest.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    if let (Some(manifest), Some(_)) = (manifest, islands::source(root)) {
        let dest = assets.join("_rusty").join("islands");
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        for key in ["js", "wasm"] {
            if let Some(name) = manifest[key].as_str() {
                std::fs::copy(islands_dir.join(name), dest.join(name))
                    .map_err(|e| format!("copy {name}: {e}"))?;
            }
        }
    }
    // The resized copies of the images in public/ (see `rusty::image`).
    let copies = crate::images::variant_files(root);
    if !copies.is_empty() {
        let dest = assets.join("_rusty").join("images");
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        for (name, from) in copies {
            std::fs::copy(&from, dest.join(&name)).map_err(|e| format!("copy {name}: {e}"))?;
        }
    }
    // The files of the release JS bundle just made (entries, chunks, CSS, assets).
    if root.join(js::SOURCE_DIR).is_dir() {
        let from = root.join(js::ASSETS_DIR);
        let dest = assets.join("_rusty").join("js");
        for file in js::manifest_files(root) {
            let target = dest.join(&file);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::copy(from.join(&file), &target)
                .map_err(|e| format!("copy {}/{file}: {e}", js::ASSETS_DIR))?;
        }
    }
    let agents = root.join("AGENTS.md");
    if agents.is_file() {
        std::fs::copy(&agents, assets.join("AGENTS.md")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Writes [`BUNDLE`]: the Worker files worker-build made (`worker/`), the static assets
/// (`assets/`) and `rusty-bundle.json` (format, CLI version, [`source_hash`], [`npm_hash`], the [`build_id`] compiled in,
/// every file). No absolute paths, and the same sources give the same bundle. Returns the
/// number of files.
fn write_bundle(root: &Path, build_id: &str, source: &str) -> Result<usize> {
    let bundle = root.join(BUNDLE);
    // First: an interrupted copy must not leave a manifest describing other files.
    let _ = std::fs::remove_file(bundle.join(BUNDLE_MANIFEST));
    for sub in ["worker", "assets"] {
        let dir = bundle.join(sub);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("clear {}: {e}", dir.display()))?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    // Not worker-build's `.gitignore` (`*`: git would leave the Worker out of the commit)
    // nor its `package.json`: only the module, the wasm and their imports.
    let mut worker = Vec::new();
    walk_files(&root.join(OUT_DIR).join("build"), &mut worker);
    for from in worker {
        let rel = rel_path(&root.join(OUT_DIR).join("build"), &from);
        if rel == "package.json" || rel.split('/').any(|part| part.starts_with('.')) {
            continue;
        }
        let dest = bundle.join("worker").join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&from, &dest).map_err(|e| format!("copy {}: {e}", from.display()))?;
    }
    copy_dir(&root.join(ASSETS), &bundle.join("assets"))?;
    let mut files = Vec::new();
    for sub in ["worker", "assets"] {
        let mut found = Vec::new();
        walk_files(&bundle.join(sub), &mut found);
        files.extend(found.iter().map(|p| rel_path(&bundle, p)));
    }
    files.sort();
    if !files.iter().any(|f| f == "worker/index.js") {
        return Err(format!(
            "[RUSTY-E082] worker-build wrote no index.js in {OUT_DIR}/build"
        ));
    }
    let manifest = serde_json::json!({
        "format": BUNDLE_FORMAT,
        "rusty": env!("CARGO_PKG_VERSION"),
        "source": source,
        "npm": npm_hash(root),
        "build_id": build_id,
        "main": "worker/index.js",
        "assets": "assets",
        "files": files,
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    let path = bundle.join(BUNDLE_MANIFEST);
    std::fs::write(&path, text).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(files.len())
}

/// Replaces [`DIST`] with a copy of [`BUNDLE`] (the same thing `npm run build` does), so
/// `wrangler dev` and `rusty preview` serve what Fredrin hosting deploys. A `dist/` holding
/// anything but `worker/` and `assets/` (a static export) is left alone: returns false.
fn sync_dist(root: &Path) -> Result<bool> {
    let dist = root.join(DIST);
    if let Ok(entries) = std::fs::read_dir(&dist) {
        if entries
            .flatten()
            .any(|e| !matches!(e.file_name().to_str(), Some("worker" | "assets")))
        {
            return Ok(false);
        }
    }
    if dist.exists() {
        std::fs::remove_dir_all(&dist).map_err(|e| format!("clear {}: {e}", dist.display()))?;
    }
    for sub in ["worker", "assets"] {
        let dest = dist.join(sub);
        std::fs::create_dir_all(&dest).map_err(|e| format!("create {}: {e}", dest.display()))?;
        copy_dir(&root.join(BUNDLE).join(sub), &dest)?;
    }
    Ok(true)
}

/// What to change in an existing wrangler config written by an older `rusty` (a Rust
/// `build.command`, or the Worker in `.rusty/`), which Fredrin hosting cannot build.
fn config_hint(root: &Path) -> Option<String> {
    let text = ["wrangler.jsonc", "wrangler.json", "wrangler.toml"]
        .iter()
        .find_map(|name| std::fs::read_to_string(root.join(name)).ok())?;
    let rust_build = text.lines().any(|l| {
        let l = l.trim_start();
        !l.starts_with("//")
            && !l.starts_with('#')
            && l.contains("command")
            && l.contains("rusty build")
    });
    if !rust_build && !text.contains(".rusty/workers") {
        return None;
    }
    Some(format!(
        "rusty: your wrangler config builds with Rust or serves {OUT_DIR}/, which Fredrin hosting (JavaScript builds only) cannot do. To deploy the committed {BUNDLE}/ bundle instead: set \"main\" to \"{DIST_MAIN}\", set \"assets\" \"directory\" to \"{DIST_ASSETS}\", remove the \"build\" section, and add \"build\": \"node scripts/hosting-build.mjs\" to the \"scripts\" of package.json (see AGENTS.md, \"Cloudflare Workers\")"
    ))
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk_files(&path, out),
            Ok(kind) if kind.is_file() => out.push(path),
            _ => {}
        }
    }
}

/// `path` relative to `base`, with `/` separators on every platform.
fn rel_path(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether [`source_hash`] reads `rel` (a `/`-separated path in the project).
pub fn is_source(rel: &str) -> bool {
    SOURCE_FILES.contains(&rel)
        || rel
            .split_once('/')
            .is_some_and(|(dir, _)| SOURCE_DIRS.contains(&dir))
}

/// The sources a Worker bundle is built from, hashed the same way on every platform and
/// by `scripts/hosting-build.mjs` (which refuses a bundle whose hash differs, `RUSTY-E108`):
/// [`SOURCE_FILES`] plus every file under [`SOURCE_DIRS`], skipping dotfiles, sorted by
/// their `/`-separated relative path (bytewise); for each, SHA-256 over the path, a NUL,
/// the byte length (decimal), a NUL and the contents with CRLF read as LF (so a Windows
/// checkout hashes like a Linux one). The first 16 bytes, in hex.
pub fn source_hash(root: &Path) -> String {
    fn hidden(path: &Path) -> bool {
        path.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
    }
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if hidden(&path) {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk(&path, out),
                Ok(kind) if kind.is_file() => out.push(path),
                _ => {}
            }
        }
    }
    let mut files: Vec<PathBuf> = SOURCE_FILES
        .iter()
        .map(|f| root.join(f))
        .filter(|p| p.is_file())
        .collect();
    for dir in SOURCE_DIRS {
        walk(&root.join(dir), &mut files);
    }
    let mut files: Vec<(String, PathBuf)> =
        files.into_iter().map(|p| (rel_path(root, &p), p)).collect();
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    hash_paths(files)
}

/// See [`source_hash`]. Files that cannot be read are left out.
fn hash_paths(files: impl IntoIterator<Item = (String, PathBuf)>) -> String {
    hash_files(
        files
            .into_iter()
            .filter_map(|(rel, path)| Some((rel, std::fs::read(path).ok()?))),
    )
}

/// The hash of `files` in the order given, as [`source_hash`] describes.
pub fn hash_files(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for (rel, bytes) in files {
        let bytes = lf(&bytes);
        hash.update(rel.as_bytes());
        hash.update([0]);
        hash.update(bytes.len().to_string().as_bytes());
        hash.update([0]);
        hash.update(&bytes);
    }
    hash.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The npm lockfiles the `js/` bundles were installed from, hashed like [`source_hash`] (its
/// own field, so bundles stay readable by the `hosting-build.mjs` of older projects).
pub fn npm_hash(root: &Path) -> String {
    hash_paths(
        lockfiles()
            .into_iter()
            .map(|name| (name.to_string(), root.join(name))),
    )
}

fn lockfiles() -> Vec<&'static str> {
    let mut locks: Vec<&str> = crate::npm::Manager::ALL
        .iter()
        .map(|m| m.lockfile())
        .collect();
    locks.sort_unstable();
    locks
}

/// Whether a bundle depends on `rel`: [`source_hash`] or [`npm_hash`] reads it.
pub fn is_input(rel: &str) -> bool {
    is_source(rel) || lockfiles().contains(&rel)
}

/// `bytes` with every CRLF replaced by LF.
fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

pub fn copy_dir(from: &Path, to: &Path) -> Result {
    for entry in std::fs::read_dir(from).map_err(|e| format!("read {}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let dest = to.join(entry.file_name());
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            copy_dir(&path, &dest)?;
        } else if kind.is_file() {
            std::fs::copy(&path, &dest).map_err(|e| format!("copy {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// The package name from Cargo.toml, as a valid Worker name.
pub fn worker_name(root: &Path) -> String {
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(value) = line.strip_prefix("name").map(str::trim_start) {
                if let Some(value) = value.strip_prefix('=') {
                    let name = value.trim().trim_matches('"');
                    return sanitize(name);
                }
            }
        }
    }
    sanitize(
        &root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "rusty-app".into()),
    )
}

fn sanitize(name: &str) -> String {
    let s: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        "rusty-app".into()
    } else {
        s
    }
}

/// A hash of the app's sources (`app/`, `src/`, `public/`, `Cargo.toml`, `Cargo.lock`).
pub fn build_id(root: &Path) -> String {
    use sha2::{Digest, Sha256};
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = vec![root.join("Cargo.toml"), root.join("Cargo.lock")];
    for dir in ["app", "src", "public"] {
        walk(&root.join(dir), &mut files);
    }
    files.sort();
    let mut hash = Sha256::new();
    for file in files {
        if let Ok(bytes) = std::fs::read(&file) {
            hash.update(
                file.strip_prefix(root)
                    .unwrap_or(&file)
                    .to_string_lossy()
                    .as_bytes(),
            );
            hash.update([0]);
            hash.update(&bytes);
        }
    }
    hash.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A new `wrangler.jsonc`: the Worker and its static assets from `dist/` (the committed
/// `deploy/` bundle, copied by `npm run build`), D1 bound as `DB` and R2 as `FILES`. No
/// `build.command`: Fredrin hosting builds with JavaScript only, so the Rust build runs
/// ahead of time (`rusty build --target workers`).
pub fn wrangler_config(name: &str) -> String {
    format!(
        r#"// Cloudflare Workers config for this Rusty app, written by `rusty new`.
// rusty never overwrites it: edit freely (rate limits, R2, vars). See AGENTS.md.
//
// No Rust build here: `rusty build --target workers` writes the deploy bundle (deploy/,
// commit it), and `npm run build` (plain Node) checks it is up to date and copies it to
// dist/, which is all this config serves. Fredrin hosting runs only that npm step.
{{
  "name": "{name}",
  // The Worker module worker-build emitted (the app's src/lib.rs compiled to wasm32).
  "main": "{DIST_MAIN}",
  "compatibility_date": "{COMPATIBILITY_DATE}",
  // public/**, /_rusty/globals.css, islands, JS bundles and /AGENTS.md, served before the Worker runs.
  "assets": {{
    "directory": "{DIST_ASSETS}"
  }},
  // SQLite on Cloudflare D1, read by `rusty::db` as env.DB. No database_id: the host
  // binds the real database at deploy; `wrangler dev` uses a local one.
  "d1_databases": [
    {{
      "binding": "DB",
      "database_name": "{name}",
      "migrations_dir": "migrations"
    }}
  ],
  // Uploads and other files (`rusty::files`, env.FILES), and page-cache revalidations shared by
  // every location. The name is a label: Fredrin hosting binds a private bucket of its own.
  "r2_buckets": [{{ "binding": "FILES", "bucket_name": "{name}-files" }}]
  // Optional: rate limits, checked with `rusty::rate_limit::per_visitor(req, "RATE_LIMITER")`.
  // `period` is 10 or 60 seconds. Put it after a comma above:
  // "ratelimits": [{{ "name": "RATE_LIMITER", "namespace_id": "1001", "simple": {{ "limit": 20, "period": 60 }} }}]
}}
"#
    )
}

/// The wrangler command: `RUSTY_WRANGLER` (split on whitespace), else `wrangler` on
/// PATH, else `npx wrangler@<pinned>`. PATH lookups return the file found, so a
/// Windows `wrangler.cmd` / `npx.cmd` is spawned by its full name.
fn wrangler() -> Result<Vec<String>> {
    if let Ok(cmd) = std::env::var("RUSTY_WRANGLER") {
        let parts: Vec<String> = cmd.split_whitespace().map(str::to_string).collect();
        if !parts.is_empty() {
            return Ok(parts);
        }
    }
    if let Some(wrangler) = on_path("wrangler") {
        return Ok(vec![wrangler.to_string_lossy().into_owned()]);
    }
    if let Some(npx) = on_path("npx") {
        return Ok(vec![
            npx.to_string_lossy().into_owned(),
            "--yes".into(),
            format!("wrangler@{WRANGLER_VERSION}"),
        ]);
    }
    Err(format!(
        "[RUSTY-E083] wrangler not found: install Node.js 22+ (for npx), or `npm i -g wrangler@{WRANGLER_VERSION}`, or set RUSTY_WRANGLER"
    ))
}

fn on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names: &[String] = &if cfg!(windows) {
        vec![
            format!("{program}.exe"),
            format!("{program}.cmd"),
            program.to_string(),
        ]
    } else {
        vec![program.to_string()]
    };
    std::env::split_paths(&path).find_map(|dir| {
        names
            .iter()
            .map(|n| dir.join(n))
            .find(|candidate| candidate.is_file())
    })
}

fn has_migrations(root: &Path) -> bool {
    std::fs::read_dir(root.join("migrations"))
        .map(|dir| {
            dir.flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "sql"))
        })
        .unwrap_or(false)
}

/// Builds the Worker for local use, applies `migrations/` to the local D1, then runs
/// `wrangler dev`.
pub fn preview(port: u16) -> Result {
    let root = project::root()?;
    // With an older config wrangler runs `rusty build --target workers` itself and serves that.
    let own_build = config_hint(&root).is_none() && has_config(&root);
    if own_build {
        build_preview(&root)?;
    } else {
        build_in(&root)?;
    }
    let wrangler = wrangler()?;

    // A config from an older `rusty` has `build.command` (`rusty build --target workers`),
    // which `wrangler dev` runs itself: make sure it finds this `rusty`, and that it reuses
    // the build above. New configs have no build command and serve dist/.
    let mut path = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .map(|dir| vec![dir])
        .unwrap_or_default();
    if let Some(existing) = std::env::var_os("PATH") {
        path.extend(std::env::split_paths(&existing));
    }
    let path = std::env::join_paths(path).map_err(|e| e.to_string())?;
    // One-shot: the first `rusty build --target workers` wrangler runs skips the build.
    if config_hint(&root).is_some() {
        std::fs::write(root.join(PREBUILT_MARKER), b"").map_err(|e| e.to_string())?;
    }
    let run = |args: &[&str]| -> Result<std::process::ExitStatus> {
        Command::new(&wrangler[0])
            .args(&wrangler[1..])
            .args(args)
            .current_dir(&root)
            .env("PATH", &path)
            .env(PREBUILT_ENV, "1")
            .env("CI", "1")
            .status()
            .map_err(|e| format!("[RUSTY-E083] cannot run {}: {e}", wrangler.join(" ")))
    };

    if has_migrations(&root) {
        println!("rusty: applying migrations/ to the local D1 database");
        let status = run(&["d1", "migrations", "apply", "DB", "--local"])?;
        if !status.success() {
            return Err(format!(
                "[RUSTY-E084] `wrangler d1 migrations apply DB --local` failed ({status}); errors above"
            ));
        }
    }

    let port = port.to_string();
    println!("rusty: starting wrangler dev on http://127.0.0.1:{port}");
    let mut args = vec!["dev", "--port", &port, "--ip", "127.0.0.1"];
    let (main, assets) = (
        format!("{PREVIEW_DIR}/build/index.js"),
        format!("{PREVIEW_DIR}/assets"),
    );
    if own_build {
        // Instead of the config's `main` and `assets.directory`; the rest of it applies.
        args.extend([main.as_str(), "--assets", assets.as_str()]);
    }
    // Signed cookies and sessions need RUSTY_SECRET: unless `.dev.vars` sets one, the
    // preview gets a random one. Never the environment's: it would show in `ps`.
    let secret_var;
    if !dev_vars_set(&root, "RUSTY_SECRET") {
        println!("rusty: no RUSTY_SECRET in .dev.vars; the preview uses a random one (sessions end when it stops)");
        secret_var = format!("RUSTY_SECRET:{}", crate::dev::random_secret());
        args.extend(["--var", &secret_var]);
    }
    let status = run(&args)?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("[RUSTY-E084] wrangler dev exited with {status}"))
    }
}

/// Whether `.dev.vars` (wrangler's local secrets file) sets `name`.
fn dev_vars_set(root: &Path, name: &str) -> bool {
    std::fs::read_to_string(root.join(".dev.vars")).is_ok_and(|vars| {
        vars.lines().any(|l| {
            l.trim_start()
                .strip_prefix(name)
                .is_some_and(|r| r.trim_start().starts_with('='))
        })
    })
}
