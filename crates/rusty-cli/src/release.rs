//! Which Rusty this is, how a new app names it, and the check that an app and the `rusty`
//! command building it are the same version.
//!
//! An app depends on Rusty by git: the tag `v<version>` of a release, or the commit of a
//! `-dev` version (many commits share one). That dependency, as cargo resolves it, is the only
//! record of the app's version. [`check`] reads it before anything is built; `rusty-build`
//! compares again from the app's side (`RUSTY_CLI_VERSION`), which also catches commands from
//! before this check.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use rusty_build::{is_release, REPOSITORY};
use serde_json::Value;

use crate::{islands, project, Result};

/// This command's version; the app must use the same.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The full commit this command was built from; empty when it is not known.
pub const COMMIT: &str = env!("RUSTY_COMMIT");
/// Passed to every app build, for `rusty-build` to compare with its own version.
pub const VERSION_ENV: &str = "RUSTY_CLI_VERSION";

/// The project's dependency lines: `rusty`, `rusty-build`, and `rusty` for the tests.
pub type Dependencies = (String, String, String);

/// Where a new project gets Rusty from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A checkout on this machine (`RUSTY_PATH`).
    Path(PathBuf),
    /// A repository at a tag or commit: `git = "<url>", tag = "v0.2.0"`.
    Git(String),
}

impl Source {
    /// * `RUSTY_PATH=/path/to/checkout`: path dependencies on that checkout.
    /// * `RUSTY_GIT=<url>`: a fork, at this command's tag or commit.
    /// * otherwise: [`REPOSITORY`], at this command's tag or commit.
    pub fn from_env() -> Result<Self> {
        let var = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
        Self::pick(var("RUSTY_PATH"), var("RUSTY_GIT"), VERSION, COMMIT)
    }

    fn pick(
        path: Option<String>,
        git: Option<String>,
        version: &str,
        commit: &str,
    ) -> Result<Self> {
        if let Some(path) = path {
            let path = PathBuf::from(path);
            return Ok(Source::Path(path.canonicalize().unwrap_or(path)));
        }
        let url = git.as_deref().unwrap_or(REPOSITORY);
        pinned(url, version, commit).map(Source::Git).ok_or_else(|| {
            format!("[RUSTY-E181] this `rusty` is {version}, which has no release tag, and it was not built from a git checkout, so a new app cannot name its commit: set RUSTY_PATH to a checkout of Rusty")
        })
    }

    /// The dependency line of `krate` (a crate of this repository).
    fn line(&self, krate: &str, features: &[&str]) -> String {
        let from = match self {
            Source::Path(root) => {
                let path = root.join("crates").join(krate);
                format!("path = \"{}\"", path.to_string_lossy().replace('\\', "/"))
            }
            Source::Git(git) => git.clone(),
        };
        line(krate, &from, features)
    }

    /// The dependency lines of a project whose `rusty` has `features`.
    pub fn dependencies(&self, features: &[&str]) -> Dependencies {
        (
            self.line("rusty", features),
            self.line("rusty-build", &[]),
            self.line("rusty", &["test"]),
        )
    }
}

fn line(krate: &str, from: &str, features: &[&str]) -> String {
    if features.is_empty() {
        format!("{krate} = {{ {from} }}")
    } else {
        format!("{krate} = {{ {from}, features = {features:?} }}")
    }
}

/// `git = "<url>", tag = "v<version>"`, or `rev = "<commit>"` for a version without a tag.
/// `None` when that commit is not known.
fn pinned(url: &str, version: &str, commit: &str) -> Option<String> {
    if is_release(version) {
        Some(format!("git = \"{url}\", tag = \"v{version}\""))
    } else if commit.is_empty() {
        None
    } else {
        Some(format!("git = \"{url}\", rev = \"{commit}\""))
    }
}

/// Why an app is not built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Another version (`RUSTY-E179`), or a package that is not Rusty (`RUSTY-E180`).
    Mismatch(String),
    /// Cargo cannot resolve the app's dependencies.
    Unresolved(String),
}

impl From<Problem> for String {
    fn from(problem: Problem) -> String {
        match problem {
            Problem::Mismatch(message) | Problem::Unresolved(message) => message,
        }
    }
}

/// Compares the `rusty` and `rusty-build` that cargo resolves for the app in `root` with this
/// command. Compiles nothing; returns the version found (`None`: the app uses neither).
///
/// `rusty dev` asks before every build, so an answer holds until Cargo.toml or Cargo.lock change.
pub fn check(root: &Path) -> std::result::Result<Option<String>, Problem> {
    static PASSED: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);
    let manifests = || {
        let mut bytes = std::fs::read(root.join("Cargo.toml")).unwrap_or_default();
        bytes.push(0);
        bytes.extend(std::fs::read(root.join("Cargo.lock")).unwrap_or_default());
        islands::sha256_hex(&bytes)
    };
    let mut passed = PASSED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((hash, found)) = passed.as_ref() {
        if *hash == manifests() {
            return Ok(found.clone());
        }
    }
    let packages = match metadata(root, false) {
        Ok(meta) => resolved(&meta, root),
        // A name crates.io does not have, or a feature its `rusty` lacks: the declared source
        // says more than cargo's error.
        Err(error) => {
            let declared = metadata(root, true).map(|meta| declared(&meta, root));
            let foreign = declared
                .unwrap_or_default()
                .iter()
                .find_map(|p| p.foreign(VERSION, COMMIT));
            return Err(match foreign {
                Some(message) => Problem::Mismatch(message),
                None => Problem::Unresolved(format!(
                    "[RUSTY-E023] cargo cannot resolve the app's dependencies:\n{error}"
                )),
            });
        }
    };
    if let Some(message) = packages.iter().find_map(|p| p.problem(VERSION, COMMIT)) {
        return Err(Problem::Mismatch(message));
    }
    let found = packages.first().map(|p| p.version.clone());
    *passed = Some((manifests(), found.clone()));
    Ok(found)
}

/// `rusty` or `rusty-build` as the app uses it.
#[derive(Debug)]
struct Package {
    name: String,
    version: String,
    /// Cargo's source id; `None` for a path dependency.
    source: Option<String>,
    /// The package's directory, for a path dependency.
    dir: PathBuf,
    /// The features the app asks for.
    features: Vec<String>,
}

impl Package {
    /// `RUSTY-E180` for a package from crates.io.
    fn foreign(&self, version: &str, commit: &str) -> Option<String> {
        let source = self.source.as_deref()?;
        if !source.contains("github.com/rust-lang/crates.io-index")
            && !source.contains("index.crates.io")
        {
            return None;
        }
        let features: Vec<&str> = self.features.iter().map(String::as_str).collect();
        let from = pinned(REPOSITORY, version, commit)
            .unwrap_or_else(|| format!("path = \"<checkout of Rusty>/crates/{}\"", self.name));
        Some(format!(
            "[RUSTY-E180] `{}` in Cargo.toml comes from crates.io, where it is not this framework but someone else's project. Use `{}`",
            self.name,
            line(&self.name, &from, &features)
        ))
    }

    /// Why this command (`version`, built from `commit`) must not build the app.
    fn problem(&self, version: &str, commit: &str) -> Option<String> {
        if let Some(foreign) = self.foreign(version, commit) {
            return Some(foreign);
        }
        // `git+<url>?tag=v0.2.0#<commit>`
        let git = self.source.as_deref().and_then(|s| s.strip_prefix("git+"));
        let (url, own) = git.and_then(|s| s.split_once('#')).unwrap_or_default();
        let (url, query) = url.split_once('?').unwrap_or((url, ""));
        // Many commits share a `-dev` version.
        let same_commit =
            is_release(version) || own.is_empty() || commit.is_empty() || own == commit;
        if self.version == version && same_commit {
            return None;
        }
        let named = |version: &str, commit: &str| match commit.get(..7) {
            Some(short) if !is_release(version) => format!("{version} ({short})"),
            _ => version.to_string(),
        };
        let install = if git.is_some() {
            let at = match query.strip_prefix("tag=") {
                Some(tag) => format!("--tag {tag}"),
                None => format!("--rev {own}"),
            };
            format!("cargo install --locked --git {url} {at} rusty-cli")
        } else {
            let cli = self.dir.with_file_name("rusty-cli");
            format!("cargo install --locked --path {}", cli.display())
        };
        let pin = match pinned(REPOSITORY, version, commit) {
            Some(pin) => format!("`{pin}`"),
            None => "the checkout this command was built from (`path`)".into(),
        };
        Some(format!(
            "[RUSTY-E179] this `rusty` command is {}, but the app uses `{}` {}; they must be the same version. Install the matching command: `{install}`. Or move the app to this command's version: set `rusty` (also under [dev-dependencies]) and `rusty-build` in Cargo.toml to {pin}, keeping their features",
            named(version, commit),
            self.name,
            named(&self.version, own),
        ))
    }
}

/// The app's own package in `cargo metadata` output.
fn app<'a>(meta: &'a Value, root: &Path) -> Option<&'a Value> {
    let manifest = root.join("Cargo.toml");
    let manifest = manifest.canonicalize().unwrap_or(manifest);
    meta["packages"].as_array()?.iter().find(|p| {
        let path = Path::new(p["manifest_path"].as_str().unwrap_or_default());
        path.canonicalize().is_ok_and(|path| path == manifest)
    })
}

fn is_ours(name: &Value) -> bool {
    name == "rusty" || name == "rusty-build"
}

/// The Rusty crates the app in `root` directly uses, as cargo resolved them.
fn resolved(meta: &Value, root: &Path) -> Vec<Package> {
    let Some(app) = app(meta, root) else {
        return Vec::new();
    };
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let nodes = list(&meta["resolve"]["nodes"]);
    let used: Vec<Value> = nodes
        .iter()
        .find(|n| n["id"] == app["id"])
        .map(|n| list(&n["deps"]).iter().map(|d| d["pkg"].clone()).collect())
        .unwrap_or_default();
    let declared = declared(meta, root);
    list(&meta["packages"])
        .iter()
        .filter(|p| is_ours(&p["name"]) && used.contains(&p["id"]))
        .map(|p| Package {
            name: p["name"].as_str().unwrap_or_default().into(),
            version: p["version"].as_str().unwrap_or_default().into(),
            source: p["source"].as_str().map(str::to_string),
            dir: Path::new(p["manifest_path"].as_str().unwrap_or_default())
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            features: declared
                .iter()
                .find(|d| p["name"] == d.name.as_str())
                .map(|d| d.features.clone())
                .unwrap_or_default(),
        })
        .collect()
}

/// The Rusty crates Cargo.toml names, whether or not they can be resolved (no version).
/// `[dependencies]` come first: the same crate under `[dev-dependencies]` has other features.
fn declared(meta: &Value, root: &Path) -> Vec<Package> {
    let deps = app(meta, root).and_then(|app| app["dependencies"].as_array());
    let mut deps: Vec<&Value> = deps
        .into_iter()
        .flatten()
        .filter(|d| is_ours(&d["name"]))
        .collect();
    deps.sort_by_key(|d| d["kind"] == "dev");
    deps.into_iter()
        .map(|d| Package {
            name: d["name"].as_str().unwrap_or_default().into(),
            version: String::new(),
            source: d["source"].as_str().map(str::to_string),
            dir: PathBuf::from(d["path"].as_str().unwrap_or_default()),
            features: d["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str().map(str::to_string))
                .collect(),
        })
        .collect()
}

/// The platform cargo builds for by default.
fn host() -> Option<String> {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let out = Command::new(rustc).arg("-vV").output().ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: ").map(str::to_string))
}

/// `cargo metadata` of the app in `root`; with `no_deps`, without resolving anything. On the
/// first build of a clone cargo downloads the dependencies here, so its progress is shown.
fn metadata(root: &Path, no_deps: bool) -> Result<Value> {
    let mut cmd = project::cargo_command();
    cmd.args(["metadata", "--format-version", "1"])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if no_deps {
        cmd.arg("--no-deps");
    } else if let Some(host) = host() {
        // Not the packages only other platforms need.
        cmd.args(["--filter-platform", &host]);
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!("[RUSTY-E021] cannot run cargo: {e}. Install Rust from https://rustup.rs")
    })?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let mut errors = String::new();
    let stderr = BufReader::new(child.stderr.take().expect("piped stderr"));
    for line in stderr.lines().map_while(std::result::Result::ok) {
        if ["Updating", "Downloading"]
            .iter()
            .any(|p| line.trim_start().starts_with(p))
        {
            eprintln!("{line}");
        } else {
            errors.push_str(&line);
            errors.push('\n');
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let text = reader
        .join()
        .map_err(|_| "cannot read cargo's output".to_string())?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(errors.trim_end().to_string());
    }
    serde_json::from_str(&text).map_err(|e| format!("cargo metadata: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn a_release_is_pinned_by_tag_and_a_dev_version_by_commit() {
        let source = Source::pick(None, None, "0.2.0", A).unwrap();
        let (rusty, build, test) = source.dependencies(&["workers", "og"]);
        let from = "git = \"https://github.com/jaequery/rusty\", tag = \"v0.2.0\"";
        assert_eq!(
            rusty,
            format!("rusty = {{ {from}, features = [\"workers\", \"og\"] }}")
        );
        assert_eq!(build, format!("rusty-build = {{ {from} }}"));
        assert_eq!(test, format!("rusty = {{ {from}, features = [\"test\"] }}"));
        // A release needs no commit, a `-dev` version does.
        assert_eq!(Source::pick(None, None, "0.2.0", ""), Ok(source));
        let (_, build, _) = Source::pick(None, None, "0.2.0-dev", A)
            .unwrap()
            .dependencies(&[]);
        assert!(build.contains(&format!("rev = \"{A}\"")), "{build}");
        let error = Source::pick(None, None, "0.2.0-dev", "").unwrap_err();
        assert!(
            error.starts_with("[RUSTY-E181]") && error.contains("RUSTY_PATH"),
            "{error}"
        );
    }

    #[test]
    fn a_fork_is_pinned_and_a_path_is_only_explicit() {
        let fork = Some("https://example.com/fork".to_string());
        let (rusty, ..) = Source::pick(None, fork.clone(), "0.2.0", A)
            .unwrap()
            .dependencies(&[]);
        assert_eq!(
            rusty,
            "rusty = { git = \"https://example.com/fork\", tag = \"v0.2.0\" }"
        );
        assert!(Source::pick(None, fork.clone(), "0.2.0-dev", "").is_err());
        let path = Source::pick(Some("/no/such/rusty".into()), fork, "0.2.0-dev", "").unwrap();
        let (_, build, _) = path.dependencies(&[]);
        assert_eq!(
            build,
            "rusty-build = { path = \"/no/such/rusty/crates/rusty-build\" }"
        );
    }

    fn package(version: &str, source: Option<String>) -> Package {
        Package {
            name: "rusty".into(),
            version: version.into(),
            source,
            dir: "/src/rusty/crates/rusty".into(),
            features: vec!["workers".into()],
        }
    }

    fn git(query: &str, commit: &str) -> Option<String> {
        Some(format!("git+{REPOSITORY}?{query}#{commit}"))
    }

    #[test]
    fn versions_must_match_exactly_in_both_directions() {
        let app = package("0.2.0", git("tag=v0.2.0", A));
        assert_eq!(app.problem("0.2.0", B), None);
        for cli in ["0.2.1", "0.1.0", "0.2.0-dev"] {
            let message = app.problem(cli, B).unwrap();
            assert!(message.starts_with("[RUSTY-E179]"), "{message}");
            assert!(message.contains(&format!("command is {cli}")), "{message}");
            assert!(
                message.contains("--tag v0.2.0 rusty-cli"),
                "how to install the app's version: {message}"
            );
        }
        let message = app.problem("0.2.1", B).unwrap();
        assert!(message.contains("tag = \"v0.2.1\""), "{message}");
    }

    #[test]
    fn dev_versions_from_git_also_compare_commits() {
        let app = package("0.2.0-dev", git(&format!("rev={A}"), A));
        assert_eq!(app.problem("0.2.0-dev", A), None);
        assert_eq!(app.problem("0.2.0-dev", ""), None, "commit not known");
        let message = app.problem("0.2.0-dev", B).unwrap();
        assert!(
            message.contains("0.2.0-dev (bbbbbbb)") && message.contains("0.2.0-dev (aaaaaaa)"),
            "{message}"
        );
        assert!(message.contains(&format!("--rev {A}")), "{message}");
        assert!(message.contains(&format!("rev = \"{B}\"")), "{message}");
    }

    #[test]
    fn a_path_dependency_compares_the_version_only() {
        let app = package("0.2.0-dev", None);
        assert_eq!(app.problem("0.2.0-dev", B), None);
        let message = app.problem("0.3.0", B).unwrap();
        assert!(
            message.contains("--path /src/rusty/crates/rusty-cli"),
            "{message}"
        );
    }

    #[test]
    fn crates_io_is_refused_even_at_the_same_version() {
        for index in [
            "registry+https://github.com/rust-lang/crates.io-index",
            "sparse+https://index.crates.io/",
        ] {
            let message = package("0.2.0", Some(index.into()))
                .problem("0.2.0", A)
                .unwrap();
            assert!(message.starts_with("[RUSTY-E180]"), "{message}");
            assert!(
                message.contains(&format!(
                    "`rusty = {{ git = \"{REPOSITORY}\", tag = \"v0.2.0\", features = [\"workers\"] }}`"
                )),
                "{message}"
            );
        }
    }

    #[test]
    fn reads_the_packages_the_app_uses_from_cargo_metadata() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/app");
        let meta = metadata(&root, false).unwrap();
        let mut found = resolved(&meta, &root);
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["rusty", "rusty-build"]);
        assert!(found
            .iter()
            .all(|p| p.version == VERSION && p.source.is_none()));
        assert!(found[0].dir.ends_with("crates/rusty"), "{found:?}");
    }
}
