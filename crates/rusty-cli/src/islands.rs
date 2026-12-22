//! Islands: compiles `src/islands.rs` (or `src/islands/mod.rs`) to WebAssembly.
//!
//! 1. Writes a hidden `cdylib` crate in `.rusty/islands-crate/` whose `lib.rs` is
//!    `#[path = "<project>/src/islands.rs"] mod islands;`, depending on the project's own
//!    `rusty` with `default-features = false, features = ["hydrate"]`.
//! 2. `cargo build --lib --target wasm32-unknown-unknown` (target dir: the project's `target/`).
//! 3. Runs the pinned wasm-bindgen CLI (`--target web`), downloaded once into the per-user
//!    cache and verified against its SHA-256 checksum, like Tailwind.
//! 4. `rusty build` only: `wasm-opt -Oz` when it is on `PATH` (or `RUSTY_WASM_OPT_BIN`).
//! 5. Writes content-hashed `rusty_islands-<hash>.js` / `.wasm` to `.rusty/islands/` with
//!    `manifest.json`; the server serves them at `/_rusty/islands/`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::{project, tailwind};

/// The wasm-bindgen CLI release. Must equal the `wasm-bindgen = "=…"` pin in `crates/rusty/Cargo.toml`.
pub const WASM_BINDGEN_VERSION: &str = "0.2.130";

/// SHA-256 of each release asset, from the release's `*.tar.gz.sha256sum` files.
const CHECKSUMS: &[(&str, &str)] = &[
    (
        "aarch64-apple-darwin",
        "b90ddb9357f584b1af897d58ad77e4cce2b48fc17e2a967bc249a87f72809444",
    ),
    (
        "aarch64-unknown-linux-gnu",
        "cc8dd8e90aa9111758168d30c63a14b7f0276997d9d60d3e160a1fb5e7d3b919",
    ),
    (
        "aarch64-unknown-linux-musl",
        "99ffc93ce80081b91632e2b539b782821a8f3439ab0fddc645287462b2f55d3d",
    ),
    (
        "x86_64-apple-darwin",
        "eb209c115b7cb95832423c1aa3f4d06d6c53f63ef74fc4b6fb79ef0b2eea5f10",
    ),
    (
        "x86_64-pc-windows-msvc",
        "844d23f1b56097549b936dd2e0d561fadebc1e8c9e985d5068b6b919654104ad",
    ),
    (
        "x86_64-unknown-linux-musl",
        "9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f",
    ),
];

/// The browser target.
pub const TARGET: &str = "wasm32-unknown-unknown";
/// Where the hashed assets go, relative to the project root.
pub const ASSETS_DIR: &str = ".rusty/islands";
const CRATE_DIR: &str = ".rusty/islands-crate";
const STAGING_DIR: &str = ".rusty/islands-staging";
const PREFIX: &str = "rusty_islands";

/// Why the islands build failed.
pub enum Error {
    /// The toolchain is not ready (no wasm32 target, no wasm-bindgen): islands stay static HTML.
    Setup(String),
    /// The island code does not compile, or a build step failed.
    Build(String),
}

/// The result of an islands build.
pub struct Assets {
    /// File name of the JavaScript glue in [`ASSETS_DIR`].
    pub js: String,
    /// File name of the WASM module in [`ASSETS_DIR`].
    pub wasm: String,
    /// Size of the WASM module in bytes.
    pub wasm_bytes: u64,
    /// Whether wasm-opt ran.
    pub optimized: bool,
}

impl Assets {
    /// The `RUSTY_ISLANDS` value for `rusty-build`.
    pub fn env(&self) -> String {
        format!("{} {}", self.js, self.wasm)
    }
}

/// `src/islands.rs` or `src/islands/mod.rs`, if the project has islands.
pub fn source(root: &Path) -> Option<PathBuf> {
    [root.join("src/islands.rs"), root.join("src/islands/mod.rs")]
        .into_iter()
        .find(|p| p.is_file())
}

fn profile(release: bool) -> &'static str {
    if release {
        "release"
    } else {
        "dev"
    }
}

/// Builds the islands of the project at `root`. `Ok(None)` when it has none.
pub fn build(root: &Path, release: bool) -> Result<Option<Assets>, Error> {
    let assets_dir = root.join(ASSETS_DIR);
    let Some(source) = source(root) else {
        // Islands were removed: forget the old assets so no page loads them.
        let _ = std::fs::remove_dir_all(&assets_dir);
        return Ok(None);
    };
    check_target(root)?;
    let (rusty_dep, edition) = rusty_dependency(root)?;
    let crate_dir = root.join(CRATE_DIR);
    write_crate(&crate_dir, &source, &rusty_dep, &edition)?;
    seed_lockfile(root, &crate_dir);

    let mut cmd = project::cargo_command();
    cmd.current_dir(&crate_dir)
        .env("CARGO_TARGET_DIR", root.join("target"));
    let out =
        project::cargo_build_with(cmd, root, release, "cdylib", &["--lib", "--target", TARGET])
            .map_err(Error::Build)?;
    let Some(wasm_in) = out.binary else {
        return Err(Error::Build(out.errors));
    };

    // Unchanged WASM: keep the assets from the last build of this profile.
    let input_hash = sha256_hex(&read(&wasm_in)?);
    let record = assets_dir.join(format!("manifest.{}.json", profile(release)));
    let wasm_opt_bin = if release { find_wasm_opt() } else { None };
    if let Some(assets) = previous(&assets_dir, &record, &input_hash)
        .filter(|a| a.optimized || wasm_opt_bin.is_none())
    {
        write_manifest(&assets_dir, &record, &assets, &input_hash, release)?;
        return Ok(Some(assets));
    }

    let bindgen = wasm_bindgen().map_err(Error::Setup)?;
    let staging = root.join(STAGING_DIR);
    let _ = std::fs::remove_dir_all(&staging);
    let output = Command::new(&bindgen)
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            PREFIX,
            "--out-dir",
        ])
        .arg(&staging)
        .arg(&wasm_in)
        .output()
        .map_err(|e| {
            Error::Setup(format!(
                "[RUSTY-E055] cannot run {}: {e}",
                bindgen.display()
            ))
        })?;
    if !output.status.success() {
        return Err(Error::Build(format!(
            "[RUSTY-E055] wasm-bindgen failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let js_staged = staging.join(format!("{PREFIX}.js"));
    let wasm_staged = staging.join(format!("{PREFIX}_bg.wasm"));
    let optimized = wasm_opt_bin.is_some_and(|bin| wasm_opt(&bin, &wasm_staged));

    let js_bytes = read(&js_staged)?;
    let wasm_bytes = read(&wasm_staged)?;
    let assets = Assets {
        js: format!("{PREFIX}-{}.js", &sha256_hex(&js_bytes)[..12]),
        wasm: format!("{PREFIX}-{}.wasm", &sha256_hex(&wasm_bytes)[..12]),
        wasm_bytes: wasm_bytes.len() as u64,
        optimized,
    };
    std::fs::create_dir_all(&assets_dir).map_err(|e| write_err(&assets_dir, e))?;
    for (name, bytes) in [(&assets.js, &js_bytes), (&assets.wasm, &wasm_bytes)] {
        let path = assets_dir.join(name);
        std::fs::write(&path, bytes).map_err(|e| write_err(&path, e))?;
    }
    let _ = std::fs::remove_dir_all(&staging);
    write_manifest(&assets_dir, &record, &assets, &input_hash, release)?;
    prune(&assets_dir);
    Ok(Some(assets))
}

/// Whether no source of the last `rusty dev` islands build was written since `built`, so
/// building again would give the same files. The sources are the ones cargo recorded beside
/// the WASM (the framework's too, when it is a path dependency). True without islands.
pub fn unchanged_since(root: &Path, built: std::time::SystemTime) -> bool {
    if source(root).is_none() {
        return true;
    }
    let dep_info = root
        .join("target")
        .join(TARGET)
        .join("debug/rusty_islands.d");
    let Ok(text) = std::fs::read_to_string(dep_info) else {
        return false;
    };
    let sources = dep_info_sources(&text);
    !sources.is_empty()
        && sources.iter().all(|file| {
            std::fs::metadata(file)
                .and_then(|m| m.modified())
                .is_ok_and(|modified| modified < built)
        })
}

/// The files after `<output>:` in cargo's dep-info (`\\ ` is a space in a path).
fn dep_info_sources(text: &str) -> Vec<PathBuf> {
    let Some((_, files)) = text.lines().next().and_then(|l| l.split_once(": ")) else {
        return Vec::new();
    };
    files
        .replace("\\ ", "\0")
        .split(' ')
        .filter(|f| !f.is_empty())
        .map(|f| PathBuf::from(f.replace('\0', " ")))
        .collect()
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    std::fs::read(path)
        .map_err(|e| Error::Build(format!("[RUSTY-E057] cannot read {}: {e}", path.display())))
}

fn write_err(path: &Path, e: std::io::Error) -> Error {
    Error::Build(format!("[RUSTY-E057] cannot write {}: {e}", path.display()))
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The assets recorded for this profile, if they were built from the same WASM and still exist.
fn previous(dir: &Path, record: &Path, input_hash: &str) -> Option<Assets> {
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(record).ok()?).ok()?;
    if json["source_sha256"].as_str()? != input_hash {
        return None;
    }
    let js = json["js"].as_str()?.to_string();
    let wasm = json["wasm"].as_str()?.to_string();
    if !dir.join(&js).is_file() || !dir.join(&wasm).is_file() {
        return None;
    }
    Some(Assets {
        js,
        wasm,
        wasm_bytes: json["wasm_bytes"].as_u64()?,
        optimized: json["wasm_opt"].as_bool()?,
    })
}

/// Writes `manifest.<profile>.json` and `manifest.json` (the latest build, read by
/// `rusty-build` when cargo runs without `rusty` and by other runtimes' adapters).
fn write_manifest(
    dir: &Path,
    record: &Path,
    assets: &Assets,
    input_hash: &str,
    release: bool,
) -> Result<(), Error> {
    let json = serde_json::json!({
        "js": assets.js,
        "wasm": assets.wasm,
        "url_prefix": "/_rusty/islands/",
        "wasm_bytes": assets.wasm_bytes,
        "wasm_opt": assets.optimized,
        "profile": profile(release),
        "wasm_bindgen": WASM_BINDGEN_VERSION,
        "source_sha256": input_hash,
    });
    let text = serde_json::to_string_pretty(&json).unwrap_or_default();
    for path in [record.to_path_buf(), dir.join("manifest.json")] {
        std::fs::write(&path, &text).map_err(|e| write_err(&path, e))?;
    }
    Ok(())
}

/// Deletes hashed assets that neither the dev nor the release manifest names, so the
/// binaries from `rusty build` and `rusty dev` both keep working.
fn prune(dir: &Path) {
    let mut keep = Vec::new();
    for p in ["dev", "release"] {
        let path = dir.join(format!("manifest.{p}.json"));
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                for k in ["js", "wasm"] {
                    if let Some(name) = json[k].as_str() {
                        keep.push(name.to_string());
                    }
                }
            }
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&format!("{PREFIX}-")) && !keep.contains(&name) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Fails with a fix when the wasm32 standard library is not installed.
fn check_target(root: &Path) -> Result<(), Error> {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let out = Command::new(&rustc)
        .current_dir(root)
        .args(["--print", "target-libdir", "--target", TARGET])
        .output()
        .map_err(|e| Error::Setup(format!("[RUSTY-E051] cannot run {rustc}: {e}")))?;
    let libdir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let installed =
        out.status.success() && std::fs::read_dir(&libdir).is_ok_and(|mut d| d.next().is_some());
    if installed {
        Ok(())
    } else {
        Err(Error::Setup(format!(
            "[RUSTY-E051] the {TARGET} target is not installed, so islands cannot be compiled \
             for the browser. Run `rustup target add {TARGET}`"
        )))
    }
}

/// The `rusty = …` dependency line for the islands crate, from the project's own
/// dependency (path, git or version), plus the project's edition.
fn rusty_dependency(root: &Path) -> Result<(String, String), Error> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(&cargo)
        .current_dir(root)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|e| Error::Setup(format!("[RUSTY-E052] cannot run cargo metadata: {e}")))?;
    if !out.status.success() {
        return Err(Error::Build(format!(
            "[RUSTY-E052] cargo metadata failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| Error::Build(format!("[RUSTY-E052] cargo metadata: {e}")))?;
    let manifest = root.join("Cargo.toml");
    let packages = meta["packages"].as_array().cloned().unwrap_or_default();
    let package = packages
        .iter()
        .find(|p| {
            p["manifest_path"]
                .as_str()
                .is_some_and(|m| Path::new(m) == manifest)
        })
        .or_else(|| packages.first())
        .ok_or_else(|| Error::Build("[RUSTY-E052] cargo metadata listed no package".into()))?;
    let edition = package["edition"].as_str().unwrap_or("2021").to_string();
    let dep = package["dependencies"]
        .as_array()
        .and_then(|deps| {
            deps.iter()
                .find(|d| d["name"] == "rusty" && d["kind"].is_null())
        })
        .ok_or_else(|| {
            Error::Build(
                "[RUSTY-E052] Cargo.toml has no `rusty` dependency, which islands need".into(),
            )
        })?;
    let toml_str = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let features = "default-features = false, features = [\"hydrate\"]";
    let line = if let Some(path) = dep["path"].as_str() {
        format!("rusty = {{ path = {}, {features} }}", toml_str(path))
    } else if let Some(git) = dep["source"].as_str().and_then(|s| s.strip_prefix("git+")) {
        let git = git.split('#').next().unwrap_or(git);
        let (url, query) = git.split_once('?').unwrap_or((git, ""));
        let mut extra = String::new();
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            if let Some((k, v)) = pair.split_once('=') {
                if matches!(k, "branch" | "tag" | "rev") {
                    extra.push_str(&format!(", {k} = {}", toml_str(v)));
                }
            }
        }
        format!("rusty = {{ git = {}{extra}, {features} }}", toml_str(url))
    } else {
        let req = dep["req"].as_str().unwrap_or("*");
        format!("rusty = {{ version = {}, {features} }}", toml_str(req))
    };
    Ok((line, edition))
}

/// Writes the islands crate (only files whose content changed, so cargo stays incremental).
fn write_crate(dir: &Path, source: &Path, rusty_dep: &str, edition: &str) -> Result<(), Error> {
    let cargo_toml = format!(
        "# @generated by `rusty`: the browser build of src/islands.rs. Do not edit.\n\
         [package]\nname = \"rusty_islands\"\nversion = \"0.0.0\"\nedition = \"{edition}\"\npublish = false\n\n\
         [lib]\ncrate-type = [\"cdylib\"]\npath = \"lib.rs\"\n\n\
         [dependencies]\n{rusty_dep}\n\n\
         # Not part of the app's workspace.\n[workspace]\n\n\
         [profile.release]\nopt-level = \"z\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\n"
    );
    // `mod islands;` inside a module rooted at the app's `src/` directory, so the file (and its
    // `mod child;` submodules) resolve exactly as in the server build: `src/islands.rs` or
    // `src/islands/mod.rs`, with children in `src/islands/`.
    let parent = source.parent().unwrap_or(Path::new("src"));
    let src_dir = if source.ends_with("islands/mod.rs") {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    let src_dir = src_dir
        .canonicalize()
        .unwrap_or_else(|_| src_dir.to_path_buf());
    let lib_rs = format!(
        "//! @generated by `rusty`: compiles src/islands.rs for the browser. Do not edit.\n\
         #![allow(dead_code, unused_imports)]\n\n\
         #[path = {:?}]\nmod __src {{\n    pub mod islands;\n}}\npub use __src::islands;\n",
        src_dir.to_string_lossy()
    );
    std::fs::create_dir_all(dir).map_err(|e| write_err(dir, e))?;
    for (name, content) in [("Cargo.toml", cargo_toml), ("lib.rs", lib_rs)] {
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
            std::fs::write(&path, content).map_err(|e| write_err(&path, e))?;
        }
    }
    Ok(())
}

/// Starts the islands crate from the app's `Cargo.lock`, so the browser build uses the same
/// `rusty` (version or git revision) and shared dependencies as the server. Only when the
/// app's lock changed, so cargo keeps its own resolution of the browser-only crates otherwise.
fn seed_lockfile(root: &Path, crate_dir: &Path) {
    let Ok(lock) = std::fs::read(root.join("Cargo.lock")) else {
        return;
    };
    let stamp = crate_dir.join("app-lock.sha256");
    let hash = sha256_hex(&lock);
    let lock_exists = crate_dir.join("Cargo.lock").is_file();
    if lock_exists && std::fs::read_to_string(&stamp).ok().as_deref() == Some(hash.as_str()) {
        return;
    }
    if std::fs::write(crate_dir.join("Cargo.lock"), &lock).is_ok() {
        let _ = std::fs::write(stamp, hash);
    }
}

/// `RUSTY_WASM_OPT_BIN`, or `wasm-opt` on `PATH`, if it runs.
fn find_wasm_opt() -> Option<String> {
    let bin = std::env::var("RUSTY_WASM_OPT_BIN").unwrap_or_else(|_| "wasm-opt".into());
    let runs = Command::new(&bin)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    runs.then_some(bin)
}

/// Runs `wasm-opt -Oz` in place. Returns whether it succeeded.
fn wasm_opt(bin: &str, wasm: &Path) -> bool {
    let out_path = wasm.with_extension("opt.wasm");
    let result = Command::new(bin)
        .arg("-Oz")
        .args([
            "--enable-bulk-memory",
            "--enable-nontrapping-float-to-int",
            "--enable-sign-ext",
            "--enable-mutable-globals",
            "--enable-reference-types",
            "--enable-multivalue",
        ])
        .arg(wasm)
        .arg("-o")
        .arg(&out_path)
        .output();
    match result {
        Ok(out) if out.status.success() => std::fs::rename(&out_path, wasm).is_ok(),
        Ok(out) => {
            eprintln!(
                "rusty: warning: wasm-opt failed; shipping the unoptimized WASM:\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
            false
        }
        Err(e) => {
            eprintln!("rusty: warning: cannot run {bin}: {e}; shipping the unoptimized WASM");
            false
        }
    }
}

fn platform() -> Result<&'static str, String> {
    let name = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-musl",
        ("linux", "aarch64") if cfg!(target_env = "musl") => "aarch64-unknown-linux-musl",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        (os, arch) => {
            return Err(format!(
                "[RUSTY-E053] no prebuilt wasm-bindgen for {os}/{arch}: run \
                 `cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSION}` or set RUSTY_WASM_BINDGEN_BIN"
            ))
        }
    };
    Ok(name)
}

/// The wasm-bindgen CLI: `RUSTY_WASM_BINDGEN_BIN`, a `wasm-bindgen` of the pinned version
/// on `PATH`, or the pinned release downloaded into the cache.
pub fn wasm_bindgen() -> Result<PathBuf, String> {
    if let Ok(bin) = std::env::var("RUSTY_WASM_BINDGEN_BIN") {
        return Ok(PathBuf::from(bin));
    }
    let on_path = Command::new("wasm-bindgen").arg("--version").output();
    if let Ok(out) = on_path {
        if String::from_utf8_lossy(&out.stdout).trim()
            == format!("wasm-bindgen {WASM_BINDGEN_VERSION}")
        {
            return Ok(PathBuf::from("wasm-bindgen"));
        }
    }
    let platform = platform()?;
    let exe = if cfg!(windows) {
        "wasm-bindgen.exe"
    } else {
        "wasm-bindgen"
    };
    let dir = tailwind::cache_dir()?
        .join("wasm-bindgen")
        .join(format!("v{WASM_BINDGEN_VERSION}"));
    let bin = dir.join(exe);
    if bin.is_file() {
        return Ok(bin);
    }
    let expected = CHECKSUMS
        .iter()
        .find(|(p, _)| *p == platform)
        .map(|(_, s)| *s)
        .expect("checksum for every supported platform");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("[RUSTY-E053] create {}: {e}", dir.display()))?;
    let name = format!("wasm-bindgen-{WASM_BINDGEN_VERSION}-{platform}");
    let url = format!(
        "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/{WASM_BINDGEN_VERSION}/{name}.tar.gz"
    );
    eprintln!(
        "rusty: downloading wasm-bindgen {WASM_BINDGEN_VERSION} ({platform}) into {}",
        dir.display()
    );
    let tarball = dir.join(format!("{name}.tar.gz.download-{}", std::process::id()));
    let download = || -> Result<(), String> {
        let mut resp = ureq::get(&url).call().map_err(|e| e.to_string())?;
        let mut reader = resp.body_mut().as_reader();
        let mut file = std::fs::File::create(&tarball).map_err(|e| e.to_string())?;
        std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())
    };
    if let Err(e) = download() {
        let _ = std::fs::remove_file(&tarball);
        return Err(format!(
            "[RUSTY-E053] could not download wasm-bindgen from {url}: {e}. Check the network, or set RUSTY_WASM_BINDGEN_BIN"
        ));
    }
    let sum = tailwind::sha256_file(&tarball).map_err(|e| e.to_string())?;
    if sum != expected {
        let _ = std::fs::remove_file(&tarball);
        return Err(format!(
            "[RUSTY-E054] wasm-bindgen download failed its checksum: expected {expected}, got {sum}"
        ));
    }
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&tarball)
        .arg("-C")
        .arg(&dir)
        .status();
    let _ = std::fs::remove_file(&tarball);
    if !status.is_ok_and(|s| s.success()) {
        return Err(format!(
            "[RUSTY-E053] could not unpack wasm-bindgen with `tar` into {}",
            dir.display()
        ));
    }
    std::fs::rename(dir.join(&name).join(exe), &bin).map_err(|e| {
        format!(
            "[RUSTY-E053] unexpected wasm-bindgen archive layout in {}: {e}",
            dir.display()
        )
    })?;
    let _ = std::fs::remove_dir_all(dir.join(&name));
    Ok(bin)
}
