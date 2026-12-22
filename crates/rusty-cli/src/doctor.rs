//! `rusty doctor [--json] [--hosting fredrin]`: a read-only health check of the toolchain, the Tailwind
//! binary, the project layout, the routes, the JS pipeline (esbuild binary and package
//! manager, when the project has `js/` or npm dependencies), build speed (`dev-profile`,
//! `linker`, `cranelift`: suggestions, never failures) and the build. Exit 0 when nothing failed.
//!
//! With `--hosting fredrin`, only the hosting rules are checked (see `hosting.rs`).
//!
//! JSON report: `{"ok": bool, "version": .., "root": path|null, "checks": [{"name", "status"
//! ("ok" | "warn" | "fail" | "skip"), "message", "diagnostic": {code, file, line, hint, docs}|null}]}`.

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::diag::Diagnostic;
use crate::tailwind::{self, BinaryStatus};
use crate::{esbuild, js, npm, project, release, routes, Result};

/// A host whose rules `rusty doctor --hosting` checks.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Hosting {
    /// Fredrin hosting: Cloudflare Workers, built with JavaScript only
    Fredrin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Fail,
    Skip,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Fail => "fail",
            Status::Skip => "skip",
        }
    }
}

#[derive(Debug)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub message: String,
    pub diagnostic: Option<Diagnostic>,
}

pub fn check(name: &'static str, status: Status, message: impl Into<String>) -> Check {
    Check {
        name,
        status,
        message: message.into(),
        diagnostic: None,
    }
}

pub fn failed(name: &'static str, d: Diagnostic) -> Check {
    Check {
        name,
        status: Status::Fail,
        message: match d.location() {
            Some(loc) => format!("[{}] {loc}: {}", d.code, d.message),
            None => format!("[{}] {}", d.code, d.message),
        },
        diagnostic: Some(d),
    }
}

fn version(program: &str) -> Option<String> {
    let out = Command::new(program).arg("--version").output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn toolchain() -> Check {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    match (version(&cargo), version("rustc")) {
        (Some(c), Some(r)) => check("toolchain", Status::Ok, format!("{c}; {r}")),
        _ => failed(
            "toolchain",
            Diagnostic::from_message("[RUSTY-E021] cargo or rustc is not installed or not on PATH"),
        ),
    }
}

fn tailwind_binary() -> Check {
    let name = "tailwind";
    match tailwind::inspect() {
        Ok(BinaryStatus::Verified(path)) => check(
            name,
            Status::Ok,
            format!(
                "Tailwind CSS v{} at {} (checksum verified)",
                tailwind::VERSION,
                path.display()
            ),
        ),
        Ok(BinaryStatus::Override(path, true)) => check(
            name,
            Status::Ok,
            format!(
                "RUSTY_TAILWIND_BIN={} (not checksum-verified)",
                path.display()
            ),
        ),
        Ok(BinaryStatus::Override(path, false)) => failed(
            name,
            Diagnostic::from_message(&format!(
                "[RUSTY-E034] RUSTY_TAILWIND_BIN={} does not exist",
                path.display()
            )),
        ),
        Ok(BinaryStatus::Missing(path)) => check(
            name,
            Status::Warn,
            format!(
                "Tailwind CSS v{} is not downloaded yet ({}); the next `rusty dev` or `rusty build` downloads it",
                tailwind::VERSION,
                path.display()
            ),
        ),
        Ok(BinaryStatus::BadChecksum(path, expected, actual)) => failed(
            name,
            Diagnostic::from_message(&format!(
                "[RUSTY-E033] {} failed its checksum: expected {expected}, got {actual}",
                path.display()
            )),
        ),
        Err(e) => failed(name, Diagnostic::from_message(&e)),
    }
}

/// Whether the app uses this command's version of Rusty (see `release.rs`).
fn rusty_version(root: &Path) -> Check {
    let name = "version";
    match release::check(root) {
        Ok(Some(version)) => check(
            name,
            Status::Ok,
            format!("the app and this command use Rusty {version}"),
        ),
        Ok(None) => check(name, Status::Skip, "the app does not depend on `rusty`"),
        Err(problem) => failed(name, Diagnostic::from_message(&String::from(problem))),
    }
}

/// The pinned esbuild binary, when the project has `js/` entries.
fn esbuild_binary(root: &Path) -> Check {
    let name = "esbuild";
    if js::entries(root).map_or(true, |e| e.is_empty()) {
        return check(name, Status::Skip, "no js/ entries to bundle");
    }
    match esbuild::inspect() {
        Ok(BinaryStatus::Verified(path)) => check(
            name,
            Status::Ok,
            format!(
                "esbuild {} at {} (checksum verified)",
                esbuild::VERSION,
                path.display()
            ),
        ),
        Ok(BinaryStatus::Override(path, true)) => check(
            name,
            Status::Ok,
            format!(
                "RUSTY_ESBUILD_BIN={} (not checksum-verified)",
                path.display()
            ),
        ),
        Ok(BinaryStatus::Override(path, false)) => failed(
            name,
            Diagnostic::from_message(&format!(
                "[RUSTY-E103] RUSTY_ESBUILD_BIN={} does not exist",
                path.display()
            )),
        ),
        Ok(BinaryStatus::Missing(path)) => check(
            name,
            Status::Warn,
            format!(
                "esbuild {} is not downloaded yet ({}); the next `rusty dev` or `rusty build` downloads it",
                esbuild::VERSION,
                path.display()
            ),
        ),
        Ok(BinaryStatus::BadChecksum(path, expected, actual)) => failed(
            name,
            Diagnostic::from_message(&format!(
                "[RUSTY-E104] {} failed its checksum: expected {expected}, got {actual}",
                path.display()
            )),
        ),
        Err(e) => failed(name, Diagnostic::from_message(&e)),
    }
}

/// The package manager, when `package.json` declares dependencies.
fn package_manager(root: &Path) -> Check {
    let name = "packages";
    if !npm::has_dependencies(root) {
        return check(name, Status::Skip, "no npm dependencies in package.json");
    }
    let lock = npm::lockfile(root);
    match npm::detect(root) {
        Ok(m) => {
            let version = m.version().unwrap_or_default();
            match lock {
                Some((_, path)) => check(
                    name,
                    Status::Ok,
                    format!(
                        "{} {version}; installs from {}",
                        m.name(),
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ),
                ),
                None => check(
                    name,
                    Status::Warn,
                    format!(
                        "{} {version}; no lockfile yet: the next build writes {}, commit it",
                        m.name(),
                        m.lockfile()
                    ),
                ),
            }
        }
        Err(e) if root.join("node_modules").is_dir() => check(
            name,
            Status::Warn,
            format!("{e}; bundling uses the existing node_modules/"),
        ),
        Err(e) => failed(name, Diagnostic::from_message(&e)),
    }
}

/// Layout and routes: everything doctor checks without running cargo.
pub fn inspect_project(root: &Path) -> Vec<Check> {
    let mut checks = Vec::new();
    let missing: Vec<&str> = ["Cargo.toml", "build.rs", "src/main.rs", "app"]
        .into_iter()
        .filter(|f| !root.join(f).exists())
        .collect();
    if let Some(first) = missing.first() {
        let mut d =
            Diagnostic::from_message(&format!("[RUSTY-E028] missing {}", missing.join(", ")));
        d.file = Some(first.to_string());
        checks.push(failed("layout", d));
    } else {
        let mut notes = Vec::new();
        if !root.join("app/page.rs").is_file() {
            notes.push("no app/page.rs, so `/` answers 404");
        }
        if !root.join(tailwind::INPUT).is_file() {
            notes.push("no app/globals.css, so Tailwind is off");
        }
        if notes.is_empty() {
            checks.push(check(
                "layout",
                Status::Ok,
                "Cargo.toml, build.rs, src/main.rs, app/ and app/globals.css",
            ));
        } else {
            checks.push(check("layout", Status::Warn, notes.join("; ")));
        }
    }
    if !root.join("app").is_dir() {
        checks.push(check("routes", Status::Skip, "no app/ directory"));
        return checks;
    }
    match routes::scan(root) {
        Ok(scan) => {
            let pages = scan
                .routes
                .iter()
                .filter(|r| r.kind == rusty_build::Kind::Page)
                .count();
            let apis = scan.routes.len() - pages;
            checks.push(check(
                "routes",
                Status::Ok,
                format!(
                    "{pages} page(s), {apis} API route(s), {} layout(s); no conflicts",
                    scan.layouts.len()
                ),
            ));
            checks.push(links(root, &scan));
        }
        Err(e) => checks.push(failed("routes", Diagnostic::from_build_error(&e))),
    }
    checks
}

/// What makes `rusty dev` rebuilds fast (see `speed.rs`): warnings are suggestions.
fn build_speed(root: &Path) -> Vec<Check> {
    let (ok, profile) = crate::speed::profile_report(root);
    let (linker_ok, linker) = crate::speed::linker_report();
    let (cranelift, cranelift_msg) = crate::speed::cranelift_report();
    vec![
        check(
            "dev-profile",
            if ok { Status::Ok } else { Status::Warn },
            profile,
        ),
        check(
            "linker",
            if linker_ok { Status::Ok } else { Status::Warn },
            linker,
        ),
        check(
            "cranelift",
            if cranelift { Status::Ok } else { Status::Skip },
            cranelift_msg,
        ),
    ]
}

/// `RUSTY-E134` (a warning): `href="/…"` strings in `view!` that match no route, public
/// file or framework file. Links built with `href!` or `routes::…` are checked by rustc.
fn links(root: &Path, scan: &rusty_build::Scan) -> Check {
    let lints = rusty_build::lint_links(root, scan);
    let Some(first) = lints.first() else {
        return check(
            "links",
            Status::Ok,
            "every href=\"/…\" string in view! matches a route or a public file",
        );
    };
    let listed: Vec<String> = lints
        .iter()
        .map(|l| format!("{}:{}: {}", l.file, l.line, l.message()))
        .collect();
    let mut d = Diagnostic::from_message(&format!("[RUSTY-E134] {}", first.message()));
    d.file = Some(first.file.clone());
    d.line = Some(first.line);
    Check {
        name: "links",
        status: Status::Warn,
        message: format!(
            "[RUSTY-E134] {} link(s) match no route: {}",
            lints.len(),
            listed.join("; ")
        ),
        diagnostic: Some(d),
    }
}

fn build(root: &Path) -> Check {
    match project::cargo_check(root) {
        Ok(out) if out.diagnostics.is_empty() => check("build", Status::Ok, "cargo check passed"),
        Ok(out) => {
            let count = out.diagnostics.len();
            let mut c = failed("build", out.diagnostics[0].clone());
            if count > 1 {
                c.message.push_str(&format!(" (and {} more)", count - 1));
            }
            c
        }
        Err(e) => failed("build", Diagnostic::from_message(&e)),
    }
}

/// Runs every check, in order.
pub fn checks() -> (Option<std::path::PathBuf>, Vec<Check>) {
    let mut checks = vec![toolchain(), tailwind_binary()];
    let root = match project::root() {
        Ok(root) => root,
        Err(e) => {
            checks.push(failed("project", Diagnostic::from_message(&e)));
            return (None, checks);
        }
    };
    checks.push(check("project", Status::Ok, root.display().to_string()));
    checks.push(rusty_version(&root));
    checks.extend(inspect_project(&root));
    checks.push(esbuild_binary(&root));
    checks.push(package_manager(&root));
    checks.extend(build_speed(&root));
    let blocked = checks.iter().any(|c| c.status == Status::Fail);
    if blocked {
        checks.push(check(
            "build",
            Status::Skip,
            "skipped: fix the failures above first",
        ));
    } else {
        checks.push(build(&root));
    }
    (Some(root), checks)
}

pub fn report(root: Option<&Path>, checks: &[Check]) -> Value {
    json!({
        "ok": !checks.iter().any(|c| c.status == Status::Fail),
        "version": env!("CARGO_PKG_VERSION"),
        "root": root,
        "checks": checks.iter().map(|c| json!({
            "name": c.name,
            "status": c.status.as_str(),
            "message": c.message,
            "diagnostic": c.diagnostic.as_ref().map(Diagnostic::to_json),
        })).collect::<Vec<_>>(),
    })
}

pub fn run(json: bool, hosting: Option<Hosting>) -> Result {
    let (root, checks) = match hosting {
        None => checks(),
        Some(Hosting::Fredrin) => {
            let root = project::root()?;
            let checks = crate::hosting::checks(&root);
            (Some(root), checks)
        }
    };
    let ok = !checks.iter().any(|c| c.status == Status::Fail);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report(root.as_deref(), &checks)).unwrap_or_default()
        );
    } else {
        for c in &checks {
            println!("{:<5} {:<10} {}", c.status.as_str(), c.name, c.message);
            if let Some(d) = &c.diagnostic {
                println!("{:16}hint: {}", "", d.hint());
                println!("{:16}docs: {}", "", d.docs());
            }
        }
    }
    if ok {
        Ok(())
    } else {
        Err(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rusty-doctor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let source = crate::release::Source::Path("/rusty".into());
        crate::new::write_template(&dir, "minimal", "demo", &source).unwrap();
        dir
    }

    #[test]
    fn fresh_project_passes_layout_and_routes() {
        let dir = project("fresh");
        let checks = inspect_project(&dir);
        assert!(checks.iter().all(|c| c.status == Status::Ok), "{checks:?}");
        let report = report(Some(&dir), &checks);
        assert_eq!(report["ok"], true);
        assert_eq!(report["checks"][1]["name"], "routes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn route_conflict_fails_with_a_code() {
        let dir = project("conflict");
        for p in ["app/[a]", "app/[b]"] {
            std::fs::create_dir_all(dir.join(p)).unwrap();
            std::fs::write(
                dir.join(p).join("page.rs"),
                "pub fn page() -> View { todo!() }",
            )
            .unwrap();
        }
        let checks = inspect_project(&dir);
        let routes = checks.iter().find(|c| c.name == "routes").unwrap();
        assert_eq!(routes.status, Status::Fail);
        let report = report(Some(&dir), &checks);
        assert_eq!(report["ok"], false);
        assert_eq!(report["checks"][1]["diagnostic"]["code"], "RUSTY-E005");
        assert_eq!(
            report["checks"][1]["diagnostic"]["docs"],
            "AGENTS.md#rusty-e005"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_string_links_warn_with_e124() {
        let dir = project("links");
        std::fs::write(
            dir.join("app/broken.rs"),
            "fn x() -> View { view! { <a href=\"/nope?x=1\">\"x\"</a> <a href=\"/\">\"home\"</a> <a href=\"https://example.com\">\"e\"</a> } }",
        )
        .unwrap();
        let checks = inspect_project(&dir);
        let links = checks.iter().find(|c| c.name == "links").unwrap();
        assert_eq!(links.status, Status::Warn, "{links:?}");
        assert!(
            links.message.contains("href=\"/nope?x=1\""),
            "{}",
            links.message
        );
        assert!(!links.message.contains("example.com"), "{}", links.message);
        let report = report(Some(&dir), &checks);
        assert_eq!(report["ok"], true);
        let d = &report["checks"][2]["diagnostic"];
        assert_eq!(d["code"], "RUSTY-E134");
        assert_eq!(d["file"], "app/broken.rs");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_files_fail_with_e028() {
        let dir = project("missing");
        std::fs::remove_file(dir.join("build.rs")).unwrap();
        let checks = inspect_project(&dir);
        assert_eq!(checks[0].status, Status::Fail);
        assert_eq!(checks[0].diagnostic.as_ref().unwrap().code, "RUSTY-E028");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
