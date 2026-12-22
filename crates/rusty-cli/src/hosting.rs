//! What Fredrin hosting (Cloudflare Workers, built with JavaScript only) asks of an app:
//! `rusty doctor --hosting fredrin`, and the size limits every Worker build enforces.
//!
//! Read-only and quick: no cargo, no network, so it also runs in CI without Rust set up.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::diag::Diagnostic;
use crate::doctor::{check, failed, Check, Status};
use crate::workers::{self, BundleState, BUNDLE, BUNDLE_MANIFEST, DIST_ASSETS, DIST_MAIN};
use crate::Result;

/// The compressed Worker script. Keep in sync with `scripts/hosting-build.mjs`. The limits are
/// read as decimal megabytes, the stricter reading.
const MAX_WORKER_GZIP: u64 = 10_000_000;
/// One static file.
const MAX_ASSET: u64 = 25_000_000;
/// Memory per request, in 64 KiB wasm pages.
const MAX_MEMORY_PAGES: u64 = 128 * 1024 * 1024 / 65536;
/// D1's limits.
const MAX_MIGRATION: u64 = 10_000_000;
const MAX_STATEMENT: usize = 100_000;

fn kib(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.0} KB", bytes as f64 / 1e3)
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(&entry.path(), out),
            Ok(kind) if kind.is_file() => out.push(entry.path()),
            _ => {}
        }
    }
}

fn gzip_size(bytes: &[u8]) -> u64 {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    match gz.write_all(bytes).and_then(|_| gz.finish()) {
        Ok(out) => out.len() as u64,
        Err(_) => bytes.len() as u64,
    }
}

/// The initial memory a wasm module asks for, in pages (section 5).
fn wasm_memory_pages(wasm: &[u8]) -> Option<u64> {
    fn leb(bytes: &[u8], at: &mut usize) -> Option<u64> {
        let (mut value, mut shift) = (0u64, 0);
        loop {
            let b = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(b & 0x7f).checked_shl(shift)?;
            if b & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
        }
    }
    let mut at = 8;
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let size = leb(wasm, &mut at)? as usize;
        if id == 5 {
            leb(wasm, &mut at)?; // how many memories
            leb(wasm, &mut at)?; // flags
            return leb(wasm, &mut at);
        }
        at = at.checked_add(size)?;
    }
    None
}

/// `RUSTY-E109` when the bundle in `deploy/` is over a hosting limit; else a summary.
pub fn check_size(root: &Path) -> Result<String> {
    let mut files = Vec::new();
    walk(&root.join(BUNDLE).join("worker"), &mut files);
    let (mut worker, mut pages) = (0, 0);
    for path in &files {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        worker += gzip_size(&bytes);
        if path.extension().is_some_and(|x| x == "wasm") {
            pages = pages.max(wasm_memory_pages(&bytes).unwrap_or(0));
        }
    }
    if worker > MAX_WORKER_GZIP {
        return Err(format!(
            "[RUSTY-E109] the Worker is {} compressed, over the {} limit",
            kib(worker),
            kib(MAX_WORKER_GZIP)
        ));
    }
    if pages > MAX_MEMORY_PAGES {
        return Err(format!(
            "[RUSTY-E109] the Worker starts with {} MiB of memory, over the 128 MiB limit",
            pages / 16
        ));
    }
    let mut assets = Vec::new();
    walk(&root.join(BUNDLE).join("assets"), &mut assets);
    let mut largest = 0;
    for path in &assets {
        let size = path.metadata().map(|m| m.len()).unwrap_or(0);
        if size > MAX_ASSET {
            return Err(format!(
                "[RUSTY-E109] {} is {}, over the {} limit for a static file",
                path.strip_prefix(root).unwrap_or(path).display(),
                kib(size),
                kib(MAX_ASSET)
            ));
        }
        largest = largest.max(size);
    }
    Ok(format!(
        "Worker {} compressed (limit {}), {} MiB of memory at start, largest static file {} (limit {})",
        kib(worker),
        kib(MAX_WORKER_GZIP),
        pages / 16,
        kib(largest),
        kib(MAX_ASSET)
    ))
}

fn coded(name: &'static str, message: impl AsRef<str>) -> Check {
    failed(name, Diagnostic::from_message(message.as_ref()))
}

fn warned(name: &'static str, message: impl AsRef<str>) -> Check {
    Check {
        status: Status::Warn,
        ..coded(name, message)
    }
}

/// JSON with `//` and `/* */` comments and trailing commas, as plain JSON.
fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            while chars.next_if(|c| *c != '\n').is_some() {}
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut last = ' ';
            for c in chars.by_ref() {
                if last == '*' && c == '/' {
                    break;
                }
                last = c;
            }
        } else {
            if matches!(c, ']' | '}') {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
            }
            out.push(c);
        }
    }
    out
}

/// The Rust sources that run on Workers: `app/` and `src/`, without the native `main.rs`.
/// Comment lines are blanked, so line numbers hold.
fn sources(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in ["app", "src"] {
        walk(&root.join(dir), &mut files);
    }
    files.sort();
    files
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "rs") && *p != root.join("src/main.rs"))
        .filter_map(|p| {
            let rel = p
                .strip_prefix(root)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let text = std::fs::read_to_string(&p).ok()?;
            let code: Vec<&str> = text
                .lines()
                .map(|l| {
                    if l.trim_start().starts_with("//") {
                        ""
                    } else {
                        l
                    }
                })
                .collect();
            Some((rel, code.join("\n")))
        })
        .collect()
}

/// The first line containing one of `needles`: (file, line, needle).
fn find<'a>(sources: &[(String, String)], needles: &[&'a str]) -> Option<(String, usize, &'a str)> {
    sources.iter().find_map(|(file, text)| {
        text.lines().enumerate().find_map(|(i, line)| {
            let hit = needles.iter().find(|n| line.contains(**n))?;
            Some((file.clone(), i + 1, *hit))
        })
    })
}

fn located(mut c: Check, file: &str, line: usize) -> Check {
    if let Some(d) = &mut c.diagnostic {
        d.file = Some(file.to_string());
        d.line = Some(line);
    }
    c.message = format!("{file}:{line}: {}", c.message);
    c
}

fn bundle(root: &Path) -> Vec<Check> {
    match workers::bundle_state(root) {
        BundleState::Missing(why) => {
            return vec![coded(
                "bundle",
                format!("[RUSTY-E107] no complete Worker bundle: {why}"),
            )]
        }
        BundleState::Stale => {
            return vec![coded(
                "bundle",
                format!("[RUSTY-E108] {BUNDLE}/ was built from other sources"),
            )]
        }
        BundleState::Fresh => {}
    }
    vec![
        check("bundle", Status::Ok, format!("{BUNDLE}/ is up to date")),
        match check_size(root) {
            Ok(summary) => check("size", Status::Ok, summary),
            Err(e) => coded("size", e),
        },
    ]
}

fn npm_build(root: &Path) -> Check {
    let name = "npm-build";
    let script = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["scripts"]["build"].as_str().map(str::to_string));
    if !root.join("scripts/hosting-build.mjs").is_file() {
        return coded(name, "[RUSTY-E172] scripts/hosting-build.mjs is missing");
    }
    match script {
        Some(s) if s.contains("scripts/hosting-build.mjs") => check(
            name,
            Status::Ok,
            "`npm run build` deploys the bundle without Rust",
        ),
        Some(s) => coded(
            name,
            format!("[RUSTY-E172] the build script in package.json is `{s}`"),
        ),
        None => coded(name, "[RUSTY-E172] package.json has no build script"),
    }
}

/// Everything the host reads has to be in git.
fn committed(root: &Path) -> Check {
    let name = "git";
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(root)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    if git(&["rev-parse", "--git-dir"]).is_none() {
        return check(name, Status::Skip, "not a git repository");
    }
    let manifest = format!("{BUNDLE}/{BUNDLE_MANIFEST}");
    let needed = [
        manifest.as_str(),
        "wrangler.jsonc",
        "package.json",
        "Cargo.lock",
    ];
    if let Some(ignored) = needed
        .iter()
        .find(|f| git(&["check-ignore", "-q", "--no-index", f]).is_some())
    {
        return coded(
            name,
            format!("[RUSTY-E172] git ignores {ignored}, so the host never gets it: remove it from .gitignore"),
        );
    }
    if git(&["status", "--porcelain", "--", BUNDLE]).is_some_and(|s| !s.is_empty()) {
        return check(
            name,
            Status::Warn,
            format!("{BUNDLE}/ has changes that are not committed yet: commit it with the sources"),
        );
    }
    if git(&["config", "core.hooksPath"]).as_deref() == Some(".githooks") {
        check(
            name,
            Status::Ok,
            "committed; the pre-commit hook keeps deploy/ in sync",
        )
    } else {
        check(
            name,
            Status::Ok,
            "committed; run `git config core.hooksPath .githooks` to rebuild deploy/ on commit",
        )
    }
}

fn wrangler(root: &Path, code: &[(String, String)]) -> Vec<Check> {
    let name = "wrangler";
    let found = ["wrangler.jsonc", "wrangler.json"]
        .iter()
        .find_map(|f| Some((*f, std::fs::read_to_string(root.join(f)).ok()?)));
    let Some((file, text)) = found else {
        let why = if root.join("wrangler.toml").is_file() {
            "wrangler.toml is not checked and Fredrin hosting documents wrangler.jsonc"
        } else {
            "there is no wrangler.jsonc"
        };
        return vec![coded(name, format!("[RUSTY-E170] {why}"))];
    };
    let config: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(v) => v,
        Err(e) => {
            return vec![coded(
                name,
                format!("[RUSTY-E170] {file} does not parse: {e}"),
            )]
        }
    };
    let mut problems = Vec::new();
    let path = |v: &Value| {
        let s = v.as_str().unwrap_or_default();
        s.trim_start_matches("./").trim_end_matches('/').to_string()
    };
    if path(&config["main"]) != DIST_MAIN {
        problems.push(format!("`main` is not {DIST_MAIN}"));
    }
    if path(&config["assets"]["directory"]) != DIST_ASSETS {
        problems.push(format!("`assets.directory` is not {DIST_ASSETS}"));
    }
    if config["build"]["command"].is_string() {
        problems.push("it has a `build.command`; the host runs only `npm run build`".into());
    }
    let list = |key: &str| config[key].as_array().cloned().unwrap_or_default();
    let d1 = list("d1_databases");
    if d1.iter().any(|d| d["database_id"].is_string()) {
        problems.push("a D1 database has a `database_id`; the host binds the real one".into());
    }
    let uses_db =
        root.join("migrations").is_dir() || find(code, &["rusty::db", "db::db("]).is_some();
    if uses_db && !d1.iter().any(|d| d["binding"] == "DB") {
        problems.push("the app uses a database but no D1 database is bound as DB".into());
    }
    let r2 = list("r2_buckets");
    if r2.len() > 1 {
        problems.push("it has several `r2_buckets`; the host binds only the first".into());
    }
    let uses_files = find(code, &["rusty::files", "files::put(", "files::get("]).is_some();
    if uses_files && r2.first().is_none_or(|b| b["binding"] != "FILES") {
        problems
            .push("the app uses rusty::files but the first R2 bucket is not bound as FILES".into());
    }
    let limits = list("ratelimits");
    if limits.len() > 10 {
        problems.push("it has more than 10 `ratelimits`".into());
    }
    for l in &limits {
        if !matches!(l["simple"]["period"].as_u64(), Some(10 | 60)) {
            problems.push(format!(
                "the rate limit {} needs a `period` of 10 or 60",
                l["name"]
            ));
        }
    }
    let mut out = vec![if problems.is_empty() {
        let bound: Vec<&str> = d1
            .iter()
            .chain(&r2)
            .filter_map(|b| b["binding"].as_str())
            .chain(limits.iter().filter_map(|l| l["name"].as_str()))
            .collect();
        check(
            name,
            Status::Ok,
            format!("{file} serves dist/; bindings: {}", bound.join(", ")),
        )
    } else {
        coded(
            name,
            format!("[RUSTY-E170] {file}: {}", problems.join("; ")),
        )
    }];
    let background: Vec<&str> = [
        "triggers",
        "queues",
        "durable_objects",
        "workflows",
        "containers",
    ]
    .into_iter()
    .filter(|key| !config[*key].is_null())
    .collect();
    if !background.is_empty() {
        out.push(warned(
            "background",
            format!(
                "[RUSTY-E170] {file} declares {}: Fredrin hosting runs no background workers",
                background.join(", ")
            ),
        ));
    }
    out
}

fn migrations(root: &Path) -> Check {
    let name = "migrations";
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("migrations"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sql"))
        .collect();
    files.sort();
    if files.is_empty() {
        return check(name, Status::Skip, "no migrations/*.sql");
    }
    let mut numbers = std::collections::HashSet::new();
    for path in &files {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let number = file.split('_').next().unwrap_or_default();
        let fail = |why: String| coded(name, format!("[RUSTY-E171] migrations/{file} {why}"));
        if number.len() < 4 || !number.bytes().all(|b| b.is_ascii_digit()) || !file.contains('_') {
            return fail("is not named like 0001_name.sql".into());
        }
        if !numbers.insert(number.to_string()) {
            return fail(format!("repeats the number {number}"));
        }
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => return fail(format!("cannot be read: {e}")),
        };
        if text.len() as u64 > MAX_MIGRATION {
            return fail(format!("is {}, over 10 MB", kib(text.len() as u64)));
        }
        if let Some(long) = text.split(";\n").find(|s| s.len() > MAX_STATEMENT) {
            return fail(format!(
                "has a statement of {}, over 100 KB",
                kib(long.len() as u64)
            ));
        }
    }
    check(
        name,
        Status::Ok,
        format!("{} file(s), applied in name order", files.len()),
    )
}

fn runtime(root: &Path, code: &[(String, String)]) -> Check {
    let name = "runtime";
    if let Some((file, line, _)) = find(code, &["DATABASE_URL"]) {
        return located(
            coded(
                name,
                "[RUSTY-E173] there is no DATABASE_URL on Fredrin hosting",
            ),
            &file,
            line,
        );
    }
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let mut section = "";
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if section == "[dependencies]" {
            let dep = line.split(['=', '.', ' ']).next().unwrap_or_default();
            if ["postgres", "tokio-postgres", "sqlx", "diesel", "rusqlite"].contains(&dep) {
                return coded(
                    name,
                    format!(
                        "[RUSTY-E173] Cargo.toml depends on `{dep}`, which does not run on Workers"
                    ),
                );
            }
        }
    }
    let native = [
        "std::fs::",
        "std::thread::",
        "thread::spawn(",
        "tokio::spawn(",
        "std::process::",
    ];
    if let Some((file, line, what)) = find(code, &native) {
        return located(
            warned(
                name,
                format!("[RUSTY-E173] `{what}` does not work on Workers (fine behind a cfg)"),
            ),
            &file,
            line,
        );
    }
    check(
        name,
        Status::Ok,
        "no local files, threads, background tasks or database drivers",
    )
}

fn cookies(code: &[(String, String)]) -> Vec<Check> {
    let name = "cookies";
    const WORDS: [&str; 9] = [
        "session", "sess", "sid", "auth", "token", "csrf", "xsrf", "jwt", "login",
    ];
    let mut out = vec![];
    for (file, text) in code {
        for (i, line) in text.lines().enumerate() {
            for rest in line.split("Cookie::new(\"").skip(1) {
                let cookie = rest.split('"').next().unwrap_or_default();
                let sensitive = cookie
                    .to_ascii_lowercase()
                    .split(['-', '_', '.'])
                    .any(|w| WORDS.contains(&w));
                if sensitive && !cookie.starts_with("__Host-") {
                    let c = coded(name, format!("[RUSTY-E174] the cookie `{cookie}`"));
                    out.push(located(c, file, i + 1));
                }
            }
        }
    }
    if out.is_empty() {
        out.push(check(
            name,
            Status::Ok,
            "session, auth and CSRF cookies are `__Host-`",
        ));
    }
    let secret = [
        "fn action(",
        "#[action",
        ".session(",
        "signed_cookie(",
        "encrypted_cookie(",
    ];
    if let Some((file, line, _)) = find(code, &secret) {
        let c = warned(
            "secret",
            "[RUSTY-E095] forms, sessions and signed cookies need a RUSTY_SECRET secret on the host (they are refused without it)",
        );
        out.push(located(c, &file, line));
    }
    out
}

/// Every check of `rusty doctor --hosting fredrin`, in order.
pub fn checks(root: &Path) -> Vec<Check> {
    let code = sources(root);
    let mut out = bundle(root);
    out.push(npm_build(root));
    out.push(committed(root));
    out.extend(wrangler(root, &code));
    out.push(migrations(root));
    out.push(runtime(root, &code));
    out.extend(cookies(&code));
    out
}
