//! `rusty new <name> [--template minimal]`.

use std::path::{Path, PathBuf};

use crate::Result;

include!(concat!(env!("OUT_DIR"), "/templates.rs"));

/// Files renamed on the way out (cargo would treat a real `Cargo.toml` inside the CLI crate as a package).
fn output_name(rel: &str) -> String {
    match rel {
        "Cargo.toml.tmpl" => "Cargo.toml".into(),
        "gitignore" => ".gitignore".into(),
        other => other.into(),
    }
}

/// How a generated project depends on Rusty. The `rusty` dependency enables the
/// `workers` feature: inert natively, it adds the Cloudflare Workers adapter when
/// `rusty build --target workers` compiles the app to wasm32.
///
/// * `RUSTY_PATH=/path/to/rusty-checkout`: path dependencies on that checkout.
/// * `RUSTY_GIT=https://...`: git dependencies.
/// * otherwise, when this CLI was built from a checkout that still exists: path dependencies on it.
/// * otherwise: the crates.io release matching this CLI.
fn dependencies() -> (String, String) {
    let path_deps = |root: &Path| {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let p = |c: &str| {
            root.join("crates")
                .join(c)
                .to_string_lossy()
                .replace('\\', "/")
        };
        (
            format!(
                "rusty = {{ path = \"{}\", features = [\"workers\"] }}",
                p("rusty")
            ),
            format!("rusty-build = {{ path = \"{}\" }}", p("rusty-build")),
        )
    };
    if let Ok(path) = std::env::var("RUSTY_PATH") {
        return path_deps(Path::new(&path));
    }
    if let Ok(git) = std::env::var("RUSTY_GIT") {
        return (
            format!("rusty = {{ git = \"{git}\", features = [\"workers\"] }}"),
            format!("rusty-build = {{ git = \"{git}\" }}"),
        );
    }
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if checkout.join("crates/rusty/Cargo.toml").is_file() {
        return path_deps(&checkout);
    }
    let version = env!("CARGO_PKG_VERSION");
    (
        format!("rusty = {{ version = \"{version}\", features = [\"workers\"] }}"),
        format!("rusty-build = \"{version}\""),
    )
}

fn crate_name(name: &str) -> Result<String> {
    let base = Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let ok = base.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && base
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok {
        return Err(format!(
            "[RUSTY-E040] `{name}` is not a valid project name: start with a letter, then letters, digits, `-` or `_`"
        ));
    }
    Ok(base.to_lowercase())
}

/// Writes the template into `dir`, replacing placeholders.
pub fn write_template(dir: &Path, template: &str, name: &str) -> Result<Vec<PathBuf>> {
    let Some((_, files)) = TEMPLATES.iter().find(|(t, _)| *t == template) else {
        let names: Vec<&str> = TEMPLATES.iter().map(|(t, _)| *t).collect();
        return Err(format!(
            "[RUSTY-E041] unknown template `{template}`; available: {}",
            names.join(", ")
        ));
    };
    let (rusty_dep, build_dep) = dependencies();
    let mut written = Vec::new();
    for (rel, bytes) in files.iter() {
        let path = dir.join(output_name(rel));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        let is_text = !rel.ends_with(".woff2") && std::str::from_utf8(bytes).is_ok();
        let contents: Vec<u8> = if is_text {
            std::str::from_utf8(bytes)
                .unwrap_or_default()
                .replace("{{name}}", name)
                .replace("{{crate_ident}}", &name.replace('-', "_"))
                .replace("{{rusty_dep}}", &rusty_dep)
                .replace("{{rusty_build_dep}}", &build_dep)
                .replace("{{rusty_version}}", env!("CARGO_PKG_VERSION"))
                .into_bytes()
        } else {
            bytes.to_vec()
        };
        std::fs::write(&path, contents).map_err(|e| format!("write {}: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

pub fn run(name: &str, template: &str) -> Result {
    let crate_name = crate_name(name)?;
    let dir = PathBuf::from(name);
    if dir.exists()
        && std::fs::read_dir(&dir)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!(
            "[RUSTY-E042] {} already exists and is not empty",
            dir.display()
        ));
    }
    let written = write_template(&dir, template, &crate_name)?;
    println!(
        "rusty: created {} ({} files, template `{template}`)",
        dir.display(),
        written.len()
    );
    println!();
    println!("  cd {name}");
    println!("  rusty dev        # http://localhost:3000, reloads on save");
    println!();
    println!("Read AGENTS.md for the conventions. The first build compiles dependencies (about a minute).");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_names() {
        assert_eq!(crate_name("demo").unwrap(), "demo");
        assert_eq!(crate_name("/tmp/x/My-App").unwrap(), "my-app");
        assert!(crate_name("1app").is_err());
        assert!(crate_name("my app").is_err());
    }

    #[test]
    fn minimal_template_is_complete() {
        let (_, files) = TEMPLATES.iter().find(|(t, _)| *t == "minimal").unwrap();
        let names: Vec<&str> = files.iter().map(|(n, _)| *n).collect();
        for required in [
            "Cargo.toml.tmpl",
            "build.rs",
            "src/main.rs",
            "app/layout.rs",
            "app/page.rs",
            "app/globals.css",
            "app/api/hello/route.rs",
            "AGENTS.md",
        ] {
            assert!(names.contains(&required), "missing {required}: {names:?}");
        }
    }

    #[test]
    fn agents_md_documents_every_error_code() {
        let (_, files) = TEMPLATES.iter().find(|(t, _)| *t == "minimal").unwrap();
        let agents = files.iter().find(|(n, _)| *n == "AGENTS.md").unwrap().1;
        let agents = std::str::from_utf8(agents).unwrap();
        for e in rusty_build::errors::ERRORS {
            assert!(
                agents.contains(&format!("\n#### {}\n", e.code)),
                "AGENTS.md has no `#### {}` entry in its error index",
                e.code
            );
        }
        for entry in [
            "/llms.txt",
            "/_rusty/routes.json",
            "text/markdown",
            "rusty doctor [--json]",
            "rusty routes [--json]",
        ] {
            assert!(agents.contains(entry), "AGENTS.md does not mention {entry}");
        }
    }

    #[test]
    fn writes_template_with_placeholders_filled() {
        let dir = std::env::temp_dir().join(format!("rusty-new-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_template(&dir, "minimal", "demo").unwrap();
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"demo\""), "{cargo}");
        assert!(!cargo.contains("{{"), "{cargo}");
        assert!(dir.join(".gitignore").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
