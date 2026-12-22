//! Embeds `templates/<name>/**` into the binary as `TEMPLATES`, the prebuilt Worker bundles
//! `bundles/<name>/**` as `BUNDLES`, and (built from a checkout) hashes of the framework's
//! manifests and sources, which say when a bundle has to be made again (see `bundles.rs`).
//! Also bakes in the commit being built (`RUSTY_COMMIT`, see `release.rs`).

use std::fmt::Write;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n == ".rusty")
            {
                continue;
            }
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// FNV-1a over the paths and contents (CRLF read as LF); empty when a file is missing, as in
/// a CLI installed from a registry.
fn hash(base: &Path, files: &[PathBuf]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |bytes: &[u8]| {
        for b in bytes {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for file in files {
        let Ok(bytes) = std::fs::read(file) else {
            return String::new();
        };
        let rel = file.strip_prefix(base).unwrap_or(file).to_string_lossy();
        add(rel.replace('\\', "/").as_bytes());
        add(&[0]);
        let lf: Vec<u8> = bytes.into_iter().filter(|b| *b != b'\r').collect();
        add(&lf);
        add(&[0]);
    }
    format!("{h:016x}")
}

/// The commit of the checkout in `workspace`; empty when git does not say (a source archive), or
/// when the repository around it is not Rusty's own.
fn commit(workspace: &Path) -> String {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(workspace)
            // A git hook's variables name another repository.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .ok()
            .filter(|out| out.status.success())?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let top =
        git(&["rev-parse", "--show-toplevel"]).and_then(|t| Path::new(&t).canonicalize().ok());
    if top.is_none() || top != workspace.canonicalize().ok() {
        return String::new();
    }
    // What changes when HEAD moves: a checkout, a commit on the branch.
    let branch = git(&["symbolic-ref", "-q", "HEAD"]);
    for name in ["HEAD", "logs/HEAD"].into_iter().chain(branch.as_deref()) {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            let path = workspace.join(path);
            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    git(&["rev-parse", "HEAD"]).unwrap_or_default()
}

fn main() {
    let cli = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut code = embed(&cli.join("templates"), "TEMPLATES");
    code.push_str(&embed(&cli.join("bundles"), "BUNDLES"));

    let workspace = cli.join("../..");
    let crates = ["rusty", "rusty-build", "rusty-macros"].map(|c| workspace.join("crates").join(c));
    let commit = commit(&workspace);
    println!("cargo:rustc-env=RUSTY_COMMIT={commit}");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let long = match commit.get(..7) {
        Some(short) => format!("{version} ({short})"),
        None => version,
    };
    println!("cargo:rustc-env=RUSTY_LONG_VERSION={long}");
    let mut manifests = vec![workspace.join("Cargo.toml")];
    manifests.extend(crates.iter().map(|c| c.join("Cargo.toml")));
    let mut sources = Vec::new();
    for dir in crates.iter().map(|c| c.join("src")).filter(|d| d.is_dir()) {
        println!("cargo:rerun-if-changed={}", dir.display());
        walk(&dir, &mut sources);
    }
    for file in &manifests {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    let _ = writeln!(
        code,
        "pub const MANIFESTS_HASH: &str = {:?};\npub const FRAMEWORK_HASH: &str = {:?};",
        hash(&workspace, &manifests),
        hash(&workspace, &sources)
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("templates.rs");
    std::fs::write(out, code).unwrap();
}

/// `pub static <constant>`: every directory of `root` with its files.
fn embed(root: &Path, constant: &str) -> String {
    println!("cargo:rerun-if-changed={}", root.display());
    let mut code = format!("/// (template, [(relative path, bytes)])\n#[allow(clippy::type_complexity)]\npub static {constant}: &[(&str, &[(&str, &[u8])])] = &[\n");
    let mut names: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    names.sort();
    for dir in names {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let mut files = Vec::new();
        walk(&dir, &mut files);
        let _ = writeln!(code, "    ({name:?}, &[");
        for file in files {
            let rel = file
                .strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let _ = writeln!(
                code,
                "        ({rel:?}, include_bytes!({:?})),",
                file.to_string_lossy()
            );
        }
        let _ = writeln!(code, "    ]),");
    }
    code.push_str("];\n");
    code
}
