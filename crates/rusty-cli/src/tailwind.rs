//! The official Tailwind CSS v4 standalone CLI: one pinned version, downloaded once
//! into a per-user cache and verified against its SHA-256 checksum.
//!
//! Input: `app/globals.css`. Output: `.rusty/globals.css`, served at `/_rusty/globals.css`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use sha2::{Digest, Sha256};

use crate::Result;

/// The pinned Tailwind CSS release.
pub const VERSION: &str = "4.3.5";

/// SHA-256 of each release asset, from the release's `sha256sums.txt`.
const CHECKSUMS: &[(&str, &str)] = &[
    (
        "tailwindcss-linux-arm64",
        "ffcd0d21dbd7c605dc12743ff0c0b47debc963c86b399674084c1c8f2c96ecad",
    ),
    (
        "tailwindcss-linux-arm64-musl",
        "564dad3028c029b0c69042c66a7a79873ed7289b73fcb7b37973fbf79cb9a32f",
    ),
    (
        "tailwindcss-linux-x64",
        "e47695cee3f0d90623a91f3939b08bdee610eb5ad99340adff9d4145b284d6cc",
    ),
    (
        "tailwindcss-linux-x64-musl",
        "bb050edd13f15006d872a9bb1772b908618a8df6806d30bf095cba26a09e640b",
    ),
    (
        "tailwindcss-macos-arm64",
        "f3f4f5d1727e2b693b8f1c9a1492b5dd87008c86ea286bee1589cb458e6235fc",
    ),
    (
        "tailwindcss-macos-x64",
        "a63702686a3ed048b3135d84a73be49ea9d47f880c9b20e54b3ef60934ad8cdf",
    ),
    (
        "tailwindcss-windows-x64.exe",
        "2803583268c53f4713e89943e211081fddb186c0a4a7d07b5c342c6ae853ec95",
    ),
];

/// The pinned SHA-256 of a release asset (`tailwindcss-linux-x64`, ...). The
/// generated Dockerfile checks the binary it downloads against these.
pub fn checksum(asset: &str) -> Option<&'static str> {
    CHECKSUMS.iter().find(|(a, _)| *a == asset).map(|(_, s)| *s)
}

/// Input stylesheet, relative to the project root.
pub const INPUT: &str = "app/globals.css";
/// Output stylesheet, relative to the project root.
pub const OUTPUT: &str = ".rusty/globals.css";

/// Whether programs here need the musl builds. The released CLI is a static musl binary that
/// runs on every Linux, so what it was compiled for says nothing about the machine: the
/// glibc loader does (on Alpine it is only a compatibility shim).
fn musl_host() -> bool {
    let exists = |path: &str| Path::new(path).exists();
    cfg!(target_env = "musl")
        && (exists("/etc/alpine-release")
            || !(exists("/lib64/ld-linux-x86-64.so.2") || exists("/lib/ld-linux-aarch64.so.1")))
}

fn asset_name() -> Result<&'static str> {
    let musl = musl_host();
    let name = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") if musl => "tailwindcss-linux-x64-musl",
        ("linux", "x86_64") => "tailwindcss-linux-x64",
        ("linux", "aarch64") if musl => "tailwindcss-linux-arm64-musl",
        ("linux", "aarch64") => "tailwindcss-linux-arm64",
        ("macos", "x86_64") => "tailwindcss-macos-x64",
        ("macos", "aarch64") => "tailwindcss-macos-arm64",
        ("windows", "x86_64") => "tailwindcss-windows-x64.exe",
        (os, arch) => {
            return Err(format!(
                "[RUSTY-E030] Tailwind has no standalone CLI for {os}/{arch}; set RUSTY_TAILWIND_BIN to a tailwindcss binary"
            ))
        }
    };
    Ok(name)
}

/// The per-user cache: `RUSTY_CACHE_DIR`, else the platform cache directory + `/rusty`.
pub fn cache_dir() -> Result<PathBuf> {
    if let Ok(dir) = std::env::var("RUSTY_CACHE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    };
    base.map(|b| b.join("rusty"))
        .ok_or_else(|| "[RUSTY-E031] no cache directory: set RUSTY_CACHE_DIR".to_string())
}

pub(crate) fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// What `rusty doctor` finds about the Tailwind binary, without downloading anything.
#[derive(Debug, PartialEq, Eq)]
pub enum BinaryStatus {
    /// `RUSTY_TAILWIND_BIN` is set (no checksum); `bool`: the file exists.
    Override(PathBuf, bool),
    /// Cached and the checksum matches.
    Verified(PathBuf),
    /// Not downloaded yet: the next `rusty dev` or `rusty build` downloads it.
    Missing(PathBuf),
    /// Cached but the checksum does not match: (path, expected, actual).
    BadChecksum(PathBuf, String, String),
}

/// Inspects the Tailwind binary: read-only (never downloads or deletes).
pub fn inspect() -> Result<BinaryStatus> {
    if let Ok(bin) = std::env::var("RUSTY_TAILWIND_BIN") {
        let bin = PathBuf::from(bin);
        let exists = bin.is_file();
        return Ok(BinaryStatus::Override(bin, exists));
    }
    let asset = asset_name()?;
    let expected = CHECKSUMS
        .iter()
        .find(|(n, _)| *n == asset)
        .map(|(_, s)| *s)
        .expect("checksum for every supported asset");
    let bin = cache_dir()?
        .join("tailwindcss")
        .join(format!("v{VERSION}"))
        .join(asset);
    if !bin.is_file() {
        return Ok(BinaryStatus::Missing(bin));
    }
    let actual = sha256_file(&bin).unwrap_or_default();
    if actual == expected {
        Ok(BinaryStatus::Verified(bin))
    } else {
        Ok(BinaryStatus::BadChecksum(bin, expected.to_string(), actual))
    }
}

/// Returns the Tailwind binary, downloading and verifying it on first use.
///
/// `RUSTY_TAILWIND_BIN` overrides it (no download, no checksum).
pub fn ensure() -> Result<PathBuf> {
    if let Ok(bin) = std::env::var("RUSTY_TAILWIND_BIN") {
        return Ok(PathBuf::from(bin));
    }
    let asset = asset_name()?;
    let expected = CHECKSUMS
        .iter()
        .find(|(n, _)| *n == asset)
        .map(|(_, s)| *s)
        .expect("checksum for every supported asset");
    let dir = cache_dir()?.join("tailwindcss").join(format!("v{VERSION}"));
    let bin = dir.join(asset);
    if bin.is_file() {
        match sha256_file(&bin) {
            Ok(sum) if sum == expected => return Ok(bin),
            _ => {
                eprintln!("rusty: cached Tailwind failed its checksum; downloading it again");
                let _ = std::fs::remove_file(&bin);
            }
        }
    }

    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("[RUSTY-E031] create {}: {e}", dir.display()))?;
    let url =
        format!("https://github.com/tailwindlabs/tailwindcss/releases/download/v{VERSION}/{asset}");
    eprintln!(
        "rusty: downloading Tailwind CSS v{VERSION} ({asset}) into {}",
        dir.display()
    );
    let tmp = dir.join(format!("{asset}.download-{}", std::process::id()));
    let download = || -> std::result::Result<(), String> {
        let mut resp = ureq::get(&url).call().map_err(|e| e.to_string())?;
        let mut reader = resp.body_mut().as_reader();
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())
    };
    if let Err(e) = download() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "[RUSTY-E032] could not download Tailwind from {url}: {e}. Check the network, or set RUSTY_TAILWIND_BIN"
        ));
    }
    let sum = sha256_file(&tmp).map_err(|e| e.to_string())?;
    if sum != expected {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "[RUSTY-E033] Tailwind download failed its checksum: expected {expected}, got {sum}"
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &bin).map_err(|e| e.to_string())?;
    Ok(bin)
}

fn command(bin: &Path, root: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.current_dir(root)
        .args(["--input", INPUT, "--output", OUTPUT]);
    cmd
}

/// One build of `.rusty/globals.css`.
pub fn build(root: &Path, minify: bool) -> Result<()> {
    if !root.join(INPUT).is_file() {
        return Ok(());
    }
    let bin = ensure()?;
    let mut cmd = command(&bin, root);
    if minify {
        cmd.arg("--minify");
    }
    let out = cmd
        .output()
        .map_err(|e| format!("[RUSTY-E034] cannot run {}: {e}", bin.display()))?;
    if !out.status.success() {
        return Err(format!(
            "[RUSTY-E035] Tailwind failed on {INPUT}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Starts `tailwindcss --watch`. Its stdin stays open (Tailwind stops watching when stdin closes).
pub fn watch(root: &Path) -> Result<Option<Child>> {
    if !root.join(INPUT).is_file() {
        return Ok(None);
    }
    let bin = ensure()?;
    let child = command(&bin, root)
        .arg("--watch")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("[RUSTY-E034] cannot run {}: {e}", bin.display()))?;
    Ok(Some(child))
}
