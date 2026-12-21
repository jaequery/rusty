//! npm packages for the browser: `rusty add` / `rusty remove`, and installing from the
//! committed lockfile before a bundle.
//!
//! Rusty never talks to the registry itself: it runs the project's package manager (npm,
//! pnpm or bun) with its default settings, so install scripts behave exactly as that
//! package manager's defaults say, and nothing more.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{project, Result};

/// A package manager Rusty can drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
    Npm,
    Pnpm,
    Bun,
}

impl Manager {
    /// Every manager, in the order tried when the project has no lockfile yet.
    pub const ALL: [Manager; 3] = [Manager::Npm, Manager::Pnpm, Manager::Bun];

    pub fn name(self) -> &'static str {
        match self {
            Manager::Npm => "npm",
            Manager::Pnpm => "pnpm",
            Manager::Bun => "bun",
        }
    }

    /// The lockfile this manager writes.
    pub fn lockfile(self) -> &'static str {
        match self {
            Manager::Npm => "package-lock.json",
            Manager::Pnpm => "pnpm-lock.yaml",
            Manager::Bun => "bun.lock",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Manager::ALL.into_iter().find(|m| m.name() == name)
    }

    fn command(self) -> Command {
        // npm and pnpm are `.cmd` shims on Windows, which `Command` does not resolve.
        let program = match self {
            Manager::Npm if cfg!(windows) => "npm.cmd",
            Manager::Pnpm if cfg!(windows) => "pnpm.cmd",
            m => m.name(),
        };
        Command::new(program)
    }

    /// `<manager> --version`, when it runs.
    pub fn version(self) -> Option<String> {
        let out = self.command().arg("--version").output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    fn add_args(self) -> &'static [&'static str] {
        match self {
            Manager::Npm => &["install", "--no-fund", "--no-audit"],
            Manager::Pnpm | Manager::Bun => &["add"],
        }
    }

    fn remove_args(self) -> &'static [&'static str] {
        match self {
            Manager::Npm => &["uninstall", "--no-fund", "--no-audit"],
            Manager::Pnpm | Manager::Bun => &["remove"],
        }
    }

    /// Installs exactly what the lockfile says (`npm ci`-style); fails when it is out of date.
    fn frozen_args(self) -> &'static [&'static str] {
        match self {
            Manager::Npm => &["ci", "--no-fund", "--no-audit"],
            Manager::Pnpm | Manager::Bun => &["install", "--frozen-lockfile"],
        }
    }

    fn install_args(self) -> &'static [&'static str] {
        match self {
            Manager::Npm => &["install", "--no-fund", "--no-audit"],
            Manager::Pnpm | Manager::Bun => &["install"],
        }
    }
}

/// The project's lockfile, if it has one: `(manager, path)`.
pub fn lockfile(root: &Path) -> Option<(Manager, PathBuf)> {
    for m in Manager::ALL {
        let path = root.join(m.lockfile());
        if path.is_file() {
            return Some((m, path));
        }
    }
    // Older bun releases write a binary lockfile.
    let bun = root.join("bun.lockb");
    bun.is_file().then_some((Manager::Bun, bun))
}

/// The manager for this project: `RUSTY_PACKAGE_MANAGER`, else the one whose lockfile is
/// there, else the first of npm, pnpm and bun that runs. `RUSTY-E100` when none does.
pub fn detect(root: &Path) -> Result<Manager> {
    let not_found = |which: &str| {
        format!(
            "[RUSTY-E100] {which} is not installed, and Rusty needs a package manager to install npm packages. \
             Install Node.js 22+ (it brings npm) from https://nodejs.org, or pnpm or bun"
        )
    };
    if let Ok(name) = std::env::var("RUSTY_PACKAGE_MANAGER") {
        let m = Manager::parse(name.trim()).ok_or_else(|| {
            format!("[RUSTY-E100] RUSTY_PACKAGE_MANAGER must be npm, pnpm or bun, not `{name}`")
        })?;
        return m.version().map(|_| m).ok_or_else(|| not_found(m.name()));
    }
    if let Some((m, path)) = lockfile(root) {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        return m
            .version()
            .map(|_| m)
            .ok_or_else(|| not_found(&format!("{} (the project has {file})", m.name())));
    }
    Manager::ALL
        .into_iter()
        .find(|m| m.version().is_some())
        .ok_or_else(|| not_found("No package manager (npm, pnpm or bun)"))
}

/// Whether `package.json` declares any dependency.
pub fn has_dependencies(root: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join("package.json")) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    ["dependencies", "devDependencies"]
        .iter()
        .any(|k| json[k].as_object().is_some_and(|o| !o.is_empty()))
}

/// Where Rusty records which lockfile `node_modules` was installed from.
fn stamp_path(root: &Path) -> PathBuf {
    root.join("node_modules").join(".rusty-lock.sha256")
}

fn lock_hash(root: &Path) -> Option<String> {
    let (_, path) = lockfile(root)?;
    let text = std::fs::read(path).ok()?;
    let manifest = std::fs::read(root.join("package.json")).unwrap_or_default();
    Some(crate::islands::sha256_hex(&[text, manifest].concat()))
}

fn run(m: Manager, root: &Path, args: &[&str], packages: &[String]) -> Result {
    let shown = [m.name()]
        .into_iter()
        .chain(args.iter().copied())
        .chain(packages.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    eprintln!("rusty: {shown}");
    let output = m
        .command()
        .args(args)
        .args(packages)
        .current_dir(root)
        .output()
        .map_err(|e| format!("[RUSTY-E100] cannot run {}: {e}", m.name()))?;
    // Its output is for people: on stderr, so `--json` reports on stdout stay valid.
    eprint!("{}", String::from_utf8_lossy(&output.stdout));
    let stderr = String::from_utf8_lossy(&output.stderr);
    eprint!("{stderr}");
    if output.status.success() {
        Ok(())
    } else {
        let tail: Vec<&str> = stderr.lines().rev().take(20).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        Err(format!(
            "[RUSTY-E101] `{shown}` failed ({}):\n{}",
            output.status,
            tail.join("\n")
        ))
    }
}

/// Makes `node_modules` match the committed lockfile before a bundle. Does nothing when
/// `package.json` declares no dependency, or `node_modules` was installed from this
/// lockfile already. Without a lockfile yet, it runs a plain install (which writes one).
pub fn install(root: &Path) -> Result {
    if !has_dependencies(root) {
        return Ok(());
    }
    let hash = lock_hash(root);
    let modules = root.join("node_modules");
    if hash.is_some()
        && modules.is_dir()
        && std::fs::read_to_string(stamp_path(root)).ok().as_deref() == hash.as_deref()
    {
        return Ok(());
    }
    let m = match detect(root) {
        Ok(m) => m,
        // Installed some other way: bundle with what is there.
        Err(e) if modules.is_dir() => {
            eprintln!("rusty: warning: {e}\nrusty: bundling with the existing node_modules/");
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    match hash {
        Some(_) => run(m, root, m.frozen_args(), &[])?,
        None => {
            run(m, root, m.install_args(), &[])?;
            eprintln!("rusty: wrote {}: commit it with package.json", m.lockfile());
        }
    }
    write_stamp(root);
    Ok(())
}

fn write_stamp(root: &Path) {
    if let Some(hash) = lock_hash(root) {
        let _ = std::fs::write(stamp_path(root), hash);
    }
}

/// A `package.json` for a project that has none.
fn new_package_json(root: &Path) -> String {
    let name = project::package_name(root)
        .unwrap_or_else(|| "app".into())
        .to_ascii_lowercase()
        .replace('_', "-");
    let json = serde_json::json!({
        "name": name,
        "private": true,
        "type": "module",
        "dependencies": {},
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&json).unwrap_or_default()
    )
}

/// Keeps `node_modules/` out of git when the project has a `.gitignore`.
fn ignore_node_modules(root: &Path) {
    let path = root.join(".gitignore");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if text
        .lines()
        .any(|l| matches!(l.trim(), "node_modules" | "/node_modules" | "node_modules/"))
    {
        return;
    }
    let sep = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let _ = std::fs::write(&path, format!("{text}{sep}/node_modules\n"));
}

fn check_names(packages: &[String]) -> Result {
    if packages.is_empty() {
        return Err("[RUSTY-E101] name at least one package, e.g. `rusty add chart.js`".into());
    }
    for p in packages {
        // Package names and version specs only: never flags for the package manager.
        if p.starts_with('-') || p.chars().any(char::is_whitespace) {
            return Err(format!(
                "[RUSTY-E101] `{p}` is not a package name: use `name` or `name@version`"
            ));
        }
    }
    Ok(())
}

/// `rusty add <pkg>[@version]...`: adds browser packages to `package.json` and the lockfile.
pub fn add(packages: &[String]) -> Result {
    check_names(packages)?;
    let root = project::root()?;
    let m = detect(&root)?;
    let manifest = root.join("package.json");
    if !manifest.is_file() {
        std::fs::write(&manifest, new_package_json(&root))
            .map_err(|e| format!("[RUSTY-E099] write {}: {e}", manifest.display()))?;
        println!("rusty: wrote package.json");
    }
    ignore_node_modules(&root);
    run(m, &root, m.add_args(), packages)?;
    write_stamp(&root);
    println!(
        "rusty: added {} with {}; commit package.json and {}",
        packages.join(", "),
        m.name(),
        m.lockfile()
    );
    if !root.join(crate::js::SOURCE_DIR).is_dir() {
        println!(
            "rusty: import it from an entry in js/ (e.g. js/chart.ts exporting `mount(el, props)`), \
             then render <JsIsland module=\"chart\" props={{..}} /> in a page"
        );
    }
    Ok(())
}

/// `rusty remove <pkg>...`.
pub fn remove(packages: &[String]) -> Result {
    check_names(packages)?;
    let root = project::root()?;
    if !root.join("package.json").is_file() {
        return Err("[RUSTY-E101] no package.json: nothing to remove".into());
    }
    let m = detect(&root)?;
    run(m, &root, m.remove_args(), packages)?;
    write_stamp(&root);
    println!(
        "rusty: removed {}; commit package.json and {}",
        packages.join(", "),
        m.lockfile()
    );
    Ok(())
}
