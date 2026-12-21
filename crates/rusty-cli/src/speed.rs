//! Build speed: the settings that make `rusty dev` rebuilds fast, as `rusty doctor` reports
//! them, and the linker `rusty dev` / `rusty build` use.
//!
//! * The dev profile: `rusty new` writes `[profile.dev] debug = "line-tables-only"` (and no
//!   debug info for dependencies). Less debug info is less to write and link on every build.
//! * The linker: when `mold` is on `PATH` (Linux), the app's `cargo build` runs under
//!   `mold -run`, which swaps the linker without touching `RUSTFLAGS` (so nothing that
//!   `cargo build` or `cargo test` already compiled is invalidated). `RUSTY_MOLD=0` turns it
//!   off. Without mold, x86_64 Linux already links with rust-lld (Rust 1.90+).
//! * Cranelift: only nightly toolchains ship `rustc-codegen-cranelift`, and Rusty builds with
//!   stable Rust, so it is reported, never required or turned on.

use std::path::{Path, PathBuf};
use std::process::Command;

/// `mold`, when it is installed (Linux) and not turned off with `RUSTY_MOLD=0`.
pub fn mold() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") || std::env::var("RUSTY_MOLD").is_ok_and(|v| v == "0") {
        return None;
    }
    find_on_path("mold")
}

fn find_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
}

/// The `debug` setting of `[profile.dev]` in `Cargo.toml` (`None`: not set, so full debug
/// info), read line by line like `project::package_name`.
pub fn dev_debug(cargo_toml: &str) -> Option<String> {
    let mut in_dev = false;
    for line in cargo_toml.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            in_dev = line == "[profile.dev]";
        } else if in_dev {
            if let Some(value) = line.strip_prefix("debug") {
                if let Some(value) = value.trim_start().strip_prefix('=') {
                    return Some(value.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    None
}

/// The suggested dev profile (what `rusty new` writes).
pub const DEV_PROFILE: &str =
    "[profile.dev]\ndebug = \"line-tables-only\"\n\n[profile.dev.package.\"*\"]\ndebug = false";

/// Whether a `debug` value keeps builds lean (anything below full debug info).
pub fn is_lean(debug: &str) -> bool {
    matches!(
        debug,
        "line-tables-only" | "line-directives-only" | "none" | "false" | "0" | "1" | "limited"
    )
}

/// `(ok, message)` for the project's dev profile.
pub fn profile_report(root: &Path) -> (bool, String) {
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    match dev_debug(&toml) {
        Some(d) if is_lean(&d) => (true, format!("[profile.dev] debug = \"{d}\"")),
        Some(d) => (
            false,
            format!("[profile.dev] debug = \"{d}\" writes full debug info on every build; for faster rebuilds use:\n{DEV_PROFILE}"),
        ),
        None => (
            false,
            format!("[profile.dev] keeps full debug info; for faster rebuilds add to Cargo.toml:\n{DEV_PROFILE}"),
        ),
    }
}

/// `(ok, message)` for the linker the app's dev builds use.
pub fn linker_report() -> (bool, String) {
    if let Some(mold) = mold() {
        return (
            true,
            format!(
                "mold ({}): rusty dev and rusty build link through `mold -run`",
                mold.display()
            ),
        );
    }
    let rustc = Command::new("rustc").arg("-vV").output().ok();
    let info = rustc
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    let host = info
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap_or("");
    let minor = info
        .lines()
        .find_map(|l| l.strip_prefix("release: "))
        .and_then(|v| v.split('.').nth(1))
        .and_then(|m| m.parse::<u32>().ok())
        .unwrap_or(0);
    if host == "x86_64-unknown-linux-gnu" && minor >= 90 {
        (
            true,
            "rust-lld (Rust's default on x86_64 Linux); installing mold makes links faster still"
                .into(),
        )
    } else if host.contains("apple") {
        (true, "the Xcode linker (ld-prime is already fast)".into())
    } else if host.contains("linux") {
        (
            false,
            "the system linker; install mold (https://github.com/rui314/mold) and rusty dev uses it".into(),
        )
    } else {
        (true, format!("the default linker for {host}"))
    }
}

/// `(installed, message)` for the Cranelift codegen backend.
pub fn cranelift_report() -> (bool, String) {
    let installed = Command::new("rustup")
        .args(["component", "list", "--installed"])
        .output()
        .ok()
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).contains("rustc-codegen-cranelift"));
    if installed {
        (
            true,
            "rustc-codegen-cranelift is installed, but it needs nightly; Rusty builds with stable Rust and does not use it".into(),
        )
    } else {
        (
            false,
            "not available on this toolchain (only nightly ships it); nothing to do".into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_dev_profile() {
        let template = include_str!("../templates/minimal/Cargo.toml.tmpl");
        assert_eq!(dev_debug(template).as_deref(), Some("line-tables-only"));
        assert!(
            template.contains(DEV_PROFILE),
            "the template writes DEV_PROFILE"
        );
        assert_eq!(dev_debug("[package]\nname = \"x\"\n"), None);
        assert_eq!(
            dev_debug("[profile.release]\ndebug = true\n[profile.dev]\ndebug = 2 # full\n")
                .as_deref(),
            Some("2")
        );
        assert!(is_lean("line-tables-only") && !is_lean("2") && !is_lean("true"));
    }
}
