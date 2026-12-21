//! esbuild: one pinned version, downloaded once into the per-user cache and verified
//! against its SHA-256 checksum before it ever runs, like Tailwind. No Node.js needed to
//! bundle.
//!
//! esbuild publishes its binaries as npm packages (`@esbuild/<platform>`); the pinned
//! checksums are the SHA-256 of those registry tarballs (whose SHA-512 matches the
//! registry's `dist.integrity`). The binary is unpacked from the verified tarball.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{tailwind, Result};

/// The pinned esbuild release.
pub const VERSION: &str = "0.28.2";

/// SHA-256 of each `@esbuild/<platform>-<VERSION>.tgz` on registry.npmjs.org.
const CHECKSUMS: &[(&str, &str)] = &[
    (
        "darwin-arm64",
        "1980cde09749094452b20d36ff267585ccb3f72749c7bc97291cd9996ccf5a2a",
    ),
    (
        "darwin-x64",
        "abb6a7a895aaf2cc0df36fecc3bf0042479ffec51a643a056d54e9109f27db55",
    ),
    (
        "linux-arm64",
        "a96dbfa41d3ef5dbd1ef22b1c10d5187be9267e86093a870f06402a7ec931596",
    ),
    (
        "linux-x64",
        "9573bb2233aab0f9ea7647d5cca9726113cc1768de61d66b17267f4db84488f6",
    ),
    (
        "win32-arm64",
        "b3cffeaa165134f7da679c8619266953afd5f41641a254615a57e757f67c7336",
    ),
    (
        "win32-x64",
        "7286c3611b6f1f4c4d9ec90adcbc478407ff0d28ead96567f361d53e67613e19",
    ),
];

/// The pinned SHA-256 of a platform's tarball (`linux-x64`, ...). The generated Dockerfile
/// checks the tarball it downloads against these.
pub fn checksum(platform: &str) -> Option<&'static str> {
    CHECKSUMS
        .iter()
        .find(|(p, _)| *p == platform)
        .map(|(_, s)| *s)
}

fn platform() -> Result<&'static str> {
    let name = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        (os, arch) => {
            return Err(format!(
                "[RUSTY-E102] no prebuilt esbuild for {os}/{arch}; set RUSTY_ESBUILD_BIN to an esbuild {VERSION} binary"
            ))
        }
    };
    Ok(name)
}

/// `bin/esbuild` in the tarball, or `esbuild.exe` on Windows.
fn member() -> (&'static str, &'static str) {
    if cfg!(windows) {
        ("package/esbuild.exe", "esbuild.exe")
    } else {
        ("package/bin/esbuild", "esbuild")
    }
}

fn cached_bin() -> Result<PathBuf> {
    Ok(tailwind::cache_dir()?
        .join("esbuild")
        .join(format!("v{VERSION}"))
        .join(member().1))
}

/// The checksum of the tarball the cached binary came from, stored next to it.
fn stamp(bin: &Path) -> PathBuf {
    bin.with_extension("sha256")
}

/// What `rusty doctor` finds about the esbuild binary, without downloading anything.
pub use tailwind::BinaryStatus;

/// Inspects the esbuild binary: read-only (never downloads or deletes).
///
/// The cached binary is trusted when the checksum recorded at download time (of the
/// verified tarball) matches the pin and the binary is still the one unpacked then.
pub fn inspect() -> Result<BinaryStatus> {
    if let Ok(bin) = std::env::var("RUSTY_ESBUILD_BIN") {
        let bin = PathBuf::from(bin);
        let exists = bin.is_file();
        return Ok(BinaryStatus::Override(bin, exists));
    }
    let expected = checksum(platform()?).expect("checksum for every supported platform");
    let bin = cached_bin()?;
    if !bin.is_file() {
        return Ok(BinaryStatus::Missing(bin));
    }
    match verified(&bin, expected) {
        Ok(()) => Ok(BinaryStatus::Verified(bin)),
        Err(actual) => Ok(BinaryStatus::BadChecksum(bin, expected.to_string(), actual)),
    }
}

/// The stamp holds `<tarball sha256> <binary sha256>`; both must hold.
fn verified(bin: &Path, expected: &str) -> std::result::Result<(), String> {
    let text = std::fs::read_to_string(stamp(bin)).unwrap_or_default();
    let mut parts = text.split_whitespace();
    let (tarball, binary) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let actual = tailwind::sha256_file(bin).unwrap_or_default();
    if tarball == expected && binary == actual {
        Ok(())
    } else {
        Err(if tarball == expected {
            actual
        } else {
            tarball.to_string()
        })
    }
}

/// Returns the esbuild binary, downloading and verifying it on first use.
///
/// `RUSTY_ESBUILD_BIN` overrides it (no download, no checksum).
pub fn ensure() -> Result<PathBuf> {
    if let Ok(bin) = std::env::var("RUSTY_ESBUILD_BIN") {
        return Ok(PathBuf::from(bin));
    }
    let platform = platform()?;
    let expected = checksum(platform).expect("checksum for every supported platform");
    let bin = cached_bin()?;
    if bin.is_file() {
        if verified(&bin, expected).is_ok() {
            return Ok(bin);
        }
        eprintln!("rusty: cached esbuild failed its checksum; downloading it again");
        let _ = std::fs::remove_file(&bin);
    }
    let dir = bin.parent().expect("cache path has a parent").to_path_buf();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("[RUSTY-E031] create {}: {e}", dir.display()))?;
    let url = format!("https://registry.npmjs.org/@esbuild/{platform}/-/{platform}-{VERSION}.tgz");
    eprintln!(
        "rusty: downloading esbuild {VERSION} ({platform}) into {}",
        dir.display()
    );
    let tarball = dir.join(format!("{platform}.tgz.download-{}", std::process::id()));
    let download = || -> std::result::Result<(), String> {
        let mut resp = ureq::get(&url).call().map_err(|e| e.to_string())?;
        let mut reader = resp.body_mut().as_reader();
        let mut file = std::fs::File::create(&tarball).map_err(|e| e.to_string())?;
        std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())
    };
    if let Err(e) = download() {
        let _ = std::fs::remove_file(&tarball);
        return Err(format!(
            "[RUSTY-E103] could not download esbuild from {url}: {e}. Check the network, or set RUSTY_ESBUILD_BIN"
        ));
    }
    // Verified before anything is unpacked or run.
    let sum = tailwind::sha256_file(&tarball).map_err(|e| e.to_string())?;
    if sum != expected {
        let _ = std::fs::remove_file(&tarball);
        return Err(format!(
            "[RUSTY-E104] esbuild download failed its checksum: expected {expected}, got {sum}"
        ));
    }
    let unpack = dir.join(format!("unpack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&unpack);
    std::fs::create_dir_all(&unpack).map_err(|e| e.to_string())?;
    let (inner, _) = member();
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&tarball)
        .arg("-C")
        .arg(&unpack)
        .arg(inner)
        .status();
    let _ = std::fs::remove_file(&tarball);
    if !status.is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_dir_all(&unpack);
        return Err(format!(
            "[RUSTY-E103] could not unpack esbuild with `tar` into {}",
            dir.display()
        ));
    }
    let unpacked = unpack.join(inner);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&unpacked, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let bin_sum = tailwind::sha256_file(&unpacked).map_err(|e| e.to_string())?;
    std::fs::rename(&unpacked, &bin).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&unpack);
    std::fs::write(stamp(&bin), format!("{sum} {bin_sum}\n")).map_err(|e| e.to_string())?;
    Ok(bin)
}
