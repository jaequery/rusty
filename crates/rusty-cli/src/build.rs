//! `rusty build` and `rusty start`.

use std::path::PathBuf;
use std::process::Command;

use crate::diag::{self, Diagnostic};
use crate::{project, tailwind, Result};

/// Where `rusty build` records the release binary for `rusty start`.
const BIN_RECORD: &str = ".rusty/release-bin";

/// `rusty build [--json]`. With `--json`, stdout gets one JSON report:
/// `{"ok": bool, "binary": path|null, "diagnostics": [...]}`; people's output goes to stderr.
pub fn run(json: bool) -> Result {
    let result = build(json);
    if json {
        let (binary, diagnostics) = match &result {
            Ok(b) => (Some(b.to_string_lossy().to_string()), Vec::new()),
            Err(d) => (None, d.clone()),
        };
        let report = serde_json::json!({
            "ok": result.is_ok(),
            "binary": binary,
            "diagnostics": diag::to_json(&diagnostics),
        });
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

/// Minified CSS plus `cargo build --release`. Returns the binary path.
fn build(json: bool) -> std::result::Result<PathBuf, Vec<Diagnostic>> {
    let coded = |e: String| vec![Diagnostic::from_message(&e)];
    let say = |line: String| {
        if json {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };
    let root = project::root().map_err(coded)?;
    tailwind::build(&root, true).map_err(coded)?;
    say(format!("rusty: built {} (minified)", tailwind::OUTPUT));
    let out = project::cargo_build(&root, true).map_err(coded)?;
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
    say(
        "rusty: run it with `rusty start` (from this directory, so public/ and .rusty/ are found)"
            .into(),
    );
    Ok(binary)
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
