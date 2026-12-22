//! Finding the project and building it with cargo.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::diag::{self, Diagnostic};
use crate::Result;

/// The project root: the nearest directory (from the current one up) with `Cargo.toml` and `app/`.
pub fn root() -> Result<PathBuf> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut dir: Option<&Path> = Some(&cwd);
    while let Some(d) = dir {
        if d.join("Cargo.toml").is_file() && d.join("app").is_dir() {
            return Ok(d.to_path_buf());
        }
        dir = d.parent();
    }
    Err(format!(
        "[RUSTY-E020] no Rusty project here ({}): expected Cargo.toml and app/. Create one with `rusty new my-app`",
        cwd.display()
    ))
}

/// The outcome of `cargo build`.
pub struct BuildOutput {
    /// The app binary, when the build succeeded.
    pub binary: Option<PathBuf>,
    /// Errors (coded headline plus rendered compiler messages, failed build-script output), plain text.
    pub errors: String,
    /// The same errors as coded diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

/// The `[package] name` from `Cargo.toml`, if it can be read.
pub fn package_name(root: &Path) -> Option<String> {
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut in_package = false;
    for line in toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(value) = line.strip_prefix("name") {
                let value = value.trim_start().strip_prefix('=')?.trim();
                return Some(value.trim_matches('"').to_string());
            }
        }
    }
    None
}

/// Runs `cargo build` (plus `--release` when asked), printing compiler messages as they come.
///
/// `islands` is passed to `rusty-build` as `RUSTY_ISLANDS` (`<js> <wasm>`, empty for none),
/// `js` as `RUSTY_JS` (`name=file.js[,file.css] ...`, empty for none).
///
/// First the images in `public/` are recorded in `.rusty/images/` (with resized copies for
/// a `release` build, see [`crate::images`]); the manifest reaches `rusty-build` in
/// `RUSTY_IMAGES`.
pub fn cargo_build(root: &Path, release: bool, islands: &str, js: &str) -> Result<BuildOutput> {
    let images = prepare_images(root, release);
    // With mold installed, link the app through `mold -run` (see `speed.rs`).
    let mut cmd = match crate::speed::mold() {
        Some(mold) => {
            let mut cmd = Command::new(mold);
            cmd.arg("-run")
                .arg(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
            cmd
        }
        None => cargo_command(),
    };
    cmd.current_dir(root)
        .env(crate::release::VERSION_ENV, crate::release::VERSION)
        .env("RUSTY_ISLANDS", islands)
        .env("RUSTY_JS", js)
        .env("RUSTY_IMAGES", images)
        .env("RUSTY_INPUTS", rusty_build::optional_inputs(root));
    if !release && has_cdylib(root) {
        cmd.env("RUSTY_SKIP_CDYLIB", "1");
    }
    cargo(cmd, root, "build", release, true, "bin", &[])
}

/// Whether the app's library is also a `cdylib` (for the Worker build).
fn has_cdylib(root: &Path) -> bool {
    std::fs::read_to_string(root.join("Cargo.toml")).is_ok_and(|toml| {
        toml.lines()
            .any(|l| l.trim_start().starts_with("crate-type") && l.contains("\"cdylib\""))
    })
}

/// The warning of the `cdylib` link that `RUSTY_SKIP_CDYLIB` skips (see `rusty_build`): the
/// version number `cc -dumpversion` prints.
fn is_skipped_link(message: &serde_json::Value) -> bool {
    message["code"]["code"] == "linker_messages"
        && message["message"].as_str().is_some_and(|text| {
            text.strip_prefix("linker stdout: ")
                .is_some_and(|v| v.trim().chars().all(|c| c.is_ascii_digit() || c == '.'))
        })
}

/// Runs [`crate::images::prepare`] and prints what it did (on stderr: `--json` keeps stdout
/// for events). Returns the manifest path for `RUSTY_IMAGES` (empty when there are
/// no images, or it failed).
pub fn prepare_images(root: &Path, variants: bool) -> String {
    let started = std::time::Instant::now();
    match crate::images::prepare(root, variants) {
        Ok(done) => {
            for warning in &done.warnings {
                eprintln!("rusty: {warning}");
            }
            if done.generated > 0 {
                eprintln!(
                    "rusty: resized {} image{} in public/ → {}/ ({} files, {:.1}s; originals {} KiB, AVIF at full size {} KiB)",
                    done.images,
                    if done.images == 1 { "" } else { "s" },
                    crate::images::DIR,
                    done.generated,
                    started.elapsed().as_secs_f32(),
                    done.original_bytes / 1024,
                    done.avif_bytes / 1024,
                );
            }
            if done.manifest.is_file() {
                done.manifest.to_string_lossy().into_owned()
            } else {
                String::new() // no images
            }
        }
        Err(e) => {
            eprintln!(
                "rusty: [RUSTY-E168] cannot write {}: {e}",
                crate::images::DIR
            );
            String::new()
        }
    }
}

/// `cargo build` of a `kind` artifact (`bin` or `cdylib`) with `extra` arguments, echoing
/// compiler output. `cmd` is a [`cargo_command`] with its directory and environment set.
pub fn cargo_build_with(
    cmd: Command,
    root: &Path,
    release: bool,
    kind: &str,
    extra: &[&str],
) -> Result<BuildOutput> {
    cargo(cmd, root, "build", release, true, kind, extra)
}

/// `cargo test --no-run` with `extra` arguments, echoing compiler output: builds the tests
/// for `rusty test`. Success has no diagnostics.
pub fn cargo_test_build(cmd: Command, root: &Path, extra: &[&str]) -> Result<BuildOutput> {
    cargo(cmd, root, "test", false, true, "test", extra)
}

/// `cargo` (or `$CARGO`).
pub fn cargo_command() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
}

/// Runs `cargo check` without printing anything; for `rusty doctor`.
pub fn cargo_check(root: &Path) -> Result<BuildOutput> {
    let mut cmd = cargo_command();
    cmd.current_dir(root);
    cargo(cmd, root, "check", false, false, "bin", &[])
}

fn cargo(
    mut cmd: Command,
    root: &Path,
    subcommand: &str,
    release: bool,
    echo: bool,
    kind: &str,
    extra: &[&str],
) -> Result<BuildOutput> {
    cmd.arg(subcommand).arg("--message-format=json").args(extra);
    if release {
        cmd.arg("--release");
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!("[RUSTY-E021] cannot run cargo: {e}. Install Rust from https://rustup.rs")
        })?;

    let stderr = child.stderr.take().expect("piped stderr");
    let stderr_thread = std::thread::spawn(move || {
        let mut captured = String::new();
        for line in BufReader::new(stderr)
            .lines()
            .map_while(std::result::Result::ok)
        {
            let trimmed = line.trim_start();
            let progress = [
                "Compiling",
                "Finished",
                "Blocking",
                "Updating",
                "Locking",
                "Downloaded",
                "Downloading",
                "Adding",
                "Building",
            ]
            .iter()
            .any(|p| trimmed.starts_with(p));
            // The warnings themselves are shown; the count may include a skipped one.
            let count = trimmed.starts_with("warning: `") && trimmed.contains("(lib) generated ");
            if !progress && !count {
                if echo {
                    eprintln!("{line}");
                }
                captured.push_str(&line);
                captured.push('\n');
            } else if echo && trimmed.starts_with("Compiling") && !trimmed.contains("rusty") {
                // Keep the terminal quiet but show that dependencies are compiling.
                eprintln!("{line}");
            }
        }
        captured
    });

    let mut errors = String::new();
    let mut diagnostics = Vec::new();
    let mut binary = None;
    let prefix = format!("{}{}", root.display(), std::path::MAIN_SEPARATOR);
    let stdout = child.stdout.take().expect("piped stdout");
    for line in BufReader::new(stdout)
        .lines()
        .map_while(std::result::Result::ok)
    {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        match msg["reason"].as_str() {
            Some("compiler-message") if is_skipped_link(&msg["message"]) => {}
            Some("compiler-message") => {
                let coded = Diagnostic::from_rustc(&msg["message"], &prefix);
                if let Some(rendered) = msg["message"]["rendered"].as_str() {
                    // App files are compiled through absolute `#[path]`s; show them relative.
                    let rendered = rendered.replace(&prefix, "");
                    let mut text = String::new();
                    if let Some(d) = &coded {
                        text.push_str(&d.human());
                        text.push('\n');
                    }
                    text.push_str(&rendered);
                    if echo {
                        eprint!("{text}");
                    }
                    if coded.is_some() {
                        errors.push_str(&text);
                    }
                }
                diagnostics.extend(coded);
            }
            Some("compiler-artifact") => {
                let wanted = msg["target"]["kind"]
                    .as_array()
                    .is_some_and(|k| k.iter().any(|v| v == kind));
                if !wanted {
                    continue;
                }
                if kind == "bin" {
                    if let Some(exe) = msg["executable"].as_str() {
                        binary = Some(PathBuf::from(exe));
                    }
                } else if let Some(files) = msg["filenames"].as_array() {
                    binary = files
                        .iter()
                        .filter_map(|f| f.as_str())
                        .find(|f| f.ends_with(".wasm"))
                        .map(PathBuf::from);
                }
            }
            _ => {}
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let captured = stderr_thread.join().unwrap_or_default();
    if status.success() {
        // `check` and `test --no-run` produce no app binary to hand back.
        if subcommand == "check" || subcommand == "test" {
            return Ok(BuildOutput {
                binary: None,
                errors: String::new(),
                diagnostics: Vec::new(),
            });
        }
        if binary.is_none() {
            return Err(if kind == "bin" {
                "[RUSTY-E022] cargo built no binary: does src/main.rs exist?".into()
            } else {
                format!("[RUSTY-E022] cargo built no {kind} artifact")
            });
        }
        return Ok(BuildOutput {
            binary,
            errors: String::new(),
            diagnostics: Vec::new(),
        });
    }
    // A failed build script (routing errors from rusty-build) reports on stderr.
    for d in diag::from_stderr(&captured) {
        if !diagnostics.contains(&d) {
            errors.push_str(&d.human());
            errors.push('\n');
            diagnostics.push(d);
        }
    }
    if !captured.trim().is_empty() {
        errors.push_str(&captured);
    }
    if errors.trim().is_empty() {
        errors = format!("cargo {subcommand} failed ({status})");
    }
    if diagnostics.is_empty() {
        let first = captured
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("error"))
            .unwrap_or("see the cargo output");
        diagnostics.push(Diagnostic::from_message(&format!(
            "[RUSTY-E023] cargo {subcommand} failed: {first}"
        )));
    }
    Ok(BuildOutput {
        binary: None,
        errors,
        diagnostics,
    })
}
