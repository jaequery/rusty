//! The prebuilt Worker bundles `rusty new` ships, one per template, so a new project deploys on
//! Fredrin hosting from its first commit without compiling anything.
//!
//! `bundles/<template>/` in this crate holds `deploy/` as `rusty build --target workers` wrote
//! it for a project called [`NAME`], the `Cargo.lock` of that build, and `template.json`: what it
//! was built from. `rusty template-bundles` (hidden, for working on Rusty) rebuilds them, and
//! `--check` fails (`RUSTY-E178`) when a template, a dependency of the framework or the version
//! changed since.
//!
//! [`install`] gives a project its bundle and records the project's own source hash in it. That
//! is true for any name and any dependency line, because the name is in no file the Worker is
//! compiled from, only in `Cargo.toml`, `Cargo.lock`, `package.json` and the native `main.rs`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::new::{self, BUNDLES, FRAMEWORK_HASH, MANIFESTS_HASH, TEMPLATE_LIST};
use crate::release::Source;
use crate::workers::{self, BUNDLE, BUNDLE_MANIFEST};
use crate::Result;

/// The project the bundles are built in.
const NAME: &str = "rusty-app";
/// Beside each bundle: what it was built from.
const RECORD: &str = "template.json";
/// Not `Cargo.lock`: nothing should take the bundle's folder for a cargo project.
const LOCK: &str = "Cargo.lock.tmpl";

/// Everything a bundle is built from that is in the template: the rendered sources and npm
/// lockfile, with stand-in dependency lines.
fn template_hash(template: &str) -> Result<String> {
    let mut files = new::render(template, NAME, |features| {
        let line = |c: &str| format!("{c} = {{ features = {features:?} }}");
        (line("rusty"), line("rusty-build"), line("rusty"))
    })?;
    files.retain(|(rel, _)| workers::is_input(rel));
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    Ok(workers::hash_files(files))
}

/// Why the bundle recorded in `record` must be built again.
fn stale(template: &str, record: &Value) -> Result<Option<String>> {
    Ok(if record["rusty"] != env!("CARGO_PKG_VERSION") {
        Some(format!(
            "it was built by rusty {}, this is {}",
            record["rusty"].as_str().unwrap_or("?"),
            env!("CARGO_PKG_VERSION")
        ))
    } else if record["template"] != template_hash(template)?.as_str() {
        Some("the template changed since it was built".into())
    // Unknown (empty) in a CLI built outside a checkout.
    } else if !MANIFESTS_HASH.is_empty() && record["manifests"] != MANIFESTS_HASH {
        Some("the framework's dependencies (Cargo.toml) changed since it was built".into())
    } else {
        None
    })
}

/// Embedded files by relative path.
type Files = &'static [(&'static str, &'static [u8])];

fn embedded(template: &str) -> Result<(Files, Value)> {
    let files = BUNDLES
        .iter()
        .find(|(t, _)| *t == template)
        .map(|(_, files)| *files)
        .unwrap_or(&[]);
    let record = files
        .iter()
        .find(|(rel, _)| *rel == RECORD)
        .and_then(|(_, bytes)| serde_json::from_slice(bytes).ok())
        .ok_or_else(|| {
            format!("[RUSTY-E178] this `rusty` has no prebuilt bundle for `{template}`")
        })?;
    Ok((files, record))
}

/// Writes `deploy/` and `Cargo.lock` into a project just written to `dir`. Refuses a bundle
/// that does not match the template: it would be recorded as built from sources it was not.
pub fn install(dir: &Path, template: &str, name: &str, source: &Source) -> Result {
    let (files, record) = embedded(template)?;
    if let Some(why) = stale(template, &record)? {
        return Err(format!(
            "[RUSTY-E178] the prebuilt deploy/ of `{template}` is out of date: {why}"
        ));
    }
    let write = |rel: &str, bytes: &[u8]| -> Result {
        let path = dir.join(rel);
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, bytes))
            .map_err(|e| format!("write {}: {e}", path.display()))
    };
    let mut manifest = Value::Null;
    for (rel, bytes) in files {
        if *rel == LOCK {
            let text = String::from_utf8_lossy(bytes);
            write("Cargo.lock", rename_in_lock(&text, name).as_bytes())?;
        } else if rel.strip_prefix("deploy/") == Some(BUNDLE_MANIFEST) {
            manifest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        } else if rel.starts_with("deploy/") {
            write(rel, bytes)?;
        }
    }
    // Served at /AGENTS.md, and it names the project.
    let agents = std::fs::read(dir.join("AGENTS.md")).map_err(|e| e.to_string())?;
    write("deploy/assets/AGENTS.md", &agents)?;
    if matches!(source, Source::Git(_)) {
        complete_lock(dir);
    }
    manifest["source"] = workers::source_hash(dir).into();
    manifest["npm"] = workers::npm_hash(dir).into();
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    write(&format!("{BUNDLE}/{BUNDLE_MANIFEST}"), text.as_bytes())?;
    if !FRAMEWORK_HASH.is_empty() && record["framework"] != FRAMEWORK_HASH {
        println!("rusty: note: the prebuilt deploy/ comes from an earlier revision of Rusty's sources; `rusty build --target workers` makes one from this checkout");
    }
    Ok(())
}

/// Lets cargo record where the `rusty` crates come from (the shipped lock has them by path).
/// Fetches that repository; nothing is compiled.
fn complete_lock(dir: &Path) {
    let done = crate::project::cargo_command()
        .args(["update", "--workspace", "--quiet"])
        .current_dir(dir)
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !done {
        eprintln!("rusty: warning: cargo could not complete Cargo.lock (errors above: offline, or a commit that is not on GitHub? RUSTY_PATH=<checkout> uses a local one). The first build will, and the pre-commit hook then rebuilds deploy/");
    }
}

/// The lockfile of a project called [`NAME`] as cargo writes it for one called `name`: packages
/// are sorted by name and version, and a dependency on a package that shares its name with
/// another one is written with its version (and source, when that is the same too).
fn rename_in_lock(lock: &str, name: &str) -> String {
    const VERSION: &str = "0.1.0"; // the templates' [package] version
    let lock = lock.replace("\r\n", "\n");
    let mut parts = lock.split("\n[[package]]\n");
    let head = parts.next().unwrap_or_default().to_string();
    let mut packages: Vec<String> = parts.map(|p| p.trim_end().to_string()).collect();
    let field = |package: &str, key: &str| {
        package
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{key} = \""))?.strip_suffix('"'))
            .unwrap_or_default()
            .to_string()
    };
    // Registry crates called `name`: one of them is written as plain `name` where it is used.
    let namesakes: Vec<(String, String)> = packages
        .iter()
        .filter(|p| field(p, "name") == name)
        .map(|p| (field(p, "version"), field(p, "source")))
        .collect();
    if let [(version, source)] = namesakes.as_slice() {
        let full = if version == VERSION {
            format!(" \"{name} {version} ({source})\",")
        } else {
            format!(" \"{name} {version}\",")
        };
        let plain = format!(" \"{name}\",");
        for package in &mut packages {
            let lines: Vec<&str> = package
                .lines()
                .map(|l| if l == plain { full.as_str() } else { l })
                .collect();
            *package = lines.join("\n");
        }
    }
    let own = format!("name = \"{NAME}\"");
    for package in &mut packages {
        if package.lines().next() == Some(own.as_str()) {
            *package = package.replacen(&own, &format!("name = \"{name}\""), 1);
        }
    }
    packages.sort_by_cached_key(|p| {
        let version: Vec<u64> = field(p, "version")
            .split(['.', '-', '+'])
            .map(|n| n.parse().unwrap_or(0))
            .collect();
        (field(p, "name"), version)
    });
    let mut out = head;
    for package in packages {
        out.push_str("\n[[package]]\n");
        out.push_str(&package);
        out.push('\n');
    }
    out
}

/// `rusty template-bundles [--check] [template..]`, in a checkout of Rusty.
pub fn run(only: &[String], check: bool) -> Result {
    let cli = Path::new(env!("CARGO_MANIFEST_DIR"));
    if !cli.join("templates").is_dir() {
        return Err("[RUSTY-E178] `rusty template-bundles` needs a checkout of Rusty".into());
    }
    if let Some(unknown) = only
        .iter()
        .find(|n| !TEMPLATE_LIST.iter().any(|t| t.name == **n))
    {
        return Err(format!("[RUSTY-E041] unknown template `{unknown}`"));
    }
    let mut problems = Vec::new();
    for template in TEMPLATE_LIST
        .iter()
        .map(|t| t.name)
        .filter(|t| only.is_empty() || only.iter().any(|o| o == t))
    {
        if !check {
            rebuild(cli, template)?;
            continue;
        }
        match embedded(template).and_then(|(files, record)| {
            let missing = missing_files(files);
            Ok((stale(template, &record)?.or(missing), record))
        }) {
            Ok((None, record)) => {
                println!("rusty: bundles/{template} is up to date");
                if record["framework"] != FRAMEWORK_HASH {
                    println!("rusty: note: the framework's sources changed since bundles/{template} was built; rebuild it before a release");
                }
            }
            Ok((Some(why), _)) => problems.push(format!("{template}: {why}")),
            Err(e) => problems.push(e),
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "[RUSTY-E178] prebuilt bundles are out of date: {}",
            problems.join("; ")
        ))
    }
}

/// A file the embedded bundle's manifest lists and the bundle lacks.
fn missing_files(files: &[(&str, &[u8])]) -> Option<String> {
    let manifest = files
        .iter()
        .find(|(rel, _)| rel.strip_prefix("deploy/") == Some(BUNDLE_MANIFEST))
        .and_then(|(_, bytes)| serde_json::from_slice::<Value>(bytes).ok());
    let Some(manifest) = manifest else {
        return Some(format!("deploy/{BUNDLE_MANIFEST} is missing"));
    };
    let listed = manifest["files"].as_array()?;
    listed
        .iter()
        .filter_map(|f| f.as_str())
        .find(|f| {
            !files
                .iter()
                .any(|(rel, _)| rel.strip_prefix("deploy/") == Some(f))
        })
        .map(|f| format!("deploy/{f} is missing"))
}

/// Builds `template` as a project called [`NAME`] and replaces `bundles/<template>/`.
fn rebuild(cli: &Path, template: &str) -> Result {
    let checkout = cli
        .join("../..")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let work = checkout.join("target/template-bundles");
    // One path for every template: it is in the compiler flags below, and other flags would
    // compile every dependency again.
    let dir = work.join(NAME);
    let out = cli.join("bundles").join(template);
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| io(&dir, e))?;
    }
    println!("rusty: building the Worker bundle of `{template}`");
    new::write_template(&dir, template, NAME, &Source::Path(checkout.clone()))?;
    // Dependencies stay at the versions of the last bundle; cargo adds what is new.
    if out.join(LOCK).is_file() {
        std::fs::copy(out.join(LOCK), dir.join("Cargo.lock")).map_err(|e| io(&out, e))?;
    }
    // No paths of this machine in the Worker's panic messages.
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cargo")));
    let mut flags = vec![
        format!("--remap-path-prefix={}=rusty", checkout.display()),
        format!("--remap-path-prefix={}={NAME}", dir.display()),
    ];
    if let Some(home) = home {
        flags.push(format!("--remap-path-prefix={}=cargo", home.display()));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let status = Command::new(exe)
        .args(["build", "--target", "workers"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", work.join("target"))
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .stdin(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "[RUSTY-E178] the `{template}` template did not build"
        ));
    }
    if out.exists() {
        std::fs::remove_dir_all(&out).map_err(|e| io(&out, e))?;
    }
    let deploy = out.join(BUNDLE);
    std::fs::create_dir_all(&deploy).map_err(|e| io(&deploy, e))?;
    workers::copy_dir(&dir.join(BUNDLE), &deploy)?;
    std::fs::copy(dir.join("Cargo.lock"), out.join(LOCK)).map_err(|e| io(&out, e))?;
    let record = json!({
        "rusty": env!("CARGO_PKG_VERSION"),
        "template": template_hash(template)?,
        "manifests": MANIFESTS_HASH,
        "framework": FRAMEWORK_HASH,
    });
    let text = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())? + "\n";
    std::fs::write(out.join(RECORD), text).map_err(|e| io(&out, e))
}
