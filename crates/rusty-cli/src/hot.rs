//! `rusty dev` hot patches: an edit that changes only the literal markup of `view!` calls
//! (text, attribute values, classes) is applied to the running app without `cargo build`.
//!
//! Before every build, [`Snapshots::take`] records the Rust sources the build compiles.
//! For an edited file, [`plan`] compares the new source with that snapshot through
//! `rusty_build::view::diff` (the lowering the macro itself uses): the tokens outside
//! `view!` must be identical, and every changed `view!` must lower to the same code with
//! only its static strings changed. The result is a list of template patches, posted to
//! the app's dev-only `/_rusty/dev/templates`. Anything else is a rebuild.
//!
//! `src/islands.rs` (and `src/islands/`) is also compiled to WebAssembly, so it always
//! rebuilds: server and browser markup never disagree.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use rusty_build::view::Patch;

/// The Rust sources of the last build (canonical path → contents).
#[derive(Default)]
pub struct Snapshots {
    files: HashMap<PathBuf, String>,
}

impl Snapshots {
    /// Reads every `.rs` file under `app/` and `src/` (islands excluded).
    pub fn take(root: &Path) -> Snapshots {
        let mut files = HashMap::new();
        for dir in ["app", "src"] {
            collect(root, &root.join(dir), &mut files);
        }
        Snapshots { files }
    }

    /// After a build: forgets the files that changed while it ran (what the binary holds
    /// is then unknown, so they rebuild on their next change).
    pub fn verify(&mut self) {
        self.files
            .retain(|path, src| std::fs::read_to_string(path).is_ok_and(|now| now == *src));
    }

    #[cfg(test)]
    fn insert(&mut self, path: PathBuf, src: &str) {
        self.files.insert(path, src.to_string());
    }
}

fn collect(root: &Path, dir: &Path, files: &mut HashMap<PathBuf, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, files);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") || is_island(&rel(root, &path)) {
            continue;
        }
        if let (Ok(canonical), Ok(src)) =
            (std::fs::canonicalize(&path), std::fs::read_to_string(&path))
        {
            files.insert(canonical, src);
        }
    }
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Files compiled into the islands' WebAssembly as well as the server.
pub fn is_island(rel: &str) -> bool {
    rel == "src/islands.rs" || rel.starts_with("src/islands/")
}

/// Whether a change to `rel` may be hot-patched at all: an existing Rust file the app
/// compiles from `app/` or `src/`, outside the islands.
pub fn candidate(rel: &str) -> bool {
    rel.ends_with(".rs") && (rel.starts_with("app/") || rel.starts_with("src/")) && !is_island(rel)
}

/// The template patches that bring the running app up to date with `changed`, or why
/// that takes a rebuild.
pub fn plan(root: &Path, snapshots: &Snapshots, changed: &[PathBuf]) -> Result<Vec<Patch>, String> {
    let mut patches = Vec::new();
    for path in changed {
        let r = rel(root, path);
        if !candidate(&r) {
            return Err(if is_island(&r) {
                format!("{r} is also compiled to WebAssembly")
            } else {
                format!("{r} is not hot-patchable")
            });
        }
        let canonical = std::fs::canonicalize(path).map_err(|e| format!("{r}: {e}"))?;
        let Some(old) = snapshots.files.get(&canonical) else {
            return Err(format!("{r} is not part of the last build"));
        };
        let new = std::fs::read_to_string(path).map_err(|e| format!("{r}: {e}"))?;
        let found =
            rusty_build::view::diff(&canonical, old, &new).map_err(|why| format!("{r}: {why}"))?;
        patches.extend(found);
    }
    Ok(patches)
}

/// The body posted to `/_rusty/dev/templates`.
pub fn request_body(patches: &[Patch], change: &str, file: &str, ms: u128) -> serde_json::Value {
    let templates: Vec<_> = patches
        .iter()
        .map(|p| serde_json::json!({"key": p.key, "hash": p.hash, "statics": p.statics}))
        .collect();
    serde_json::json!({
        // The app's `rusty` must lower view! like this CLI does; it refuses other versions.
        "version": env!("CARGO_PKG_VERSION"),
        "templates": templates,
        "change": change,
        "file": file,
        "ms": ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let name = req.param("name").unwrap_or("you");
    view! {
        <main class="p-4">
            <h1 class="text-xl">"Hello, " {name}</h1>
            if name == "admin" { <p>"Welcome back"</p> }
            {view! { <footer>"Bye"</footer> }}
        </main>
    }
}
"#;

    /// A project dir with `app/page.rs` (and `src/islands.rs`) holding `PAGE`, its
    /// snapshot, and the page's path.
    fn project(name: &str) -> (PathBuf, Snapshots, PathBuf) {
        let root = std::env::temp_dir().join(format!("rusty-hot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let page = root.join("app/page.rs");
        std::fs::write(&page, PAGE).unwrap();
        std::fs::write(root.join("src/islands.rs"), PAGE).unwrap();
        let snapshots = Snapshots::take(&root);
        (root, snapshots, page)
    }

    fn edit(page: &Path, from: &str, to: &str) {
        let src = std::fs::read_to_string(page).unwrap();
        assert!(src.contains(from), "{from}");
        std::fs::write(page, src.replacen(from, to, 1)).unwrap();
    }

    #[test]
    fn hot_text_and_class_edits_are_patches() {
        let (root, snaps, page) = project("text");
        assert_eq!(snaps.files.len(), 1, "islands are not snapshotted");
        edit(&page, "\"Hello, \"", "\"Hi there, \"");
        edit(&page, "class=\"text-xl\"", "class=\"text-3xl font-bold\"");
        edit(&page, "\"Welcome back\"", "\"Good to see you\"");
        let patches = plan(&root, &snaps, std::slice::from_ref(&page)).unwrap();
        assert_eq!(patches.len(), 1, "one view! changed");
        let statics = patches[0].statics.join("|");
        assert!(
            statics.contains("<h1 class=\"text-3xl font-bold\">Hi there, "),
            "{statics}"
        );
        assert!(statics.contains("<p>Good to see you</p>"), "{statics}");
        // Keyed by where the outer view! ends in the snapshot (line 11, col 5).
        assert!(
            patches[0].key.ends_with("page.rs:11:5"),
            "{}",
            patches[0].key
        );
        // Static structure is markup too: a new element or attribute.
        edit(
            &page,
            "<main class=\"p-4\">",
            "<main class=\"p-4\" id=\"top\"><hr />",
        );
        let patches = plan(&root, &snaps, std::slice::from_ref(&page)).unwrap();
        assert!(patches[0]
            .statics
            .join("")
            .contains("<main class=\"p-4\" id=\"top\"><hr>"));
        // Nested view! calls are templates of their own.
        edit(&page, "\"Bye\"", "\"See you\"");
        let patches = plan(&root, &snaps, std::slice::from_ref(&page)).unwrap();
        assert_eq!(patches.len(), 2);
        assert!(patches[1].statics.join("").contains("See you"));
        // Escaped like compiled markup.
        edit(&page, "\"See you\"", "\"<b>&\"");
        let patches = plan(&root, &snaps, std::slice::from_ref(&page)).unwrap();
        assert!(patches[1].statics.join("").contains("&lt;b&gt;&amp;"));
    }

    #[test]
    fn hot_whitespace_and_comments_patch_nothing() {
        let (root, snaps, page) = project("noop");
        edit(&page, "    view! {", "    // a comment\n    view! {\n");
        assert_eq!(plan(&root, &snaps, &[page]).unwrap(), vec![]);
    }

    #[test]
    fn hot_code_edits_rebuild() {
        for (from, to) in [
            // An expression in view!.
            ("{name}</h1>", "{name.to_uppercase()}</h1>"),
            // Code outside view!.
            ("unwrap_or(\"you\")", "unwrap_or(\"friend\")"),
            // A condition, a new expression, a new component.
            ("name == \"admin\"", "name == \"root\""),
            ("<p>\"Welcome back\"</p>", "<p>\"Welcome back\" {name}</p>"),
            (
                "<p>\"Welcome back\"</p>",
                "<p>\"Welcome back\"</p><Footer />",
            ),
            // Mixed: text and code in one save.
            ("\"Hello, \" {name}", "\"Hi, \" {name.len()}"),
        ] {
            let (root, snaps, page) = project("code");
            edit(&page, from, to);
            let err = plan(&root, &snaps, &[page]).unwrap_err();
            assert!(err.starts_with("app/page.rs: "), "{from} → {err}");
        }
    }

    #[test]
    fn hot_islands_new_files_and_broken_syntax_rebuild() {
        let (root, mut snaps, page) = project("other");
        let islands = root.join("src/islands.rs");
        edit(&islands, "\"Hello, \"", "\"Hi, \"");
        let err = plan(&root, &snaps, &[islands]).unwrap_err();
        assert!(err.contains("WebAssembly"), "{err}");

        let new = root.join("app/new.rs");
        std::fs::write(&new, PAGE).unwrap();
        assert!(plan(&root, &snaps, &[new])
            .unwrap_err()
            .contains("not part of the last build"));

        edit(&page, "<h1 class", "<h1 class=\"x\" class");
        edit(&page, "</main>", "</mian>");
        assert!(plan(&root, &snaps, std::slice::from_ref(&page)).is_err());

        // A file changed while the build ran: unknown, so it rebuilds.
        snaps.insert(std::fs::canonicalize(&page).unwrap(), "stale");
        snaps.verify();
        assert!(plan(&root, &snaps, &[page])
            .unwrap_err()
            .contains("not part of the last build"));
        assert!(candidate("src/components.rs") && !candidate("build.rs"));
    }
}
