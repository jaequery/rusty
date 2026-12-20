//! `rusty build` and `rusty start`.

use std::path::PathBuf;
use std::process::Command;

use crate::{project, tailwind, Result};

/// Where `rusty build` records the release binary for `rusty start`.
const BIN_RECORD: &str = ".rusty/release-bin";

/// Minified CSS plus `cargo build --release`. Returns the binary path.
pub fn run() -> Result<PathBuf> {
    let root = project::root()?;
    tailwind::build(&root, true)?;
    println!("rusty: built {} (minified)", tailwind::OUTPUT);
    let out = project::cargo_build(&root, true)?;
    let Some(binary) = out.binary else {
        return Err("[RUSTY-E023] release build failed (errors above)".into());
    };
    std::fs::create_dir_all(root.join(".rusty")).map_err(|e| e.to_string())?;
    std::fs::write(root.join(BIN_RECORD), binary.to_string_lossy().as_bytes())
        .map_err(|e| e.to_string())?;
    println!("rusty: built {}", binary.display());
    println!(
        "rusty: run it with `rusty start` (from this directory, so public/ and .rusty/ are found)"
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
