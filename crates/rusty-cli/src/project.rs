//! Finding the project and building it with cargo.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    /// Errors (rendered compiler messages, failed build-script output), plain text.
    pub errors: String,
}

/// Runs `cargo build` (plus `--release` when asked), printing compiler messages as they come.
pub fn cargo_build(root: &Path, release: bool) -> Result<BuildOutput> {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.arg("build")
        .arg("--message-format=json")
        .current_dir(root);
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
            if !progress {
                eprintln!("{line}");
                captured.push_str(&line);
                captured.push('\n');
            } else if trimmed.starts_with("Compiling") && !trimmed.contains("rusty") {
                // Keep the terminal quiet but show that dependencies are compiling.
                eprintln!("{line}");
            }
        }
        captured
    });

    let mut errors = String::new();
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
            Some("compiler-message") => {
                let level = msg["message"]["level"].as_str().unwrap_or("");
                if let Some(rendered) = msg["message"]["rendered"].as_str() {
                    // App files are compiled through absolute `#[path]`s; show them relative.
                    let rendered = rendered.replace(&prefix, "");
                    let rendered = rendered.as_str();
                    eprint!("{rendered}");
                    if level == "error" {
                        errors.push_str(rendered);
                    }
                }
            }
            Some("compiler-artifact") => {
                let is_bin = msg["target"]["kind"]
                    .as_array()
                    .is_some_and(|k| k.iter().any(|v| v == "bin"));
                if is_bin {
                    if let Some(exe) = msg["executable"].as_str() {
                        binary = Some(PathBuf::from(exe));
                    }
                }
            }
            _ => {}
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let captured = stderr_thread.join().unwrap_or_default();
    if status.success() {
        if binary.is_none() {
            return Err("[RUSTY-E022] cargo built no binary: does src/main.rs exist?".into());
        }
        return Ok(BuildOutput {
            binary,
            errors: String::new(),
        });
    }
    if !captured.trim().is_empty() {
        errors.push_str(&captured);
    }
    if errors.trim().is_empty() {
        errors = format!("cargo build failed ({status})");
    }
    Ok(BuildOutput {
        binary: None,
        errors,
    })
}
