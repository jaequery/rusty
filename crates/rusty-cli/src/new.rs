//! `rusty new <name> [--template minimal|blog|api-sqlite|i18n]`.
//!
//! The project is ready for Fredrin hosting from its first commit: `wrangler.jsonc`, a git
//! repository whose pre-commit hook keeps `deploy/` in sync, and `deploy/` itself, prebuilt
//! for each template (`bundles.rs`). Nothing is compiled here. The project's name must not
//! appear in what the Worker serves: the templates use neutral text in `app/`, `src/` (except
//! the native `main.rs`) and `messages/`.
//!
//! `templates/minimal/` is the base every project starts from. Other templates are
//! overlays: their files are written over the base (replacing files with the same
//! path), and the base files they list in [`Template::drop`] are left out.

use std::path::{Path, PathBuf};

use crate::{bundles, workers, Result};

include!(concat!(env!("OUT_DIR"), "/templates.rs"));

/// A starter template.
pub struct Template {
    /// `--template` value, and the directory under `templates/`.
    pub name: &'static str,
    /// One line for `rusty new --help`-style listings and AGENTS.md.
    pub about: &'static str,
    /// Base (minimal) files this template leaves out.
    pub drop: &'static [&'static str],
    /// Cargo features of the `rusty` dependency.
    pub features: &'static [&'static str],
}

/// Every template, the default first.
pub const TEMPLATE_LIST: &[Template] = &[
    Template {
        name: "minimal",
        about: "a Hello World page, one layout, an example API route, an example island, a JS island (Chart.js from npm), an optimized <Image> and an Open Graph image",
        drop: &[],
        features: &["workers", "images", "og"],
    },
    Template {
        name: "blog",
        about: "Markdown posts in content/posts/ with front matter, an index and /blog/[slug] pages",
        drop: &[
            "src/islands.rs",
            "app/api/hello/route.rs",
            "app/counter/page.rs",
            "app/chart/page.rs",
            "app/images/page.rs",
            "public/images/hero.jpg",
            "js/chart.ts",
        ],
        features: &["workers", "og"],
    },
    Template {
        name: "api-sqlite",
        about: "CRUD API routes over rusty::db (SQLite natively, D1 on Workers) and a page listing rows",
        drop: &[
            "src/islands.rs",
            "app/api/hello/route.rs",
            "app/counter/page.rs",
            "app/chart/page.rs",
            "app/images/page.rs",
            "public/images/hero.jpg",
            "js/chart.ts",
        ],
        features: &["workers", "db", "og"],
    },
    Template {
        name: "i18n",
        about: "English and French: rusty.toml locales, messages/*.toml read with t!, /fr/ URLs and a language switcher",
        drop: &[
            "src/islands.rs",
            "app/api/hello/route.rs",
            "app/counter/page.rs",
            "app/chart/page.rs",
            "app/images/page.rs",
            "public/images/hero.jpg",
            "js/chart.ts",
        ],
        features: &["workers", "og"],
    },
];

fn embedded(name: &str) -> &'static [(&'static str, &'static [u8])] {
    TEMPLATES
        .iter()
        .find(|(t, _)| *t == name)
        .map(|(_, files)| *files)
        .unwrap_or(&[])
}

/// The files of `template` (base plus overlay), sorted by path.
pub fn template_files(template: &str) -> Result<Vec<(&'static str, &'static [u8])>> {
    let Some(info) = TEMPLATE_LIST.iter().find(|t| t.name == template) else {
        let names: Vec<&str> = TEMPLATE_LIST.iter().map(|t| t.name).collect();
        return Err(format!(
            "[RUSTY-E041] unknown template `{template}`; available: {}",
            names.join(", ")
        ));
    };
    let mut files: std::collections::BTreeMap<&str, &[u8]> = embedded("minimal")
        .iter()
        .filter(|(rel, _)| !info.drop.contains(rel))
        .map(|(rel, bytes)| (*rel, *bytes))
        .collect();
    if info.name != "minimal" {
        for (rel, bytes) in embedded(info.name) {
            files.insert(rel, bytes);
        }
    }
    Ok(files.into_iter().collect())
}

/// Files renamed on the way out (cargo would treat a real `Cargo.toml` inside the CLI crate as a package).
fn output_name(rel: &str) -> String {
    match rel {
        "Cargo.toml.tmpl" => "Cargo.toml".into(),
        "gitignore" => ".gitignore".into(),
        "dockerignore" => ".dockerignore".into(),
        "githooks/pre-commit" => ".githooks/pre-commit".into(),
        "github/workflows/deploy-bundle.yml" => ".github/workflows/deploy-bundle.yml".into(),
        other => other.into(),
    }
}

/// `[profile.dev.package.*]` overrides for the image codecs (`images`) and the Open Graph
/// renderer (`og`): unoptimized, `rusty dev` would take seconds per resized image.
fn dev_profile(features: &[&str]) -> String {
    let mut packages = Vec::new();
    if features.contains(&"images") {
        packages.extend([
            "image",
            "zune-jpeg",
            "png",
            "fdeflate",
            "rav1e",
            "libwebp-sys",
        ]);
    }
    if features.contains(&"og") {
        packages.push("tiny-skia");
    }
    if packages.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# Image codecs are slow unoptimized: build them optimized in dev too (once), so\n# `rusty dev` resizes images and renders opengraph_image.rs quickly.\n",
    );
    for p in packages {
        out.push_str(&format!("[profile.dev.package.{p}]\nopt-level = 3\n"));
    }
    out
}

/// The `rusty` dependency of the template plus the dev-dependency `rusty test` uses
/// (`features = ["test"]`, same source), and `rusty-build`.
pub fn all_dependencies(features: &[&str]) -> Dependencies {
    let (rusty, build) = dependencies(features);
    let (test, _) = dependencies(&["test"]);
    (rusty, build, test)
}

/// The arguments of `cargo install` that give CI this CLI (see [`dependencies`]): a project on
/// path dependencies gets the upstream repository.
fn install_args() -> String {
    let git = |url: &str| format!("--git {url} rusty-cli");
    if let Ok(url) = std::env::var("RUSTY_GIT") {
        git(&url)
    } else if path_dependencies() {
        git("https://github.com/jaequery/rusty")
    } else {
        format!("rusty-cli --version {}", env!("CARGO_PKG_VERSION"))
    }
}

/// How a generated project depends on Rusty. The `rusty` dependency enables the
/// template's features (always `workers` and `og`; `images` for minimal, `db` for api-sqlite). `workers` is: inert natively, it adds the Cloudflare Workers adapter when
/// `rusty build --target workers` compiles the app to wasm32.
///
/// * `RUSTY_PATH=/path/to/rusty-checkout`: path dependencies on that checkout.
/// * `RUSTY_GIT=https://...`: git dependencies.
/// * otherwise, when this CLI was built from a checkout that still exists: path dependencies on it.
/// * otherwise: the crates.io release matching this CLI.
fn dependencies(features: &[&str]) -> (String, String) {
    let features = features
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(", ");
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
                "rusty = {{ path = \"{}\", features = [{features}] }}",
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
            format!("rusty = {{ git = \"{git}\", features = [{features}] }}"),
            format!("rusty-build = {{ git = \"{git}\" }}"),
        );
    }
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if checkout.join("crates/rusty/Cargo.toml").is_file() {
        return path_deps(&checkout);
    }
    let version = env!("CARGO_PKG_VERSION");
    (
        format!("rusty = {{ version = \"{version}\", features = [{features}] }}"),
        format!("rusty-build = \"{version}\""),
    )
}

/// Whether projects made by this CLI depend on Rusty by path (see [`dependencies`]).
pub fn path_dependencies() -> bool {
    dependencies(&[]).0.contains("path = ")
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
    if ["rusty", "rusty-build", "rusty-macros"].contains(&base.to_lowercase().as_str()) {
        return Err(format!(
            "[RUSTY-E040] a project cannot be called `{base}`: it depends on a crate of that name"
        ));
    }
    Ok(base.to_lowercase())
}

/// The project's dependency lines: `rusty`, `rusty-build`, and `rusty` for the tests.
pub type Dependencies = (String, String, String);

/// The files of a project called `name`, by path, with every placeholder replaced.
pub fn render(
    template: &str,
    name: &str,
    dependencies: impl Fn(&[&str]) -> Dependencies,
) -> Result<Vec<(String, Vec<u8>)>> {
    let files = template_files(template)?;
    let features = TEMPLATE_LIST
        .iter()
        .find(|t| t.name == template)
        .map(|t| t.features)
        .unwrap_or(&["workers"]);
    let (rusty_dep, build_dep, test_dep) = dependencies(features);
    let dev_profile = dev_profile(features);
    let (tw_x64, tw_arm64) = (
        crate::tailwind::checksum("tailwindcss-linux-x64").unwrap_or_default(),
        crate::tailwind::checksum("tailwindcss-linux-arm64").unwrap_or_default(),
    );
    let mut out = Vec::new();
    for (rel, bytes) in files {
        let is_text = !rel.ends_with(".woff2") && std::str::from_utf8(bytes).is_ok();
        let contents: Vec<u8> = if is_text {
            std::str::from_utf8(bytes)
                .unwrap_or_default()
                .replace("{{name}}", name)
                .replace("{{crate_ident}}", &name.replace('-', "_"))
                .replace("{{rusty_dep}}", &rusty_dep)
                .replace("{{rusty_build_dep}}", &build_dep)
                .replace("{{dev_profile}}", &dev_profile)
                .replace("{{rusty_test_dep}}", &test_dep)
                .replace("{{rusty_version}}", env!("CARGO_PKG_VERSION"))
                .replace("{{template}}", template)
                .replace("{{rusty_install}}", &install_args())
                .replace("{{tailwind_version}}", crate::tailwind::VERSION)
                .replace("{{tailwind_sha256_linux_x64}}", tw_x64)
                .replace("{{tailwind_sha256_linux_arm64}}", tw_arm64)
                .replace("{{esbuild_version}}", crate::esbuild::VERSION)
                .replace(
                    "{{esbuild_sha256_linux_x64}}",
                    crate::esbuild::checksum("linux-x64").unwrap_or_default(),
                )
                .replace(
                    "{{esbuild_sha256_linux_arm64}}",
                    crate::esbuild::checksum("linux-arm64").unwrap_or_default(),
                )
                .into_bytes()
        } else {
            bytes.to_vec()
        };
        out.push((output_name(rel), contents));
    }
    Ok(out)
}

/// Writes the template into `dir`, replacing placeholders.
pub fn write_template(dir: &Path, template: &str, name: &str) -> Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for (rel, contents) in render(template, name, all_dependencies)? {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        std::fs::write(&path, contents).map_err(|e| format!("write {}: {e}", path.display()))?;
        #[cfg(unix)]
        if path.starts_with(dir.join(".githooks")) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
        }
        written.push(path);
    }
    let config = dir.join("wrangler.jsonc");
    std::fs::write(
        &config,
        workers::wrangler_config(&workers::worker_name(dir)),
    )
    .map_err(|e| format!("write {}: {e}", config.display()))?;
    written.push(config);
    Ok(written)
}

/// A git repository with the project's hooks on, unless the project is inside one already
/// (its configuration is not ours to change) or git is missing.
fn init_git(dir: &Path) {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if !git(&["rev-parse", "--git-dir"]) && git(&["init", "-q"]) {
        git(&["config", "core.hooksPath", ".githooks"]);
    }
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
    let about = TEMPLATE_LIST
        .iter()
        .find(|t| t.name == template)
        .map(|t| t.about)
        .unwrap_or_default();
    println!(
        "rusty: created {} ({} files, template `{template}`: {about})",
        dir.display(),
        written.len()
    );
    let ready = match bundles::install(&dir, template, &crate_name) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("rusty: warning: {e}\nrusty: warning: before the first push to Fredrin hosting, run `rusty build --target workers` in the project and commit deploy/");
            false
        }
    };
    init_git(&dir);
    println!();
    println!("  cd {name}");
    println!("  rusty dev        # http://localhost:3000, reloads on save");
    println!("  rusty docker     # the docker build / docker run commands");
    if ready {
        println!("  git add -A && git commit -m \"First commit\"   # then push: Fredrin hosting deploys it");
    }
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
        assert!(cargo.contains("features = [\"test\"]"), "{cargo}");
        let test = std::fs::read_to_string(dir.join("tests/app.rs")).unwrap();
        assert!(test.contains("use demo::app;"), "{test}");
        assert!(!cargo.contains("{{"), "{cargo}");
        assert!(dir.join(".gitignore").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
