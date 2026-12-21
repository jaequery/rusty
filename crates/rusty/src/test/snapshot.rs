//! Snapshots: [`assert_snapshot!`](crate::assert_snapshot) compares a response's normalized
//! HTML with `tests/snapshots/<file>__<test>.snap.html`.
//!
//! Normalizing puts every tag on its own line (diffs point at the element that changed) and
//! masks what changes between runs or builds without the page changing: CSRF tokens
//! (`[csrf]`), hashed asset names under `/_rusty/` (`chart-[hash].js`), the `?v=` of
//! `/_rusty/nav.js`, layout boundary hashes and `RUSTY_BUILD_ID` (`[build-id]`).
//!
//! A missing snapshot is written on first run (and fails under `CI`); a different one
//! fails with `RUSTY-E131` and a line diff. `RUSTY_UPDATE_SNAPSHOTS=1` rewrites them.

use std::path::{Path, PathBuf};

use crate::http::Response;

/// What [`assert_snapshot!`](crate::assert_snapshot) can compare: the snapshot text.
pub trait Snapshot {
    /// The normalized text stored in the snapshot file.
    fn snapshot_text(&self) -> String;
}

impl Snapshot for Response {
    fn snapshot_text(&self) -> String {
        let is_html = self
            .header_value("content-type")
            .is_none_or(|t| t.starts_with("text/html"));
        if is_html {
            normalize_html(&self.body_text())
        } else {
            mask(&self.body_text())
        }
    }
}

impl Snapshot for super::TestResponse {
    fn snapshot_text(&self) -> String {
        (**self).snapshot_text()
    }
}

impl Snapshot for str {
    fn snapshot_text(&self) -> String {
        normalize_html(self)
    }
}

impl Snapshot for String {
    fn snapshot_text(&self) -> String {
        normalize_html(self)
    }
}

impl Snapshot for crate::View {
    fn snapshot_text(&self) -> String {
        normalize_html(&self.clone().into_string())
    }
}

impl<T: Snapshot + ?Sized> Snapshot for &T {
    fn snapshot_text(&self) -> String {
        (**self).snapshot_text()
    }
}

/// One tag per line, volatile values masked.
pub fn normalize_html(html: &str) -> String {
    let masked = mask(html);
    let mut out = String::with_capacity(masked.len() + masked.len() / 8);
    let mut prev = '\n';
    let mut rest = masked.as_str();
    // Raw text (`<script>`, `<style>`) is kept as is.
    while !rest.is_empty() {
        let lower_start = rest
            .get(..8)
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let raw_end = if lower_start.starts_with("<script") {
            Some("</script>")
        } else if lower_start.starts_with("<style") {
            Some("</style>")
        } else {
            None
        };
        if let Some(end_tag) = raw_end {
            let end = rest
                .to_ascii_lowercase()
                .find(end_tag)
                .map_or(rest.len(), |i| i + end_tag.len());
            if prev != '\n' {
                out.push('\n');
            }
            out.push_str(&rest[..end]);
            prev = rest[..end].chars().last().unwrap_or(prev);
            rest = &rest[end..];
            continue;
        }
        let c = rest.chars().next().unwrap_or_default();
        if c == '<' && prev != '\n' {
            out.push('\n');
        }
        out.push(c);
        prev = c;
        rest = &rest[c.len_utf8()..];
        if c == '>' && rest.starts_with(|n: char| n != '<' && n != '\n') {
            out.push('\n');
            prev = '\n';
        }
    }
    let mut text: String = out
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    text.push('\n');
    text
}

/// Masks CSRF tokens, hashed `/_rusty/` asset names, layout hashes and the build id.
pub fn mask(text: &str) -> String {
    let mut s = mask_after(text, "name=\"_rusty_csrf\" value=\"", "\"", |_| {
        "[csrf]".into()
    });
    s = mask_after(&s, "/_rusty/nav.js?v=", "\"", |_| "[hash]".into());
    for marker in ["<!--rusty-layout:", "<!--/rusty-layout:"] {
        s = mask_after(&s, marker, "-->", |inner| match inner.rsplit_once(':') {
            Some((file, _)) => format!("{file}:[hash]"),
            None => inner.to_string(),
        });
    }
    for prefix in [crate::ISLANDS_URL_PREFIX, crate::JS_URL_PREFIX] {
        s = mask_after(&s, prefix, "\"", |file| {
            // Up to the first character that cannot be in a file name.
            let end = file
                .find(|c: char| c.is_whitespace() || matches!(c, '\'' | ')' | ',' | '`' | '?'))
                .unwrap_or(file.len());
            format!("{}{}", unhash(&file[..end]), &file[end..])
        });
    }
    if let Some(id) = std::env::var("RUSTY_BUILD_ID")
        .ok()
        .or_else(|| option_env!("RUSTY_BUILD_ID").map(str::to_string))
        .filter(|id| id.len() >= 6)
    {
        s = s.replace(&id, "[build-id]");
    }
    s
}

/// Replaces what follows each `marker`, up to `end`, with `f(value)`.
fn mask_after(text: &str, marker: &str, end: &str, f: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(marker) {
        let start = at + marker.len();
        out.push_str(&rest[..start]);
        let len = rest[start..].find(end).unwrap_or(rest.len() - start);
        out.push_str(&f(&rest[start..start + len]));
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    out
}

/// `chart-3F9AB2C1.js` → `chart-[hash].js` (a hash: 8+ letters and digits with a digit).
fn unhash(file: &str) -> String {
    let (stem, ext) = match file.find('.') {
        Some(i) => (&file[..i], &file[i..]),
        None => (file, ""),
    };
    match stem.rsplit_once('-') {
        Some((name, hash))
            if hash.len() >= 8
                && hash.chars().all(|c| c.is_ascii_alphanumeric())
                && hash.chars().any(|c| c.is_ascii_digit()) =>
        {
            format!("{name}-[hash]{ext}")
        }
        _ => file.to_string(),
    }
}

/// `module::path::test_fn::{{closure}}::__f` → `test_fn` (the macro's anchor fn).
#[doc(hidden)]
pub fn test_name(anchor: &str) -> String {
    let mut parts: Vec<&str> = anchor.split("::").collect();
    if parts.last() == Some(&"__rusty_snapshot_anchor") {
        parts.pop();
    }
    while parts.last().is_some_and(|p| p.starts_with("{{")) {
        parts.pop();
    }
    // Drop the crate name (the test binary).
    if parts.len() > 1 {
        parts.remove(0);
    }
    parts.join("__")
}

thread_local! {
    static COUNTS: std::cell::RefCell<std::collections::HashMap<String, usize>> = Default::default();
}

/// What [`assert_snapshot!`](crate::assert_snapshot) calls.
#[doc(hidden)]
#[track_caller]
pub fn assert(
    manifest_dir: &str,
    source_file: &str,
    name: Option<&str>,
    anchor: &str,
    value: &dyn Snapshot,
) {
    let stem = Path::new(source_file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "snapshot".into());
    let base = match name {
        Some(n) => format!("{stem}__{n}"),
        None => {
            let base = format!("{stem}__{}", test_name(anchor));
            // A second unnamed snapshot in the same test gets `-2`, `-3`, ...
            let n = COUNTS.with(|c| {
                let mut c = c.borrow_mut();
                let n = c.entry(base.clone()).or_insert(0);
                *n += 1;
                *n
            });
            if n == 1 {
                base
            } else {
                format!("{base}-{n}")
            }
        }
    };
    let file_name: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = PathBuf::from(manifest_dir)
        .join("tests")
        .join("snapshots")
        .join(format!("{file_name}.snap.html"));
    let actual = value.snapshot_text();
    let update = std::env::var("RUSTY_UPDATE_SNAPSHOTS").is_ok_and(|v| v == "1" || v == "true");
    let write = |path: &Path| {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(path, &actual).unwrap_or_else(|e| {
            panic!("[RUSTY-E131] cannot write snapshot {}: {e}", path.display())
        });
    };
    let shown = display_path(manifest_dir, &path);
    match std::fs::read_to_string(&path) {
        Ok(expected) if expected.replace("\r\n", "\n") == actual => {}
        Ok(expected) => {
            if update {
                write(&path);
                eprintln!("rusty: updated snapshot {shown}");
            } else {
                panic!(
                    "[RUSTY-E131] snapshot {shown} does not match (- snapshot, + now):\n{}\n  run with RUSTY_UPDATE_SNAPSHOTS=1 to accept the new output",
                    diff(&expected, &actual)
                );
            }
        }
        Err(_) => {
            let in_ci =
                std::env::var("CI").is_ok_and(|v| !v.is_empty() && v != "false" && v != "0");
            if in_ci && !update {
                panic!(
                    "[RUSTY-E131] snapshot {shown} does not exist; run the tests with RUSTY_UPDATE_SNAPSHOTS=1 and commit it"
                );
            }
            write(&path);
            eprintln!("rusty: wrote new snapshot {shown}");
        }
    }
}

fn display_path(manifest_dir: &str, path: &Path) -> String {
    path.strip_prefix(manifest_dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// A line diff of `expected` → `actual` with 2 lines of context: `-` removed, `+` added.
pub fn diff(expected: &str, actual: &str) -> String {
    let a: Vec<&str> = expected.lines().collect();
    let b: Vec<&str> = actual.lines().collect();
    // Longest common subsequence table (inputs are page-sized).
    let (n, m) = (a.len(), b.len());
    if n.saturating_mul(m) > 4_000_000 {
        return format!("  - {} lines\n  + {} lines (too large to diff)", n, m);
    }
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut ops: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            ops.push((' ', a[i]));
            i += 1;
            j += 1;
        } else if i < n && (j == m || lcs[i + 1][j] >= lcs[i][j + 1]) {
            ops.push(('-', a[i]));
            i += 1;
        } else {
            ops.push(('+', b[j]));
            j += 1;
        }
    }
    const CONTEXT: usize = 2;
    let changed: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (op, _))| *op != ' ')
        .map(|(k, _)| k)
        .collect();
    let mut out = Vec::new();
    let mut last_shown: Option<usize> = None;
    for (k, (op, line)) in ops.iter().enumerate() {
        let near = changed
            .iter()
            .any(|&c| k + CONTEXT >= c && k <= c + CONTEXT);
        if !near {
            continue;
        }
        if last_shown.is_some_and(|l| k > l + 1) || (last_shown.is_none() && k > 0) {
            out.push("  …".to_string());
        }
        out.push(format!("  {op} {line}"));
        last_shown = Some(k);
    }
    if last_shown.is_some_and(|l| l + 1 < ops.len()) {
        out.push("  …".to_string());
    }
    out.join("\n")
}

/// The type name of a fn item: how [`assert_snapshot!`](crate::assert_snapshot) finds the test's name.
#[doc(hidden)]
pub fn type_name_of<T>(_: T) -> &'static str {
    std::any::type_name::<T>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_volatile_values() {
        let html = concat!(
            "<!--rusty-layout:app/layout.rs:9f86d081884c7d65--><form method=\"post\">",
            "<input type=\"hidden\" name=\"_rusty_csrf\" value=\"abcDEF123_-\"></form>",
            "<script type=\"module\" src=\"/_rusty/nav.js?v=0123456789abcdef\" data-rusty-nav></script>",
            "<script>import(\"/_rusty/js/chart-3F9AB2C1.js\")</script>",
            "<link href=\"/_rusty/islands/app-1a2b3c4d5e.wasm\"><a href=\"/_rusty/js/vendor.js\">",
            "<!--/rusty-layout:app/layout.rs:9f86d081884c7d65-->"
        );
        let m = mask(html);
        assert!(
            m.contains("<!--rusty-layout:app/layout.rs:[hash]-->"),
            "{m}"
        );
        assert!(
            m.contains("<!--/rusty-layout:app/layout.rs:[hash]-->"),
            "{m}"
        );
        assert!(m.contains("value=\"[csrf]\""), "{m}");
        assert!(m.contains("nav.js?v=[hash]\""), "{m}");
        assert!(m.contains("/_rusty/js/chart-[hash].js\""), "{m}");
        assert!(m.contains("/_rusty/islands/app-[hash].wasm\""), "{m}");
        assert!(m.contains("/_rusty/js/vendor.js\""), "{m}");
    }

    #[test]
    fn one_tag_per_line() {
        assert_eq!(
            normalize_html("<ul><li>a</li><li>b <b>c</b></li></ul><script>if(a<b){}</script>"),
            "<ul>\n<li>\na\n</li>\n<li>\nb\n<b>\nc\n</b>\n</li>\n</ul>\n<script>if(a<b){}</script>\n"
        );
    }

    #[test]
    fn names_come_from_the_test_fn() {
        assert_eq!(
            test_name("app::home_page::{{closure}}::__rusty_snapshot_anchor"),
            "home_page"
        );
        assert_eq!(
            test_name("app::nested::case::__rusty_snapshot_anchor"),
            "nested__case"
        );
    }

    #[test]
    fn diffs_show_changed_lines_with_context() {
        let d = diff("a\nb\nc\nd\ne\nf\ng", "a\nb\nc\nD\ne\nf\ng");
        assert_eq!(d, "  …\n    b\n    c\n  - d\n  + D\n    e\n    f\n  …");
    }
}
