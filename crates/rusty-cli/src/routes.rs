//! `rusty routes [--json]`: the route table, from the same scan the build uses.

use std::path::Path;

use crate::diag::{self, Diagnostic};
use crate::{project, Result};

/// Scans `root` the way `build.rs` does, named like the crate.
pub fn scan(root: &Path) -> std::result::Result<rusty_build::Scan, rusty_build::BuildError> {
    let mut scan = rusty_build::scan(root)?;
    if let Some(name) = project::package_name(root) {
        scan.name = name;
    }
    Ok(scan)
}

pub fn run(json: bool) -> Result {
    let root = match project::root() {
        Ok(root) => root,
        Err(e) if json => return fail_json(vec![Diagnostic::from_message(&e)]),
        Err(e) => return Err(e),
    };
    let scan = match scan(&root) {
        Ok(scan) => scan,
        Err(e) => {
            let d = Diagnostic::from_build_error(&e);
            if json {
                return fail_json(vec![d]);
            }
            return Err(d.human());
        }
    };
    let table = rusty_build::routes_json(&scan);
    if json {
        // Byte-for-byte what `/_rusty/routes.json` serves.
        print!("{table}");
        return Ok(());
    }
    print!("{}", render_table(&table));
    Ok(())
}

fn fail_json(diagnostics: Vec<Diagnostic>) -> Result {
    println!(
        "{}",
        serde_json::json!({"ok": false, "diagnostics": diag::to_json(&diagnostics)})
    );
    Err(String::new())
}

/// A plain-text table of the route JSON: kind, path, methods, file.
fn render_table(json: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let routes = value["routes"].as_array().cloned().unwrap_or_default();
    let rows: Vec<[String; 4]> = routes
        .iter()
        .map(|r| {
            let methods: Vec<&str> = r["methods"]
                .as_array()
                .map(|m| m.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            [
                r["kind"].as_str().unwrap_or("").to_string(),
                r["path"].as_str().unwrap_or("").to_string(),
                if methods.is_empty() {
                    "-".into()
                } else {
                    methods.join(",")
                },
                r["file"].as_str().unwrap_or("").to_string(),
            ]
        })
        .collect();
    let header = ["KIND", "PATH", "METHODS", "FILE"].map(String::from);
    let mut widths = [0usize; 4];
    for row in std::iter::once(&header).chain(rows.iter()) {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let mut out = String::new();
    for row in std::iter::once(&header).chain(rows.iter()) {
        let line: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, w)| format!("{cell:<w$}"))
            .collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    }
    if let Some(file) = value["middleware"]["file"].as_str() {
        let matcher: Vec<&str> = value["middleware"]["matcher"]
            .as_array()
            .map(|m| m.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let applies = if value["middleware"]["matcher"].is_null() {
            "every path".to_string()
        } else if matcher.is_empty() {
            "no path".to_string()
        } else {
            matcher.join(", ")
        };
        out.push_str(&format!("\nmiddleware: {file} (runs for {applies})\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_table() {
        let json = r#"{"routes":[{"path":"/","kind":"layout","methods":[],"file":"app/layout.rs"},{"path":"/api/hello","kind":"route","methods":["GET"],"file":"app/api/hello/route.rs"}]}"#;
        assert_eq!(
            render_table(json),
            "KIND    PATH        METHODS  FILE\n\
             layout  /           -        app/layout.rs\n\
             route   /api/hello  GET      app/api/hello/route.rs\n"
        );
    }

    #[test]
    fn lists_the_middleware() {
        let json = r#"{"routes":[],"middleware":{"file":"app/middleware.rs","matcher":["/admin","/admin/*rest"],"async":true}}"#;
        assert!(render_table(json)
            .ends_with("\nmiddleware: app/middleware.rs (runs for /admin, /admin/*rest)\n"));
        let json = r#"{"routes":[],"middleware":{"file":"app/middleware.rs","matcher":null,"async":false}}"#;
        assert!(render_table(json).ends_with("(runs for every path)\n"));
        assert!(!render_table(r#"{"routes":[],"middleware":null}"#).contains("middleware"));
    }
}
