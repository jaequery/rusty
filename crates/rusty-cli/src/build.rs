//! `rusty build` and `rusty start`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::diag::{self, Diagnostic};
use crate::{islands, js, project, release, tailwind, Result};

/// Where `rusty build` records the release binary for `rusty start`.
const BIN_RECORD: &str = ".rusty/release-bin";

/// The page cache store `rusty build` prerenders into and `rusty start` serves from
/// (`RUSTY_CACHE_DISK`, unless it is set).
pub const CACHE_DIR: &str = ".rusty/cache";

/// How long the prerender or export step may run.
const STEP_TIMEOUT: Duration = Duration::from_secs(600);

/// `rusty build --static`: where and how to write the files.
pub struct StaticExport {
    /// The output folder (replaced).
    pub out: PathBuf,
    /// `docs/intro/index.html` instead of `docs/intro.html`.
    pub trailing_slash: bool,
    /// The `Host` header of the rendered requests.
    pub host: String,
}

/// What the build produced.
struct Built {
    binary: PathBuf,
    /// `{"prerender": {...}}` or `{"export": {...}}`: merged into the JSON report.
    report: Value,
}

/// `rusty build [--static] [--json]`. With `--json`, stdout gets one JSON report:
/// `{"ok": bool, "binary": path|null, "diagnostics": [...]}` plus `prerender` (what was
/// stored in the page cache, what was skipped) or `export` (`out`, `pages`, `files`);
/// people's output goes to stderr.
///
/// With `bundle`, a committed Worker bundle (`deploy/`) that no longer matches the sources is
/// rebuilt afterwards, so it can be committed with them. Its failure is a warning: the native
/// build is fine. The JSON report says what happened in `bundle` (`rebuilt` or `failed`).
pub fn run(json: bool, bundle: bool, export: Option<StaticExport>) -> Result {
    let mut result = build(json, export.as_ref());
    if let (Ok(built), true, None) = (&mut result, bundle, &export) {
        let state = project::root().and_then(|root| crate::workers::refresh(&root));
        let state = match state {
            Ok(false) => None,
            Ok(true) => Some("rebuilt"),
            Err(e) => {
                eprintln!("rusty: warning: {e}");
                Some("failed")
            }
        };
        if let (Some(state), Some(report)) = (state, built.report.as_object_mut()) {
            report.insert("bundle".into(), state.into());
        }
    }
    if json {
        let (binary, diagnostics, extra) = match &result {
            Ok(b) => (
                Some(b.binary.to_string_lossy().to_string()),
                Vec::new(),
                b.report.clone(),
            ),
            Err(d) => (None, d.clone(), Value::Null),
        };
        let mut report = json!({
            "ok": result.is_ok(),
            "binary": binary,
            "diagnostics": diag::to_json(&diagnostics),
        });
        if let (Some(report), Some(extra)) = (report.as_object_mut(), extra.as_object()) {
            report.extend(extra.clone());
        }
        println!("{report}");
        return result.map(|_| ()).map_err(|_| String::new());
    }
    match result {
        Ok(_) => Ok(()),
        // Compiler errors were already printed as they came; finish with the summary.
        Err(diagnostics) => Err(diagnostics
            .last()
            .map(Diagnostic::human)
            .unwrap_or_default()),
    }
}

/// Minified CSS, the JS bundles, the islands' WASM, then `cargo build --release`, then
/// the prerender (or, with `--static`, the export) run by the binary.
fn build(json: bool, export: Option<&StaticExport>) -> std::result::Result<Built, Vec<Diagnostic>> {
    let coded = |e: String| vec![Diagnostic::from_message(&e)];
    let say = |line: String| {
        if json {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };
    let root = project::root().map_err(coded)?;
    release::check(&root).map_err(|p| coded(p.into()))?;
    tailwind::build(&root, true).map_err(coded)?;
    say(format!("rusty: built {} (minified)", tailwind::OUTPUT));
    let js_env = match js::build(&root, true) {
        Ok(Some(bundle)) => {
            say(format!(
                "rusty: bundled js/ → {}/ ({} entr{}: {}; {})",
                js::ASSETS_DIR,
                bundle.entries.len(),
                if bundle.entries.len() == 1 {
                    "y"
                } else {
                    "ies"
                },
                bundle
                    .entries
                    .iter()
                    .map(|e| e.js.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                size(bundle.bytes)
            ));
            bundle.env()
        }
        Ok(None) => String::new(),
        Err(failure) => {
            eprintln!("{}", failure.text);
            return Err(failure.diagnostics);
        }
    };
    let islands_env = match islands::build(&root, true) {
        Ok(Some(assets)) => {
            say(format!(
                "rusty: built islands → {}/{} ({}{})",
                islands::ASSETS_DIR,
                assets.wasm,
                size(assets.wasm_bytes),
                if assets.optimized {
                    ", wasm-opt -Oz"
                } else {
                    "; install binaryen's wasm-opt to shrink it further"
                }
            ));
            assets.env()
        }
        Ok(None) => String::new(),
        Err(islands::Error::Setup(msg)) => return Err(coded(msg)),
        Err(islands::Error::Build(msg)) => {
            return Err(coded(format!(
                "[RUSTY-E056] src/islands.rs did not build for the browser\n{msg}"
            )))
        }
    };
    let out = project::cargo_build(&root, true, &islands_env, &js_env).map_err(coded)?;
    let Some(binary) = out.binary else {
        let mut diagnostics = out.diagnostics;
        diagnostics.push(Diagnostic::from_message(
            "[RUSTY-E023] release build failed (errors above)",
        ));
        return Err(diagnostics);
    };
    let io = |e: std::io::Error| coded(format!("[RUSTY-E099] {e}"));
    std::fs::create_dir_all(root.join(".rusty")).map_err(io)?;
    std::fs::write(root.join(BIN_RECORD), binary.to_string_lossy().as_bytes()).map_err(io)?;
    say(format!("rusty: built {}", binary.display()));
    let report = match export {
        Some(export) => export_static(&root, &binary, export, json, &say)?,
        None => {
            let report = prerender(&root, &binary, &say);
            say(
                "rusty: run it with `rusty start` (from this directory, so public/ and .rusty/ are found)"
                    .into(),
            );
            report
        }
    };
    Ok(Built { binary, report })
}

/// Runs `binary` with `args` (a build step of `rusty::run`) and returns the JSON report
/// it prints last. A binary that starts serving instead (its `main` does not call
/// `rusty::run`) is stopped.
fn run_step(
    root: &Path,
    binary: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> std::result::Result<Value, String> {
    let mut child = Command::new(binary)
        .args(args)
        .current_dir(root)
        .env("RUSTY_ROOT", root)
        .env("PORT", "0")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", binary.display()))?;
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let started = Instant::now();
    let mut last = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) if line.starts_with("rusty: ready on") => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} started a server instead of running `{}`: call `rusty::run(app())` from src/main.rs",
                    binary.display(),
                    args[0]
                ));
            }
            Ok(line) if line.starts_with('{') => last = Some(line),
            // The app's own output.
            Ok(line) => eprintln!("{line}"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if started.elapsed() > STEP_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "`{} {}` did not finish within {} s",
                        binary.display(),
                        args[0],
                        STEP_TIMEOUT.as_secs()
                    ));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let report = last
        .and_then(|l| serde_json::from_str::<Value>(&l).ok())
        .ok_or_else(|| {
            format!(
                "`{} {}` exited with {status} and no report",
                binary.display(),
                args[0]
            )
        })?;
    Ok(report)
}

/// `rusty build`: renders every cacheable page into the page cache store (`.rusty/cache`,
/// or `RUSTY_CACHE_DISK`), so `rusty start` answers first requests from it. Problems are
/// warnings: the build itself succeeded.
fn prerender(root: &Path, binary: &Path, say: &dyn Fn(String)) -> Value {
    let custom = std::env::var("RUSTY_CACHE_DISK")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let dir = match &custom {
        Some(dir) => PathBuf::from(dir),
        None => {
            let dir = root.join(CACHE_DIR);
            // Entries are per build of the binary: older builds' folders are dead weight.
            let _ = std::fs::remove_dir_all(&dir);
            dir
        }
    };
    let dir_text = dir.to_string_lossy().to_string();
    let report = match run_step(
        root,
        binary,
        &["--prerender"],
        &[("RUSTY_CACHE_DISK", &dir_text)],
    ) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("rusty: warning: [RUSTY-E123] prerendering skipped: {e}");
            return json!({ "prerender": null });
        }
    };
    let done = &report["prerender"];
    let list = |key: &str| done[key].as_array().cloned().unwrap_or_default();
    let stored = list("stored");
    let shown = if custom.is_some() {
        dir_text.clone()
    } else {
        CACHE_DIR.to_string()
    };
    if !stored.is_empty() {
        say(format!(
            "rusty: prerendered {} page{} into {shown} (served as x-rusty-cache: HIT from the first request)",
            stored.len(),
            if stored.len() == 1 { "" } else { "s" }
        ));
    }
    for s in list("skipped") {
        say(format!(
            "rusty:   per request: {} ({}): {}",
            s["path"].as_str().unwrap_or(""),
            s["file"].as_str().unwrap_or(""),
            s["reason"].as_str().unwrap_or("")
        ));
    }
    for p in list("problems") {
        eprintln!(
            "rusty: warning: [{}] {} ({}): {}",
            p["code"].as_str().unwrap_or("RUSTY-E123"),
            p["path"].as_str().unwrap_or(""),
            p["file"].as_str().unwrap_or(""),
            p["reason"].as_str().unwrap_or("")
        );
    }
    json!({ "prerender": done })
}

/// `rusty build --static`: the binary renders every route and writes the files.
fn export_static(
    root: &Path,
    binary: &Path,
    export: &StaticExport,
    json: bool,
    say: &dyn Fn(String),
) -> std::result::Result<Value, Vec<Diagnostic>> {
    let out = if export.out.is_absolute() {
        export.out.clone()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| root.to_path_buf())
            .join(&export.out)
    };
    let out_text = out.to_string_lossy().to_string();
    let mut args = vec![
        "--export",
        out_text.as_str(),
        "--host",
        export.host.as_str(),
    ];
    if export.trailing_slash {
        args.push("--trailing-slash");
    }
    let report = run_step(root, binary, &args, &[("RUSTY_CACHE", "off")]).map_err(|e| {
        vec![Diagnostic::from_message(&format!(
            "[RUSTY-E123] static export failed: {e}"
        ))]
    })?;
    if report["ok"] == true {
        let done = &report["export"];
        let pages = done["pages"].as_array().map_or(0, Vec::len);
        say(format!(
            "rusty: exported {pages} page{} ({} files) to {}",
            if pages == 1 { "" } else { "s" },
            done["files"],
            out.display()
        ));
        return Ok(json!({ "export": done }));
    }
    let problems = report["problems"].as_array().cloned().unwrap_or_default();
    let mut diagnostics: Vec<Diagnostic> = problems
        .iter()
        .map(|p| {
            let code = p["code"].as_str().unwrap_or("RUSTY-E121");
            let mut d = Diagnostic::from_message(&format!(
                "[{code}] {}: {}",
                p["path"].as_str().unwrap_or(""),
                p["reason"].as_str().unwrap_or("")
            ));
            d.file = p["file"]
                .as_str()
                .filter(|f| !f.is_empty())
                .map(str::to_string);
            d
        })
        .collect();
    if !json {
        for d in &diagnostics {
            eprintln!("{}", d.human());
        }
    }
    let first = problems
        .first()
        .and_then(|p| p["code"].as_str())
        .unwrap_or("RUSTY-E121")
        .to_string();
    diagnostics.push(Diagnostic::from_message(&format!(
        "[{first}] {} route{} cannot be written as static files (listed above); nothing was written",
        problems.len(),
        if problems.len() == 1 { "" } else { "s" }
    )));
    Err(diagnostics)
}

/// Runs the binary from `rusty build`.
pub fn start(port: u16) -> Result {
    let root = project::root()?;
    let record = root.join(BIN_RECORD);
    let binary = std::fs::read_to_string(&record)
        .map(|s| PathBuf::from(s.trim()))
        .ok()
        .filter(|p| p.is_file())
        .ok_or_else(|| "[RUSTY-E024] no release build: run `rusty build` first".to_string())?;
    let mut cmd = Command::new(&binary);
    cmd.current_dir(&root)
        .env("PORT", port.to_string())
        .env("RUSTY_ROOT", &root);
    // Serve the pages `rusty build` prerendered.
    if std::env::var_os("RUSTY_CACHE_DISK").is_none() {
        cmd.env("RUSTY_CACHE_DISK", root.join(CACHE_DIR));
    }
    // On Unix, become the server so signals (Ctrl-C, `kill`) reach it directly.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        Err(format!(
            "[RUSTY-E025] cannot run {}: {err}",
            binary.display()
        ))
    }
    #[cfg(not(unix))]
    {
        let status = cmd
            .status()
            .map_err(|e| format!("[RUSTY-E025] cannot run {}: {e}", binary.display()))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{} exited with {status}", binary.display()))
        }
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}
