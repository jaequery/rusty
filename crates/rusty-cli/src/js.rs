//! JS bundles: every `js/<name>.{js,mjs,jsx,ts,tsx}` is an entry, bundled with the pinned
//! esbuild (npm packages from `node_modules/`, installed from the lockfile first).
//!
//! * `rusty dev`: `.rusty/js/<name>.js` (inline source maps), rebuilt on every change in
//!   `js/`, `package.json` or the lockfile. Entry names carry no hash, so an edit only
//!   reloads the page: the server keeps running.
//! * `rusty build`: minified `.rusty/js/<name>-<hash>.js`, shared code split into
//!   `chunks/`, imported CSS in `<name>-<hash>.css` and files (images, fonts) in `assets/`.
//!
//! Both write `.rusty/js/manifest.json` (and `manifest.<profile>.json`):
//! `{"url_prefix": "/_rusty/js/", "entries": {"chart": {"js": "chart-<hash>.js", "css": null}},
//! "files": [..], "profile": "release", "esbuild": "<version>"}`. The server serves the files
//! at `/_rusty/js/`, and the entries reach the route table through `RUSTY_JS`. Files of the
//! other profile's manifest are kept, so `rusty dev` and the binary from `rusty build` both work.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use crate::diag::Diagnostic;
use crate::{esbuild, npm};

/// The entries folder, relative to the project root.
pub const SOURCE_DIR: &str = "js";
/// Where the bundles go, relative to the project root.
pub const ASSETS_DIR: &str = ".rusty/js";
/// File extensions of entries.
const EXTENSIONS: &[&str] = &["js", "mjs", "jsx", "ts", "tsx"];

/// One bundled entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// File name in [`ASSETS_DIR`].
    pub js: String,
    /// Its stylesheet in [`ASSETS_DIR`], when it imports CSS.
    pub css: Option<String>,
}

/// The result of a bundle.
pub struct Bundle {
    pub entries: Vec<Entry>,
    /// Bytes of the entry files (not chunks).
    pub bytes: u64,
}

impl Bundle {
    /// The `RUSTY_JS` value for `rusty-build`: `chart=chart-1a2b.js map=map.js,map.css`.
    pub fn env(&self) -> String {
        env_value(&self.entries)
    }
}

fn env_value(entries: &[Entry]) -> String {
    entries
        .iter()
        .map(|e| match &e.css {
            Some(css) => format!("{}={},{css}", e.name, e.js),
            None => format!("{}={}", e.name, e.js),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Why a bundle failed: a message for people, plus coded diagnostics.
pub struct Failure {
    pub text: String,
    pub diagnostics: Vec<Diagnostic>,
}

impl Failure {
    fn coded(message: String) -> Self {
        Failure {
            diagnostics: vec![Diagnostic::from_message(&message)],
            text: message,
        }
    }
}

/// The entries in `js/`, sorted by name: `(name, path relative to the root)`.
/// Files whose name starts with `_` or `.`, and `.d.ts` files, are modules, not entries.
pub fn entries(root: &Path) -> Result<Vec<(String, String)>, Failure> {
    let dir = root.join(SOURCE_DIR);
    let Ok(read) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file = entry.file_name().to_string_lossy().to_string();
        let Some((stem, ext)) = file.rsplit_once('.') else {
            continue;
        };
        if !EXTENSIONS.contains(&ext)
            || file.starts_with('_')
            || file.starts_with('.')
            || stem.ends_with(".d")
        {
            continue;
        }
        let rel = format!("{SOURCE_DIR}/{file}");
        let valid = !stem.is_empty()
            && stem
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valid {
            return Err(Failure::coded(format!(
                "[RUSTY-E106] {rel}: an entry name may only use letters, digits, `-` and `_` \
                 (it becomes `<JsIsland module=\"..\">`); prefix shared modules with `_`"
            )));
        }
        if let Some(other) = found.insert(stem.to_string(), rel.clone()) {
            return Err(Failure::coded(format!(
                "[RUSTY-E106] {other} and {rel} are both the entry `{stem}`: rename or remove one"
            )));
        }
    }
    Ok(found.into_iter().collect())
}

fn profile(release: bool) -> &'static str {
    if release {
        "release"
    } else {
        "dev"
    }
}

/// Bundles `js/` for the project at `root`. `Ok(None)` when it has no entries (old bundles
/// are removed, so no page loads them).
pub fn build(root: &Path, release: bool) -> Result<Option<Bundle>, Failure> {
    let out_dir = root.join(ASSETS_DIR);
    let entries = entries(root)?;
    if entries.is_empty() {
        let _ = std::fs::remove_dir_all(&out_dir);
        return Ok(None);
    }
    npm::install(root).map_err(Failure::coded)?;
    let bin = esbuild::ensure().map_err(Failure::coded)?;

    let meta = root.join(".rusty").join("js-meta.json");
    let mut cmd = Command::new(&bin);
    cmd.current_dir(root)
        .args(entries.iter().map(|(_, path)| path))
        .args([
            "--bundle",
            "--format=esm",
            "--splitting",
            "--platform=browser",
            "--target=es2020",
            "--chunk-names=chunks/[name]-[hash]",
            "--asset-names=assets/[name]-[hash]",
            "--public-path=/_rusty/js/",
            "--log-level=error",
            "--color=false",
        ])
        .arg(format!("--outdir={ASSETS_DIR}"))
        .arg(format!("--metafile={}", meta.display()));
    for ext in [
        "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "ico", "woff", "woff2", "ttf", "eot",
    ] {
        cmd.arg(format!("--loader:.{ext}=file"));
    }
    if release {
        cmd.args([
            "--minify",
            "--entry-names=[name]-[hash]",
            "--define:process.env.NODE_ENV=\"production\"",
        ]);
    } else {
        cmd.args([
            "--sourcemap=inline",
            "--entry-names=[name]",
            "--define:process.env.NODE_ENV=\"development\"",
        ]);
    }
    let output = cmd
        .output()
        .map_err(|e| Failure::coded(format!("[RUSTY-E103] cannot run {}: {e}", bin.display())))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let mut diagnostics = parse_errors(&stderr);
        if diagnostics.is_empty() {
            diagnostics.push(Diagnostic::from_message(&format!(
                "[RUSTY-E105] esbuild failed: {}",
                stderr.trim()
            )));
        }
        return Err(Failure {
            text: format!("[RUSTY-E105] js/ did not bundle\n\n{}", stderr.trim_end()),
            diagnostics,
        });
    }
    let meta_json: serde_json::Value = std::fs::read_to_string(&meta)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| Failure::coded("[RUSTY-E105] esbuild wrote no metafile".into()))?;
    let _ = std::fs::remove_file(&meta);
    let (bundled, files) = read_metafile(&meta_json, &entries);

    let bytes = bundled
        .iter()
        .filter_map(|e| std::fs::metadata(out_dir.join(&e.js)).ok())
        .map(|m| m.len())
        .sum();
    write_manifest(&out_dir, &bundled, &files, release)?;
    prune(&out_dir);
    Ok(Some(Bundle {
        entries: bundled,
        bytes,
    }))
}

/// The entries and every output file (relative to [`ASSETS_DIR`]) from esbuild's metafile.
fn read_metafile(
    meta: &serde_json::Value,
    entries: &[(String, String)],
) -> (Vec<Entry>, Vec<String>) {
    let prefix = format!("{ASSETS_DIR}/");
    let rel = |p: &str| p.strip_prefix(&prefix).unwrap_or(p).to_string();
    let mut bundled = Vec::new();
    let mut files = BTreeSet::new();
    if let Some(outputs) = meta["outputs"].as_object() {
        for (path, out) in outputs {
            files.insert(rel(path));
            let Some(entry_point) = out["entryPoint"].as_str() else {
                continue;
            };
            if let Some((name, _)) = entries.iter().find(|(_, p)| p == entry_point) {
                bundled.push(Entry {
                    name: name.clone(),
                    js: rel(path),
                    css: out["cssBundle"].as_str().map(rel),
                });
            }
        }
    }
    bundled.sort_by(|a, b| a.name.cmp(&b.name));
    (bundled, files.into_iter().collect())
}

/// Writes `manifest.<profile>.json` and `manifest.json` (only when they change).
fn write_manifest(
    dir: &Path,
    entries: &[Entry],
    files: &[String],
    release: bool,
) -> Result<(), Failure> {
    let map: serde_json::Map<String, serde_json::Value> = entries
        .iter()
        .map(|e| {
            (
                e.name.clone(),
                serde_json::json!({ "js": e.js, "css": e.css }),
            )
        })
        .collect();
    let json = serde_json::json!({
        "url_prefix": "/_rusty/js/",
        "entries": map,
        "files": files,
        "profile": profile(release),
        "esbuild": esbuild::VERSION,
    });
    let text = serde_json::to_string_pretty(&json).unwrap_or_default() + "\n";
    for path in [
        dir.join(format!("manifest.{}.json", profile(release))),
        dir.join("manifest.json"),
    ] {
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            continue;
        }
        std::fs::write(&path, &text).map_err(|e| {
            Failure::coded(format!("[RUSTY-E099] cannot write {}: {e}", path.display()))
        })?;
    }
    Ok(())
}

/// Every file of the last bundle (`files` in `.rusty/js/manifest.json`), for the Workers assets.
pub fn manifest_files(root: &Path) -> Vec<String> {
    let path = root.join(ASSETS_DIR).join("manifest.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| {
            j["files"].as_array().map(|a| {
                a.iter()
                    .filter_map(|f| f.as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// Deletes output files that neither the dev nor the release manifest lists.
fn prune(dir: &Path) {
    let mut keep = BTreeSet::new();
    for p in ["dev", "release"] {
        let path = dir.join(format!("manifest.{p}.json"));
        if let Some(json) = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        {
            for f in json["files"].as_array().into_iter().flatten() {
                if let Some(f) = f.as_str() {
                    keep.insert(f.to_string());
                }
            }
        }
    }
    fn walk(base: &Path, dir: &Path, keep: &BTreeSet<String>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                walk(base, &path, keep);
                let _ = std::fs::remove_dir(&path); // only when empty
            } else if !rel.starts_with("manifest") && !keep.contains(&rel) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    walk(dir, dir, &keep);
}

/// esbuild's errors (`--log-level=error --color=false`) as coded diagnostics:
///
/// ```text
/// ✘ [ERROR] Expected ";" but found "b"
///
///     js/chart.js:2:8:
///       2 │ const a b = 1;
/// ```
pub fn parse_errors(stderr: &str) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    let mut located = true;
    for line in stderr.lines() {
        if let Some(i) = line.find("[ERROR] ") {
            out.push(Diagnostic::from_message(&format!(
                "[RUSTY-E105] {}",
                line[i + "[ERROR] ".len()..].trim()
            )));
            located = false;
            continue;
        }
        if located {
            continue;
        }
        let trimmed = line.trim();
        let Some(location) = trimmed.strip_suffix(':') else {
            continue;
        };
        let mut parts = location.rsplitn(3, ':');
        let (Some(col), Some(row), Some(file)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(row), Ok(col), Some(d)) = (row.parse(), col.parse::<usize>(), out.last_mut()) {
            d.file = Some(file.replace('\\', "/"));
            d.line = Some(row);
            // esbuild counts columns from 0.
            d.column = Some(col + 1);
            located = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esbuild_errors_become_coded_diagnostics_with_locations() {
        let stderr = "✘ [ERROR] Unexpected \";\"\n\n    js/other.ts:1:17:\n      1 │ export const y = ;\n        ╵                  ^\n\n\
✘ [ERROR] Could not resolve \"nope\"\n\n    js/chart.js:1:14:\n      1 │ import x from \"nope\";\n        ╵               ~~~~~~\n\n  You can mark the path \"nope\" as external to exclude it from the bundle, which will remove this error.\n\n2 errors\n";
        let d = parse_errors(stderr);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].code, "RUSTY-E105");
        assert_eq!(d[0].message, "Unexpected \";\"");
        assert_eq!(d[0].location().as_deref(), Some("js/other.ts:1:18"));
        assert_eq!(d[1].message, "Could not resolve \"nope\"");
        assert_eq!(d[1].location().as_deref(), Some("js/chart.js:1:15"));
    }

    #[test]
    fn metafile_entries_become_the_manifest() {
        let meta = serde_json::json!({"outputs": {
            ".rusty/js/chart-AB12.js": {"entryPoint": "js/chart.ts"},
            ".rusty/js/map-CD34.js": {"entryPoint": "js/map.js", "cssBundle": ".rusty/js/map-CD34.css"},
            ".rusty/js/map-CD34.css": {},
            ".rusty/js/chunks/chunk-EF56.js": {},
        }});
        let entries = vec![
            ("chart".to_string(), "js/chart.ts".to_string()),
            ("map".to_string(), "js/map.js".to_string()),
        ];
        let (bundled, files) = read_metafile(&meta, &entries);
        assert_eq!(
            bundled,
            [
                Entry {
                    name: "chart".into(),
                    js: "chart-AB12.js".into(),
                    css: None
                },
                Entry {
                    name: "map".into(),
                    js: "map-CD34.js".into(),
                    css: Some("map-CD34.css".into())
                },
            ]
        );
        assert_eq!(
            files,
            [
                "chart-AB12.js",
                "chunks/chunk-EF56.js",
                "map-CD34.css",
                "map-CD34.js"
            ]
        );
        assert_eq!(
            env_value(&bundled),
            "chart=chart-AB12.js map=map-CD34.js,map-CD34.css"
        );
        // The same value rusty-build reads back.
        assert_eq!(
            rusty_build::parse_js_env(&env_value(&bundled)),
            [
                ("chart".into(), "chart-AB12.js".into(), None),
                (
                    "map".into(),
                    "map-CD34.js".into(),
                    Some("map-CD34.css".into())
                ),
            ]
        );
    }
}
