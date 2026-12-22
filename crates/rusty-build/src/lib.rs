//! Build-time route codegen for Rusty.
//!
//! Call [`generate`] from the app's `build.rs`:
//!
//! ```ignore
//! fn main() {
//!     rusty_build::generate();
//! }
//! ```
//!
//! It scans `app/` and writes `$OUT_DIR/rusty_routes.rs`, which `rusty::routes!()`
//! includes. The routing rules:
//!
//! | File                          | Route                         |
//! |-------------------------------|-------------------------------|
//! | `app/page.rs`                 | `/`                           |
//! | `app/about/page.rs`           | `/about`                      |
//! | `app/blog/[slug]/page.rs`     | `/blog/:slug`                 |
//! | `app/docs/[...rest]/page.rs`  | `/docs/*rest` (one or more)   |
//! | `app/(marketing)/x/page.rs`   | `/x` (groups are not in URLs) |
//! | `app/_lib/...`                | not routed (private folder)   |
//! | `app/api/hello/route.rs`      | `/api/hello` handlers         |
//! | `app/**/layout.rs`            | wraps every page below it     |
//! | `app/not_found.rs`            | 404 page                      |
//! | `app/**/error.rs`             | page for failed renders below |
//! | `app/middleware.rs`           | runs before every matched URL |
//!
//! `page.rs` and `layout.rs` may also export `metadata()` (see `rusty::Metadata`).

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub mod errors;
pub mod i18n;
mod typed;
#[doc(hidden)]
pub mod view;

pub use typed::{
    lint_links, path_is_served, route_names, route_table, routes_module, LinkLint, RouteName,
};

/// This crate's version: the version of Rusty the app is built with.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where Rusty is released, as git tags `v<version>`. It is not on crates.io, where `rusty`
/// is another project.
pub const REPOSITORY: &str = "https://github.com/jaequery/rusty";

/// Whether `version` is a release (tagged), not a `-dev` version many commits share.
pub fn is_release(version: &str) -> bool {
    !version.contains('-')
}

/// HTTP methods a `route.rs` may export.
pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// A routing or codegen problem, with a stable code and the file it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildError {
    /// Stable error code, e.g. `RUSTY-E002`.
    pub code: &'static str,
    /// The file, relative to the project root.
    pub file: String,
    /// 1-based line, or 0 when not about a line.
    pub line: usize,
    /// What is wrong and how to fix it.
    pub message: String,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "[{}] {}:{}: {}",
                self.code, self.file, self.line, self.message
            )
        } else {
            write!(f, "[{}] {}: {}", self.code, self.file, self.message)
        }
    }
}

impl std::error::Error for BuildError {}

impl BuildError {
    /// How to fix it, from the [error index](errors::ERRORS).
    pub fn hint(&self) -> &'static str {
        errors::hint(self.code)
    }

    /// The docs anchor: `AGENTS.md#rusty-e005`.
    pub fn docs(&self) -> String {
        errors::docs(self.code)
    }
}

fn err(code: &'static str, file: &str, line: usize, message: impl Into<String>) -> BuildError {
    BuildError {
        code,
        file: file.to_string(),
        line,
        message: message.into(),
    }
}

/// What a route serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `page.rs`
    Page,
    /// `route.rs`
    Api,
}

/// A function found in an app file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnSig {
    /// `async fn`.
    pub is_async: bool,
    /// Number of arguments.
    pub args: usize,
}

/// One discovered route.
#[derive(Clone, Debug)]
pub struct Route {
    /// URL pattern: `/blog/:slug`.
    pub path: String,
    /// Page or API.
    pub kind: Kind,
    /// Source file relative to the project: `app/blog/[slug]/page.rs`.
    pub file: String,
    /// Absolute path of the source file.
    pub abs: PathBuf,
    /// Dynamic segment names.
    pub params: Vec<String>,
    /// Layout files (relative), outermost first.
    pub layouts: Vec<String>,
    /// For pages: the `page` function. For APIs: unused (see `methods`).
    pub page: Option<FnSig>,
    /// For APIs: exported methods and their signatures.
    pub methods: Vec<(String, FnSig)>,
    /// For pages: the page's own `metadata` function, if any.
    pub metadata: Option<FnSig>,
    /// For pages: the nearest `error.rs` (relative), if any.
    pub error: Option<String>,
    /// For pages: the cache constants it exports (`REVALIDATE`, `DYNAMIC`).
    pub cache: CacheConsts,
    /// For pages: the Server Actions it exports (`action`, `#[action]` fns).
    pub actions: Vec<ActionSig>,
    /// For pages: generated params structs (`SlugParams`) taken by `page`/`metadata`, with
    /// their line (checked against the route: `RUSTY-E133`).
    pub params_types: Vec<(String, usize)>,
    /// For dynamic pages: `generate_static_params()`, if it exports one.
    pub static_params: Option<FnSig>,
    /// For pages: the URL pattern of the nearest `opengraph_image.rs` at or above the
    /// page's folder (`/blog/:slug/opengraph-image`), whose image goes in its metadata.
    pub og_image: Option<String>,
    /// For the route of an `opengraph_image.rs`: what it exports.
    pub og: Option<OgFile>,
}

/// What an `opengraph_image.rs` exports: `pub fn image(req: &Request) -> View` (sync or
/// async) and optionally `pub const SIZE: (u32, u32)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OgFile {
    /// The `image` function.
    pub sig: FnSig,
    /// Whether it exports `SIZE`.
    pub size: bool,
}

/// A Server Action in `page.rs`: `pub async fn action(req: &Request)` (the default) or an
/// `#[action]` fn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionSig {
    /// `""` for `action`, else the fn name (posted to as `?/name`).
    pub name: String,
    /// The fn name.
    pub func: String,
    /// Its signature.
    pub sig: FnSig,
    /// `false` with `#[action(csrf = false)]`.
    pub csrf: bool,
}

/// The segment config a `page.rs` exports for the page cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheConsts {
    /// `pub const REVALIDATE: Option<u64>`.
    pub revalidate: bool,
    /// `pub const DYNAMIC: rusty::cache::Dynamic`.
    pub dynamic: bool,
}

/// An `error.rs` file.
#[derive(Clone, Debug)]
pub struct ErrorFile {
    /// Its `page` function.
    pub sig: FnSig,
    /// Absolute path.
    pub abs: PathBuf,
    /// Layouts at or above its folder (relative), outermost first.
    pub layouts: Vec<String>,
}

/// `app/middleware.rs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MiddlewareFile {
    /// Its `middleware` function.
    pub sig: FnSig,
    /// Absolute path.
    pub abs: PathBuf,
    /// The `MATCHER` patterns, or `None` (every path).
    pub matcher: Option<Vec<String>>,
}

/// A `layout.rs` and the part of the URL space it wraps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutEntry {
    /// URL prefix of the folder: `/blog`, `/` for `app/layout.rs`.
    pub path: String,
    /// Dynamic segment names in that prefix.
    pub params: Vec<String>,
    /// The layouts that wrap this one, outermost first.
    pub parents: Vec<String>,
}

/// Everything found under `app/` and `public/`.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    /// The project (crate) name. `generate` uses `CARGO_PKG_NAME`; `scan` uses the folder name.
    pub name: String,
    /// The crate description (`CARGO_PKG_DESCRIPTION`), if any.
    pub description: String,
    /// The contents of `app/llms.txt`, appended to the generated `/llms.txt`.
    pub llms_extra: Option<String>,
    /// Where each layout applies, by relative file.
    pub layout_entries: BTreeMap<String, LayoutEntry>,
    /// Routes sorted by path.
    pub routes: Vec<Route>,
    /// Layouts by relative file, with their signature and absolute path.
    pub layouts: BTreeMap<String, (FnSig, PathBuf)>,
    /// `app/not_found.rs`.
    pub not_found: Option<(FnSig, PathBuf)>,
    /// `app/error.rs`.
    pub error: Option<(FnSig, PathBuf)>,
    /// Every `error.rs`, by relative file.
    pub errors: BTreeMap<String, ErrorFile>,
    /// `app/middleware.rs`, if the app has one.
    pub middleware: Option<MiddlewareFile>,
    /// `metadata` functions exported by layouts, by relative file.
    pub layout_metadata: BTreeMap<String, FnSig>,
    /// Every file under `app/`, relative, sorted.
    pub files: Vec<String>,
    /// Every file under `public/`, relative, sorted.
    pub public: Vec<String>,
    /// Island asset file names in `.rusty/islands/`: `(js, wasm)`.
    pub islands: Option<(String, String)>,
    /// Bundled JS entries in `.rusty/js/`, by name: `(name, js file, css file)`.
    pub js: Vec<(String, String, Option<String>)>,
    /// `[i18n]` from `rusty.toml`, if the app has locales.
    pub i18n: Option<i18n::Config>,
    /// What `.rusty/images/manifest.json` records about the images in `public/`.
    pub images: Vec<ImageEntry>,
}

/// One image of `.rusty/images/manifest.json` (written by `rusty dev` and `rusty build`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImageEntry {
    /// Its URL: `/hero.jpg`.
    pub src: String,
    /// Intrinsic width.
    pub width: u32,
    /// Intrinsic height.
    pub height: u32,
    /// The blurred preview (`data:` URL) or `""`.
    pub blur: String,
    /// The content hash.
    pub hash: String,
    /// Pre-generated copies: `(width, format, file name in .rusty/images/)`.
    pub variants: Vec<(u32, String, String)>,
}

/// The images recorded in `.rusty/images/manifest.json` (or the file `RUSTY_IMAGES` names),
/// limited to files that are in `public/`.
pub fn image_entries(root: &Path, public: &[String]) -> Vec<ImageEntry> {
    println!("cargo:rerun-if-env-changed=RUSTY_IMAGES");
    let manifest = match std::env::var("RUSTY_IMAGES") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => root.join(".rusty").join("images").join("manifest.json"),
    };
    let Ok(text) = std::fs::read_to_string(&manifest) else {
        // Not watched: cargo takes a missing file for a changed one and would compile the
        // app on every build. `rusty` names the manifest in RUSTY_IMAGES once it exists.
        return Vec::new();
    };
    println!("cargo:rerun-if-changed={}", manifest.display());
    parse_image_manifest(&text, public)
}

/// Parses `.rusty/images/manifest.json`, keeping the images whose file is in `public`
/// (`public/hero.jpg`), sorted by URL.
pub fn parse_image_manifest(text: &str, public: &[String]) -> Vec<ImageEntry> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(images) = json["images"].as_object() else {
        return out;
    };
    for (src, info) in images {
        let in_public = public
            .iter()
            .any(|p| p.strip_prefix("public") == Some(src.as_str()));
        let (Some(width), Some(height)) = (info["width"].as_u64(), info["height"].as_u64()) else {
            continue;
        };
        if !in_public || !src.starts_with('/') {
            continue;
        }
        let variants = info["variants"]
            .as_array()
            .map(|vs| {
                vs.iter()
                    .filter_map(|v| {
                        let file = v["file"].as_str()?;
                        let safe = !file.is_empty()
                            && file
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
                        let format = v["format"].as_str()?;
                        let known = matches!(format, "avif" | "webp" | "jpeg" | "png");
                        (safe && known).then(|| {
                            (
                                v["width"].as_u64().unwrap_or(0) as u32,
                                format.to_string(),
                                file.to_string(),
                            )
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(ImageEntry {
            src: src.clone(),
            width: width as u32,
            height: height as u32,
            blur: info["blur"].as_str().unwrap_or("").to_string(),
            hash: info["hash"].as_str().unwrap_or("").to_string(),
            variants,
        });
    }
    out.sort_by(|a, b| a.src.cmp(&b.src));
    out
}

/// The bundled JS entries (`(name, js, css)` file names in `.rusty/js/`), if `rusty dev` or
/// `rusty build` bundled `js/`.
///
/// `rusty` passes them in `RUSTY_JS` (`name=file.js[,file.css]`, space-separated, or empty
/// for none). A plain `cargo build` falls back to `.rusty/js/manifest.json` from the last
/// `rusty` build.
pub fn js_entries(root: &Path) -> Vec<(String, String, Option<String>)> {
    println!("cargo:rerun-if-env-changed=RUSTY_JS");
    if let Ok(value) = std::env::var("RUSTY_JS") {
        return parse_js_env(&value);
    }
    let manifest = root.join(".rusty").join("js").join("manifest.json");
    let Ok(text) = std::fs::read_to_string(&manifest) else {
        return Vec::new();
    };
    println!("cargo:rerun-if-changed={}", manifest.display());
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(entries) = json["entries"].as_object() {
        for (name, entry) in entries {
            if let Some(js) = entry["js"].as_str() {
                let css = entry["css"].as_str().map(str::to_string);
                out.push((name.clone(), js.to_string(), css));
            }
        }
    }
    out.sort();
    out
}

/// Parses `RUSTY_JS`: `chart=chart-1a2b.js map=map-3c4d.js,map-3c4d.css`.
pub fn parse_js_env(value: &str) -> Vec<(String, String, Option<String>)> {
    let mut out: Vec<_> = value
        .split_whitespace()
        .filter_map(|item| {
            let (name, files) = item.split_once('=').filter(|(n, _)| !n.is_empty())?;
            let mut files = files.split(',');
            let js = files.next().filter(|f| !f.is_empty())?;
            let css = files.next().filter(|f| !f.is_empty());
            Some((name.to_string(), js.to_string(), css.map(str::to_string)))
        })
        .collect();
    out.sort();
    out
}

/// The island asset file names (`(js, wasm)` in `.rusty/islands/`), if `rusty dev` or
/// `rusty build` compiled `src/islands.rs`.
///
/// `rusty` passes them in `RUSTY_ISLANDS` (`<js> <wasm>`, or empty for none). A plain
/// `cargo build` falls back to `.rusty/islands/manifest.json` from the last `rusty` build.
fn island_assets(root: &Path) -> Option<(String, String)> {
    println!("cargo:rerun-if-env-changed=RUSTY_ISLANDS");
    if let Ok(value) = std::env::var("RUSTY_ISLANDS") {
        let mut parts = value.split_whitespace();
        return match (parts.next(), parts.next()) {
            (Some(js), Some(wasm)) => Some((js.to_string(), wasm.to_string())),
            _ => None,
        };
    }
    let manifest = root.join(".rusty").join("islands").join("manifest.json");
    let text = std::fs::read_to_string(&manifest).ok()?;
    println!("cargo:rerun-if-changed={}", manifest.display());
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let file = |k: &str| json[k].as_str().map(str::to_string);
    Some((file("js")?, file("wasm")?))
}

/// What an app may have beside `app/`: the route table depends on it when it is there.
const OPTIONAL_INPUTS: [&str; 3] = ["public", i18n::CONFIG_FILE, i18n::MESSAGES_DIR];

/// Which of the optional inputs (`public/`, `rusty.toml`, `messages/`) `root` has. `rusty`
/// passes it to cargo in `RUSTY_INPUTS`, so the build script runs again when one appears.
pub fn optional_inputs(root: &Path) -> String {
    let present: Vec<&str> = OPTIONAL_INPUTS
        .into_iter()
        .filter(|name| root.join(name).exists())
        .collect();
    present.join(" ")
}

/// Tells cargo to watch the optional inputs. Cargo takes a watched file that is missing for a
/// changed one, which compiles the app on every build. Under `rusty` a missing one is left
/// out (`RUSTY_INPUTS` changes when it appears); a plain `cargo build` has to keep it.
fn watch_optional(root: &Path) {
    println!("cargo:rerun-if-env-changed=RUSTY_INPUTS");
    let tracked = std::env::var_os("RUSTY_INPUTS").is_some();
    for name in OPTIONAL_INPUTS {
        if !tracked || root.join(name).exists() {
            println!("cargo:rerun-if-changed={name}");
        }
    }
}

/// Under `rusty dev` (`RUSTY_SKIP_CDYLIB`), leaves the app's `cdylib` unlinked: only the Worker
/// build uses it, cargo cannot build a library without one of its crate types, and linking it
/// is about a fifth of a rebuild. `cc -dumpversion` prints its version and does nothing else.
fn skip_cdylib_link() {
    println!("cargo:rerun-if-env-changed=RUSTY_SKIP_CDYLIB");
    let set = |name: &str| std::env::var_os(name).is_some();
    // A linker of the project's own may not know the flag.
    let own_linker = set("RUSTC_LINKER")
        || std::env::var("CARGO_ENCODED_RUSTFLAGS").is_ok_and(|f| f.contains("linker"));
    if set("RUSTY_SKIP_CDYLIB") && set("CARGO_CFG_UNIX") && !own_linker {
        println!("cargo:rustc-cdylib-link-arg=-dumpversion");
    }
}

/// `RUSTY-E179` when the `rusty` command running this build is not of this version.
///
/// `cli` is its `RUSTY_CLI_VERSION`. A command from before that variable existed is known by
/// the assets it announces (`announces`: `RUSTY_ISLANDS`, `RUSTY_JS` or `RUSTY_IMAGES` is set).
/// It would leave out what it does not know of. Plain cargo sets none of them.
fn cli_mismatch(cli: Option<&str>, announces: bool) -> Option<BuildError> {
    if cli == Some(VERSION) || (cli.is_none() && !announces) {
        return None;
    }
    let install = if is_release(VERSION) {
        format!("`cargo install --locked --git {REPOSITORY} --tag v{VERSION} rusty-cli`")
    } else {
        "`cargo install --locked --git <url> --rev <commit> rusty-cli` with the url and commit of `rusty` in Cargo.lock (`--path <checkout>/crates/rusty-cli` for a path dependency)".to_string()
    };
    // 0.1.0 was never released: an app cannot move to it.
    let pin = cli.map(|cli| {
        let pin = if is_release(cli) {
            format!("`tag = \"v{cli}\"`")
        } else {
            "`rev = \"<commit>\"`, the commit `rusty --version` prints".to_string()
        };
        format!(". Or move the app to the command's version: set `rusty` (also under [dev-dependencies]) and `rusty-build` in Cargo.toml to {pin}")
    });
    let (cli, pin) = (cli.unwrap_or("0.1.0 or older"), pin.unwrap_or_default());
    Some(err(
        "RUSTY-E179",
        "Cargo.toml",
        0,
        format!("this app uses Rusty {VERSION}, but the `rusty` command building it is {cli}; they must be the same version. Install the matching command: {install}{pin}"),
    ))
}

/// For `build.rs`: scans the crate's `app/` and writes `$OUT_DIR/rusty_routes.rs`.
///
/// On a routing error it prints the error (with its `RUSTY-Exxx` code) and exits
/// with status 1, which fails the build.
pub fn generate() {
    let root = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR")
            .expect("rusty-build: run from build.rs (CARGO_MANIFEST_DIR)"),
    );
    let out =
        PathBuf::from(std::env::var("OUT_DIR").expect("rusty-build: run from build.rs (OUT_DIR)"));
    println!("cargo:rerun-if-changed=app");
    watch_optional(&root);
    skip_cdylib_link();
    println!("cargo:rerun-if-env-changed=RUSTY_CLI_VERSION");
    let mismatch = cli_mismatch(
        std::env::var("RUSTY_CLI_VERSION").ok().as_deref(),
        ["RUSTY_ISLANDS", "RUSTY_JS", "RUSTY_IMAGES"]
            .iter()
            .any(|name| std::env::var_os(name).is_some()),
    );
    let scanned = mismatch.map_or_else(|| scan(&root), Err).map(|mut scan| {
        if let Ok(name) = std::env::var("CARGO_PKG_NAME") {
            scan.name = name;
        }
        scan.description = std::env::var("CARGO_PKG_DESCRIPTION").unwrap_or_default();
        scan.islands = island_assets(&root);
        scan.js = js_entries(&root);
        scan.images = image_entries(&root, &scan.public);
        scan
    });
    match scanned.map(|scan| (codegen(&scan), route_table(&scan))) {
        Ok((code, table)) => {
            // The route table `href!` reads while this crate compiles.
            let table_file = out.join("rusty_routes.txt");
            if let Err(e) = std::fs::write(&table_file, table) {
                eprintln!(
                    "error: [RUSTY-E099] cannot write {}: {e}",
                    table_file.display()
                );
                std::process::exit(1);
            }
            let target = out.join("rusty_routes.rs");
            if let Err(e) = std::fs::write(&target, code) {
                eprintln!("error: [RUSTY-E099] cannot write {}: {e}", target.display());
                std::process::exit(1);
            }
        }
        Err(e) => {
            // `rusty dev`/`rusty build` parse the first line into a coded diagnostic.
            eprintln!("error: {e}");
            eprintln!("  hint: {}", e.hint());
            eprintln!("  docs: {}", e.docs());
            println!("cargo:warning={e}");
            std::process::exit(1);
        }
    }
}

/// Scans `root/app` and `root/public`.
pub fn scan(root: &Path) -> Result<Scan, BuildError> {
    let app = root.join("app");
    if !app.is_dir() {
        return Err(err(
            "RUSTY-E001",
            "app/",
            0,
            "no app/ directory: create app/page.rs with `pub fn page() -> View`",
        ));
    }
    let mut scan = Scan {
        name: root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "app".into()),
        ..Scan::default()
    };
    let llms = app.join("llms.txt");
    if llms.is_file() {
        scan.llms_extra = Some(
            std::fs::read_to_string(&llms)
                .map_err(|e| err("RUSTY-E099", "app/llms.txt", 0, format!("cannot read: {e}")))?,
        );
    }
    walk_files(root, &app, &mut scan.files);
    let public = root.join("public");
    if public.is_dir() {
        walk_files(root, &public, &mut scan.public);
    }
    scan.files.sort();
    scan.public.sort();
    scan_dir(root, &app, &[], &[], None, None, &mut scan)?;

    // Root-only special files.
    let abs = app.join("not_found.rs");
    if abs.is_file() {
        let sig = find_fn(&abs, "app/not_found.rs", "page", &[0, 1])?.unwrap_or(FnSig {
            is_async: false,
            args: 0,
        });
        scan.not_found = Some((sig, abs));
    }
    let abs = app.join("middleware.rs");
    if abs.is_file() {
        scan.middleware = scan_middleware(&abs)?;
    }
    scan.error = scan
        .errors
        .get("app/error.rs")
        .map(|e| (e.sig.clone(), e.abs.clone()));

    // Two files claiming the same URL pattern.
    let mut seen: BTreeMap<String, &Route> = BTreeMap::new();
    for route in &scan.routes {
        let key: String = route
            .path
            .split('/')
            .map(|s| {
                if s.starts_with(':') {
                    ":"
                } else if s.starts_with('*') {
                    "*"
                } else {
                    s
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        if let Some(other) = seen.get(&key) {
            return Err(err(
                "RUSTY-E005",
                &route.file,
                0,
                format!(
                    "route `{}` conflicts with `{}` from {}; rename one of the folders",
                    route.path, other.path, other.file
                ),
            ));
        }
        seen.insert(key, route);
    }
    scan.routes
        .sort_by(|a, b| a.path.cmp(&b.path).then(a.file.cmp(&b.file)));
    typed::check_params_types(&scan)?;
    scan.i18n = i18n::load_config(root)?;
    if let Some(config) = &scan.i18n {
        i18n::check_routes(config, &scan.routes)?;
        // Checked here so a broken catalog fails the build even before a `t!` reads it.
        i18n::load_catalogs(config)?;
    }
    Ok(scan)
}

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk_files(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    url: &[String],
    layouts: &[String],
    error: Option<&str>,
    og: Option<&str>,
    scan: &mut Scan,
) -> Result<(), BuildError> {
    let middleware = dir.join("middleware.rs");
    if dir != root.join("app") && middleware.is_file() {
        return Err(err(
                "RUSTY-E110",
                &rel_of(root, &middleware),
                0,
                "middleware.rs only works at the root (app/middleware.rs); move it there and \
                 limit it to this section with `pub const MATCHER: &[&str] = &[\"/section\", \"/section/*rest\"];`",
        ));
    }
    let mut layouts = layouts.to_vec();
    let layout = dir.join("layout.rs");
    if layout.is_file() {
        let rel = rel_of(root, &layout);
        let sig = find_fn(&layout, &rel, "layout", &[1, 2])?.unwrap_or(FnSig {
            is_async: false,
            args: 1,
        });
        if let Some(meta) = find_fn(&layout, &rel, "metadata", &[0, 1])? {
            scan.layout_metadata.insert(rel.clone(), meta);
        }
        scan.layouts.insert(rel.clone(), (sig, layout.clone()));
        scan.layout_entries.insert(
            rel.clone(),
            LayoutEntry {
                path: url_path(url),
                params: url_params(url),
                parents: layouts.clone(),
            },
        );
        layouts.push(rel);
    }
    let mut error = error.map(str::to_string);
    let error_file = dir.join("error.rs");
    if error_file.is_file() {
        let rel = rel_of(root, &error_file);
        let sig = find_fn(&error_file, &rel, "page", &[1, 2])?.unwrap_or(FnSig {
            is_async: false,
            args: 1,
        });
        scan.errors.insert(
            rel.clone(),
            ErrorFile {
                sig,
                abs: error_file,
                layouts: layouts.clone(),
            },
        );
        error = Some(rel);
    }

    let page = dir.join("page.rs");
    let route = dir.join("route.rs");
    if page.is_file() && route.is_file() {
        return Err(err(
            "RUSTY-E006",
            &rel_of(root, &route),
            0,
            format!(
                "{} and route.rs are in the same folder; a URL is either a page or an API route",
                rel_of(root, &page)
            ),
        ));
    }
    let path = url_path(url);
    let params = url_params(url);

    let mut og = og.map(str::to_string);
    let og_file = dir.join("opengraph_image.rs");
    if og_file.is_file() {
        let rel = rel_of(root, &og_file);
        if url.last().is_some_and(|s| s.starts_with('*')) {
            return Err(err(
                "RUSTY-E167",
                &rel,
                0,
                "opengraph_image.rs cannot be in a catch-all folder `[...name]`: its URL would follow the catch-all; put it in the folder above",
            ));
        }
        let sig = match find_fn(&og_file, &rel, "image", &[0, 1])? {
            Some(sig) => sig,
            None if parses(&og_file) => {
                return Err(err(
                    "RUSTY-E166",
                    &rel,
                    1,
                    "missing `pub fn image(req: &Request) -> View` returning the SVG markup of the image",
                ));
            }
            None => FnSig {
                is_async: false,
                args: 0,
            },
        };
        let size = find_const(&og_file, &rel, "SIZE")?;
        let mut og_url = url.to_vec();
        og_url.push("opengraph-image".into());
        let og_path = url_path(&og_url);
        scan.routes.push(Route {
            path: og_path.clone(),
            kind: Kind::Api,
            file: rel,
            abs: og_file.clone(),
            params: params.clone(),
            layouts: Vec::new(),
            page: None,
            methods: vec![("GET".into(), sig.clone())],
            metadata: None,
            error: None,
            cache: CacheConsts::default(),
            actions: Vec::new(),
            static_params: None,
            og_image: None,
            og: Some(OgFile { sig, size }),
            params_types: Vec::new(),
        });
        og = Some(og_path);
    }

    if page.is_file() {
        let rel = rel_of(root, &page);
        let sig = find_fn(&page, &rel, "page", &[0, 1, 2])?;
        let sig = match sig {
            Some(s) => s,
            None if parses(&page) => {
                return Err(err(
                    "RUSTY-E002",
                    &rel,
                    1,
                    "missing `pub fn page() -> View` (or `pub async fn page(req: &Request) -> View`)",
                ));
            }
            None => FnSig {
                is_async: false,
                args: 0,
            },
        };
        let metadata = find_fn(&page, &rel, "metadata", &[0, 1])?;
        let cache = CacheConsts {
            revalidate: find_const(&page, &rel, "REVALIDATE")?,
            dynamic: find_const(&page, &rel, "DYNAMIC")?,
        };
        let actions = find_actions(&page, &rel)?;
        let params_types = find_params_types(&page)?;
        let static_params = find_static_params(&page, &rel, !params.is_empty())?;
        scan.routes.push(Route {
            path: path.clone(),
            kind: Kind::Page,
            file: rel,
            abs: page.clone(),
            params: params.clone(),
            layouts: layouts.clone(),
            page: Some(sig),
            methods: Vec::new(),
            metadata,
            error: error.clone(),
            cache,
            actions,
            params_types,
            static_params,
            og_image: og.clone(),
            og: None,
        });
    }
    if route.is_file() {
        let rel = rel_of(root, &route);
        let mut methods = Vec::new();
        for m in METHODS {
            if let Some(sig) = find_fn(&route, &rel, m, &[0, 1])? {
                methods.push((m.to_string(), sig));
            }
        }
        if methods.is_empty() && parses(&route) {
            return Err(err(
                "RUSTY-E003",
                &rel,
                1,
                "route.rs exports no handlers: add `pub async fn GET(req: Request) -> Response` (or POST, PUT, PATCH, DELETE)",
            ));
        }
        if let Some(line) = fn_line(&route, "generate_static_params") {
            return Err(err(
                "RUSTY-E120",
                &rel,
                line,
                "`generate_static_params` belongs in a dynamic page.rs; route.rs URLs are not prerendered",
            ));
        }
        scan.routes.push(Route {
            path,
            kind: Kind::Api,
            file: rel,
            abs: route.clone(),
            params,
            layouts: Vec::new(),
            page: None,
            methods,
            metadata: None,
            error: None,
            cache: CacheConsts::default(),
            actions: Vec::new(),
            params_types: Vec::new(),
            static_params: None,
            og_image: None,
            og: None,
        });
    }

    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| err("RUSTY-E099", &rel_of(root, dir), 0, e.to_string()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();
    for sub in subdirs {
        let name = sub
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name.starts_with('_') || name.starts_with('.') {
            continue;
        }
        let rel = rel_of(root, &sub);
        if url.last().is_some_and(|s| s.starts_with('*')) {
            return Err(err(
                "RUSTY-E007",
                &rel,
                0,
                "a catch-all folder `[...name]` must be the last segment of a route",
            ));
        }
        let mut next = url.to_vec();
        if name.starts_with('(') && name.ends_with(')') {
            // Route group: not part of the URL.
        } else if let Some(inner) = name.strip_prefix("[...").and_then(|n| n.strip_suffix(']')) {
            check_ident(inner, &rel)?;
            next.push(format!("*{inner}"));
        } else if let Some(inner) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
            check_ident(inner, &rel)?;
            next.push(format!(":{inner}"));
        } else {
            if !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '~'))
            {
                return Err(err(
                    "RUSTY-E008",
                    &rel,
                    0,
                    format!(
                        "folder name `{name}` is not a valid URL segment; use letters, digits, `-`, `.`, \
                         `[param]`, `[...rest]` or `(group)`"
                    ),
                ));
            }
            next.push(name);
        }
        scan_dir(
            root,
            &sub,
            &next,
            &layouts,
            error.as_deref(),
            og.as_deref(),
            scan,
        )?;
    }
    Ok(())
}

fn url_path(url: &[String]) -> String {
    if url.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", url.join("/"))
    }
}

fn url_params(url: &[String]) -> Vec<String> {
    url.iter()
        .filter_map(|s| s.strip_prefix(':').or_else(|| s.strip_prefix('*')))
        .map(str::to_string)
        .collect()
}

fn check_ident(name: &str, rel: &str) -> Result<(), BuildError> {
    let ok = !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(err(
            "RUSTY-E008",
            rel,
            0,
            format!("`[{name}]`: dynamic segment names must be identifiers like `[slug]`"),
        ))
    }
}

fn parses(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|src| syn::parse_file(&src).is_ok())
}

/// Finds `pub [async] fn <name>(..)`. Returns `Ok(None)` if absent, or if the file
/// does not parse (then rustc reports the syntax error with a precise location).
fn find_fn(
    path: &Path,
    rel: &str,
    name: &str,
    arities: &[usize],
) -> Result<Option<FnSig>, BuildError> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| err("RUSTY-E099", rel, 0, format!("cannot read: {e}")))?;
    let Ok(file) = syn::parse_file(&src) else {
        return Ok(None);
    };
    for item in file.items {
        let syn::Item::Fn(f) = item else { continue };
        if f.sig.ident != name {
            continue;
        }
        let line = f.sig.ident.span().start().line;
        if !matches!(f.vis, syn::Visibility::Public(_)) {
            return Err(err(
                "RUSTY-E004",
                rel,
                line,
                format!("`fn {name}` must be public: write `pub fn {name}`"),
            ));
        }
        let args = f.sig.inputs.len();
        if !arities.contains(&args) {
            let expected = match name {
                "page" if rel.ends_with("error.rs") => {
                    "`page(err: &Error)` or `page(req: &Request, err: &Error)`"
                }
                "page" => "`page()`, `page(req: &Request)`, `page(params: routes::…::XParams)` or `page(req: &Request, params: routes::…::XParams)`",
                "layout" => "`layout(children: View)` or `layout(req: &Request, children: View)`",
                "metadata" => "`metadata()` or `metadata(req: &Request)`",
                "middleware" => "`middleware(req: &Request)`",
                _ => "no arguments or `(req: Request)`",
            };
            return Err(err(
                "RUSTY-E009",
                rel,
                line,
                format!("`{name}` takes {args} argument(s); expected {expected}"),
            ));
        }
        return Ok(Some(FnSig {
            is_async: f.sig.asyncness.is_some(),
            args,
        }));
    }
    Ok(None)
}

/// The generated params structs (`…Params`, by their last path segment) that `page` and
/// `metadata` take, with the line of each. A file that does not parse has none.
fn find_params_types(path: &Path) -> Result<Vec<(String, usize)>, BuildError> {
    let Ok(src) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    let Ok(file) = syn::parse_file(&src) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in file.items {
        let syn::Item::Fn(f) = item else { continue };
        if f.sig.ident != "page" && f.sig.ident != "metadata" {
            continue;
        }
        for input in &f.sig.inputs {
            let syn::FnArg::Typed(t) = input else {
                continue;
            };
            let syn::Type::Path(tp) = &*t.ty else {
                continue;
            };
            let Some(last) = tp.path.segments.last() else {
                continue;
            };
            let name = last.ident.to_string();
            // Only paths through the generated module count: `routes::…::XParams`,
            // `crate::routes::…`, or a bare `XParams` imported from it.
            let through_routes =
                tp.path.segments.iter().any(|s| s.ident == "routes") || tp.path.segments.len() == 1;
            if name.ends_with("Params") && name.len() > "Params".len() && through_routes {
                out.push((name, last.ident.span().start().line));
            }
        }
    }
    Ok(out)
}

/// The line of a top-level `fn <name>` in `path`, if it has one (and parses).
fn fn_line(path: &Path, name: &str) -> Option<usize> {
    let src = std::fs::read_to_string(path).ok()?;
    let file = syn::parse_file(&src).ok()?;
    file.items.iter().find_map(|item| match item {
        syn::Item::Fn(f) if f.sig.ident == name => Some(f.sig.ident.span().start().line),
        _ => None,
    })
}

/// `pub [async] fn generate_static_params() -> Vec<Params>` in a `page.rs`. It must be
/// public, take no arguments and sit in a dynamic route (`RUSTY-E120`).
fn find_static_params(path: &Path, rel: &str, dynamic: bool) -> Result<Option<FnSig>, BuildError> {
    const NAME: &str = "generate_static_params";
    let src = std::fs::read_to_string(path)
        .map_err(|e| err("RUSTY-E099", rel, 0, format!("cannot read: {e}")))?;
    let Ok(file) = syn::parse_file(&src) else {
        return Ok(None);
    };
    for item in file.items {
        let (ident, found) = match &item {
            syn::Item::Fn(f) => (&f.sig.ident, None),
            syn::Item::Const(c) => (&c.ident, Some("a const")),
            syn::Item::Static(st) => (&st.ident, Some("a static")),
            _ => continue,
        };
        if ident != NAME {
            continue;
        }
        let line = ident.span().start().line;
        let bad = |message: String| Err(err("RUSTY-E120", rel, line, message));
        if let Some(kind) = found {
            return bad(format!(
                "`{NAME}` must be a function (found {kind}): write `pub fn {NAME}() -> Vec<rusty::Params>`"
            ));
        }
        let syn::Item::Fn(f) = &item else { continue };
        if !matches!(f.vis, syn::Visibility::Public(_)) {
            return bad(format!("`fn {NAME}` must be public: write `pub fn {NAME}`"));
        }
        if !f.sig.inputs.is_empty() {
            return bad(format!(
                "`{NAME}` takes {} argument(s); it takes none: `pub fn {NAME}() -> Vec<rusty::Params>`",
                f.sig.inputs.len()
            ));
        }
        if !f.sig.generics.params.is_empty() {
            return bad(format!("`{NAME}` cannot be generic"));
        }
        if !dynamic {
            return bad(format!(
                "`{NAME}` lists the params of a dynamic route (`[slug]`, `[...rest]`); this page has none, so remove it"
            ));
        }
        return Ok(Some(FnSig {
            is_async: f.sig.asyncness.is_some(),
            args: 0,
        }));
    }
    Ok(None)
}

/// The Server Actions of a `page.rs`: `pub [async] fn action(..)` and every fn marked
/// `#[action]` / `#[rusty::action]`. Each must be `pub` (`RUSTY-E004`) and take no argument
/// or `req: &Request` (`RUSTY-E009`); the attribute takes nothing or `csrf = <bool>`
/// (`RUSTY-E019`). A file that does not parse has none (rustc reports the syntax error).
fn find_actions(path: &Path, rel: &str) -> Result<Vec<ActionSig>, BuildError> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| err("RUSTY-E099", rel, 0, format!("cannot read: {e}")))?;
    let Ok(file) = syn::parse_file(&src) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in file.items {
        let syn::Item::Fn(f) = item else { continue };
        let attr = f.attrs.iter().find(|a| {
            a.path()
                .segments
                .last()
                .is_some_and(|seg| seg.ident == "action")
        });
        let func = f.sig.ident.to_string();
        if attr.is_none() && func != "action" {
            continue;
        }
        let line = f.sig.ident.span().start().line;
        if !matches!(f.vis, syn::Visibility::Public(_)) {
            return Err(err(
                "RUSTY-E004",
                rel,
                line,
                format!("`fn {func}` is a Server Action and must be public: write `pub async fn {func}`"),
            ));
        }
        let args = f.sig.inputs.len();
        if args > 1 {
            return Err(err(
                "RUSTY-E009",
                rel,
                line,
                format!("`{func}` takes {args} argument(s); a Server Action takes `()` or `(req: &Request)`"),
            ));
        }
        let csrf = match attr {
            None => true,
            Some(a) => action_csrf(a).ok_or_else(|| {
                err(
                    "RUSTY-E019",
                    rel,
                    a.path()
                        .segments
                        .last()
                        .map_or(line, |s| s.ident.span().start().line),
                    format!("`#[action]` on `{func}` takes no arguments or `csrf = false`"),
                )
            })?,
        };
        out.push(ActionSig {
            name: if func == "action" {
                String::new()
            } else {
                func.clone()
            },
            func,
            sig: FnSig {
                is_async: f.sig.asyncness.is_some(),
                args,
            },
            csrf,
        });
    }
    Ok(out)
}

/// The `csrf` setting of an `#[action]` / `#[action(csrf = <bool>)]` attribute.
fn action_csrf(attr: &syn::Attribute) -> Option<bool> {
    match &attr.meta {
        syn::Meta::Path(_) => Some(true),
        syn::Meta::List(list) => {
            let nv: syn::MetaNameValue = syn::parse2(list.tokens.clone()).ok()?;
            match (&nv.value, nv.path.is_ident("csrf")) {
                (
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Bool(b),
                        ..
                    }),
                    true,
                ) => Some(b.value),
                _ => None,
            }
        }
        syn::Meta::NameValue(_) => None,
    }
}

/// The methods a route answers, as listed in the route table.
fn route_methods(route: &Route) -> Vec<String> {
    match route.kind {
        Kind::Page if route.actions.is_empty() => vec!["GET".into(), "HEAD".into()],
        Kind::Page => vec!["GET".into(), "HEAD".into(), "POST".into()],
        Kind::Api => route.methods.iter().map(|(m, _)| m.clone()).collect(),
    }
}

/// Whether `path` exports the cache constant `name` (`REVALIDATE` or `DYNAMIC`). It must
/// be a `pub const`; anything else named so is `RUSTY-E090`. A file that does not parse
/// reports `false` (rustc reports the syntax error).
fn find_const(path: &Path, rel: &str, name: &str) -> Result<bool, BuildError> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| err("RUSTY-E099", rel, 0, format!("cannot read: {e}")))?;
    let Ok(file) = syn::parse_file(&src) else {
        return Ok(false);
    };
    let example = match name {
        "REVALIDATE" => "`pub const REVALIDATE: Option<u64> = Some(60);`",
        "SIZE" => "`pub const SIZE: (u32, u32) = (1200, 630);`",
        _ => "`pub const DYNAMIC: rusty::cache::Dynamic = rusty::cache::Dynamic::ForceStatic;`",
    };
    for item in file.items {
        let (ident, public, kind) = match &item {
            syn::Item::Const(c) => (
                &c.ident,
                matches!(c.vis, syn::Visibility::Public(_)),
                "a private const",
            ),
            syn::Item::Static(st) => (&st.ident, false, "a static"),
            syn::Item::Fn(f) => (&f.sig.ident, false, "a fn"),
            _ => continue,
        };
        if ident != name {
            continue;
        }
        if !public {
            return Err(err(
                "RUSTY-E090",
                rel,
                ident.span().start().line,
                format!("`{name}` must be a `pub const` (found {kind}): write {example}"),
            ));
        }
        return Ok(true);
    }
    Ok(false)
}

/// Reads `app/middleware.rs`: its `middleware` function (`RUSTY-E111` when missing) and
/// `MATCHER` (`RUSTY-E112` unless a `pub const` list of valid route patterns).
/// Returns `None` when the file does not parse (rustc reports the syntax error).
fn scan_middleware(abs: &Path) -> Result<Option<MiddlewareFile>, BuildError> {
    let rel = "app/middleware.rs";
    let sig = match find_fn(abs, rel, "middleware", &[1])? {
        Some(sig) => sig,
        None if parses(abs) => {
            return Err(err(
                "RUSTY-E111",
                rel,
                1,
                "missing `pub fn middleware(req: &Request) -> Next` (or `pub async fn middleware(req: &Request) -> Result<Next>`)",
            ));
        }
        None => return Ok(None),
    };
    let src = std::fs::read_to_string(abs)
        .map_err(|e| err("RUSTY-E099", rel, 0, format!("cannot read: {e}")))?;
    let Ok(file) = syn::parse_file(&src) else {
        return Ok(None);
    };
    let mut matcher = None;
    for item in &file.items {
        let (ident, line) = match item {
            syn::Item::Const(c) => (&c.ident, c.ident.span().start().line),
            syn::Item::Static(st) => (&st.ident, st.ident.span().start().line),
            _ => continue,
        };
        if ident != "MATCHER" {
            continue;
        }
        let bad = |why: String| err("RUSTY-E112", rel, line, why);
        let syn::Item::Const(c) = item else {
            return Err(bad("`MATCHER` must be a `pub const`, not a static".into()));
        };
        if !matches!(c.vis, syn::Visibility::Public(_)) {
            return Err(bad(
                "`MATCHER` must be public: write `pub const MATCHER`".into()
            ));
        }
        let syn::Expr::Reference(r) = &*c.expr else {
            return Err(bad(
                "`MATCHER` must be a list of string literals: `pub const MATCHER: &[&str] = &[\"/admin\", \"/admin/*rest\"];`".into(),
            ));
        };
        let syn::Expr::Array(array) = &*r.expr else {
            return Err(bad(
                "`MATCHER` must be a list of string literals: `&[\"/admin\", \"/admin/*rest\"]`"
                    .into(),
            ));
        };
        let mut patterns = Vec::new();
        for elem in &array.elems {
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(lit),
                ..
            }) = elem
            else {
                return Err(bad(
                    "every `MATCHER` entry must be a string literal like \"/admin/*rest\"".into(),
                ));
            };
            let pattern = lit.value();
            check_matcher_pattern(&pattern).map_err(|why| {
                err(
                    "RUSTY-E112",
                    rel,
                    lit.span().start().line,
                    format!("`MATCHER` entry {pattern:?}: {why}"),
                )
            })?;
            patterns.push(pattern);
        }
        matcher = Some(patterns);
    }
    Ok(Some(MiddlewareFile {
        sig,
        abs: abs.to_path_buf(),
        matcher,
    }))
}

/// A `MATCHER` entry uses the route syntax: `/`, `/admin`, `/u/:id`, `/admin/*rest`.
fn check_matcher_pattern(pattern: &str) -> Result<(), String> {
    if !pattern.starts_with('/') {
        return Err("patterns start with `/`".into());
    }
    let segments: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    for (i, seg) in segments.iter().enumerate() {
        let name = seg.strip_prefix(':').or_else(|| seg.strip_prefix('*'));
        if let Some(name) = name {
            let ident = name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !ident {
                return Err(format!(
                    "`{seg}`: parameter names must be identifiers like `:id` or `*rest`"
                ));
            }
            if seg.starts_with('*') && i + 1 != segments.len() {
                return Err(format!("`{seg}`: a catch-all must be the last segment"));
            }
        } else if seg.contains(['?', '#', '*', '(', ')', '[', ']']) {
            return Err(format!(
                "`{seg}`: use the route syntax (`/admin`, `/u/:id`, `/admin/*rest`), not a regex or a folder name"
            ));
        }
    }
    Ok(())
}

/// The route table served at `/_rusty/routes.json` and printed by `rusty routes --json`.
///
/// `{"app": name, "routes": [...], "not_found": file|null, "error": file|null,
/// "middleware": {"file", "matcher": [patterns]|null, "async"}|null}`. Each entry has
/// `path` (pattern), `kind` (`page`, `route` or `layout`), `methods`, `params`, `file`, `layouts`
/// (the chain that wraps it, outermost first) and `async`. Sorted by path, layouts first.
pub fn routes_json(scan: &Scan) -> String {
    use serde_json::{json, Value};
    let mut entries: Vec<(String, u8, Value)> = Vec::new();
    for (file, entry) in &scan.layout_entries {
        let is_async = scan.layouts.get(file).is_some_and(|(sig, _)| sig.is_async);
        entries.push((
            entry.path.clone(),
            0,
            json!({
                "path": entry.path,
                "kind": "layout",
                "methods": [],
                "params": entry.params,
                "file": file,
                "layouts": entry.parents,
                "async": is_async,
            }),
        ));
    }
    for route in &scan.routes {
        let methods = route_methods(route);
        let (kind, rank, is_async) = match route.kind {
            Kind::Page => ("page", 1, route.page.as_ref().is_some_and(|s| s.is_async)),
            Kind::Api => ("route", 2, route.methods.iter().any(|(_, s)| s.is_async)),
        };
        let mut entry = json!({
            "path": route.path,
            "kind": kind,
            "methods": methods,
            "params": route.params,
            "file": route.file,
            "layouts": route.layouts,
            "async": is_async,
        });
        if route.static_params.is_some() {
            entry["static_params"] = json!(true);
        }
        if !route.actions.is_empty() {
            // The fn names; `action` is a plain POST, the others `POST ?/<name>`.
            entry["actions"] = json!(route.actions.iter().map(|a| &a.func).collect::<Vec<_>>());
        }
        entries.push((route.path.clone(), rank, entry));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let special = |f: &Option<(FnSig, PathBuf)>, name: &str| {
        f.as_ref()
            .map(|_| Value::String(format!("app/{name}")))
            .unwrap_or(Value::Null)
    };
    let mut table = json!({
        "app": scan.name,
        "routes": entries.into_iter().map(|(_, _, v)| v).collect::<Vec<_>>(),
        "not_found": special(&scan.not_found, "not_found.rs"),
        "error": special(&scan.error, "error.rs"),
        "middleware": scan.middleware.as_ref().map(|m| json!({
            "file": "app/middleware.rs",
            "matcher": m.matcher,
            "async": m.sig.is_async,
        })),
    });
    if let Some(config) = &scan.i18n {
        table["i18n"] = json!({
            "locales": config.locales,
            "default_locale": config.default_locale,
            "prefix_default": config.prefix_default,
        });
    }
    serde_json::to_string_pretty(&table).unwrap_or_default() + "\n"
}

/// The index served at `/llms.txt` (the llms.txt format): the docs, every page and every
/// API route, then the contents of `app/llms.txt` if the project has one.
pub fn llms_txt(scan: &Scan) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", scan.name);
    let summary = if scan.description.trim().is_empty() {
        "A Rusty app: Rust pages and API routes rendered on the server."
    } else {
        scan.description.trim()
    };
    let _ = writeln!(
        out,
        "> {summary} Every page is also served as Markdown: request it with `Accept: text/markdown`.\n"
    );
    out.push_str("## Docs\n\n");
    out.push_str(
        "- [AGENTS.md](/AGENTS.md): conventions, file layout, commands and the error index\n",
    );
    out.push_str("- [Route table](/_rusty/routes.json): every route with its methods, params, source file and layouts (under `rusty dev`, or with `RUSTY_EXPOSE_ROUTES=1`)\n");
    let pages: Vec<&Route> = scan
        .routes
        .iter()
        .filter(|r| r.kind == Kind::Page)
        .collect();
    if !pages.is_empty() {
        out.push_str("\n## Pages\n\n");
        for r in pages {
            if r.params.is_empty() {
                let _ = writeln!(out, "- [{0}]({0}): {1}", r.path, r.file);
            } else {
                let _ = writeln!(
                    out,
                    "- `{}`: {} (dynamic: replace {})",
                    r.path,
                    r.file,
                    r.params
                        .iter()
                        .map(|p| format!("`{p}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
    }
    let apis: Vec<&Route> = scan.routes.iter().filter(|r| r.kind == Kind::Api).collect();
    if !apis.is_empty() {
        out.push_str("\n## API\n\n");
        for r in apis {
            let methods: Vec<&str> = r.methods.iter().map(|(m, _)| m.as_str()).collect();
            let _ = writeln!(out, "- `{} {}`: {}", methods.join(", "), r.path, r.file);
        }
    }
    if let Some(config) = &scan.i18n {
        out.push_str("\n## Locales\n\n");
        for l in &config.locales {
            let prefix = if *l == config.default_locale && !config.prefix_default {
                "/".to_string()
            } else {
                format!("/{l}/")
            };
            let default = if *l == config.default_locale {
                " (default)"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "- `{l}`{default}: every page under `{prefix}`; this index with its links: [{}llms.txt]({}llms.txt)",
                prefix, prefix
            );
        }
    }
    if let Some(extra) = scan.llms_extra.as_deref().filter(|e| !e.trim().is_empty()) {
        out.push('\n');
        out.push_str(extra.trim_end());
        out.push('\n');
    }
    out
}

fn str_list(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|s| format!("{s:?}")).collect();
    format!("&[{}]", inner.join(", "))
}

fn call(module: &str, func: &str, sig: &FnSig, args: &[&str]) -> String {
    // `args` holds the full argument list; take the last `sig.args` of them.
    let used = &args[args.len() - sig.args.min(args.len())..];
    let mut s = format!("{module}::{func}({})", used.join(", "));
    if sig.is_async {
        s.push_str(".await");
    }
    s
}

/// A call whose arguments are built with `rusty::FromRequest` (`&Request` or a generated
/// params struct), so `page(req: &Request)` and `page(params: SlugParams)` both work.
fn call_from_req(module: &str, func: &str, sig: &FnSig) -> String {
    let args = vec!["::rusty::FromRequest::from_request(req)?"; sig.args];
    let mut s = format!("{module}::{func}({})", args.join(", "));
    if sig.is_async {
        s.push_str(".await");
    }
    s
}

/// Writes one layout call: `view` (the children) goes in with the layout's boundary
/// markers (see `rusty::nav`), and comes out wrapped in the layout.
fn wrap_layout(fns: &mut String, indent: &str, file: &str, module: &str, sig: &FnSig) {
    let _ = writeln!(
        fns,
        "{indent}let view = ::rusty::__private::layout_open({file:?}, view);"
    );
    let _ = writeln!(
        fns,
        "{indent}let view = ::rusty::__private::layout_close({file:?}, ::rusty::IntoPage::into_page({})?);",
        call(module, "layout", sig, &["req", "view"])
    );
}

/// Generates the Rust source included by `rusty::routes!()`.
pub fn codegen(scan: &Scan) -> String {
    let mut files: Vec<&PathBuf> = scan.routes.iter().map(|r| &r.abs).collect();
    files.extend(scan.layouts.values().map(|(_, abs)| abs));
    files.extend(scan.not_found.iter().map(|(_, abs)| abs));
    files.extend(scan.errors.values().map(|e| &e.abs));
    files.extend(scan.middleware.iter().map(|m| &m.abs));
    let mut modules: BTreeMap<PathBuf, String> = BTreeMap::new();
    for abs in files {
        let n = modules.len();
        modules
            .entry(abs.clone())
            .or_insert_with(|| format!("m{n}"));
    }
    let module_for = |path: &Path| -> String { modules[path].clone() };

    let mut fns = String::new();
    let mut handlers = String::new();
    let mut infos = String::new();
    let root_layout = scan.layouts.get("app/layout.rs");

    let error_index = |rel: &str| scan.errors.keys().position(|k| k == rel).unwrap_or(0);

    for (i, route) in scan.routes.iter().enumerate() {
        let module = module_for(&route.abs);
        let methods = route_methods(route);
        let is_async = match route.kind {
            Kind::Page => route.page.as_ref().is_some_and(|s| s.is_async),
            Kind::Api => route.methods.iter().any(|(_, s)| s.is_async),
        };
        let _ = writeln!(
            infos,
            "        ::rusty::RouteInfo {{ path: {:?}, kind: ::rusty::RouteKind::{}, file: {:?}, methods: {}, params: {}, layouts: {}, is_async: {}, static_params: {} }},",
            route.path,
            if route.kind == Kind::Page { "Page" } else { "Api" },
            route.file,
            str_list(&methods),
            str_list(&route.params),
            str_list(&route.layouts),
            is_async,
            route.static_params.is_some(),
        );
        match route.kind {
            Kind::Page => {
                let sig = route.page.clone().unwrap_or(FnSig {
                    is_async: false,
                    args: 0,
                });
                let _ = writeln!(fns, "    fn page{i}<'a>(req: &'a ::rusty::Request) -> ::rusty::BoxFuture<'a, ::rusty::Result<::rusty::View>> {{");
                let _ = writeln!(fns, "        ::std::boxed::Box::pin(async move {{");
                let _ = writeln!(
                    fns,
                    "            let view = ::rusty::IntoPage::into_page({})?;",
                    call_from_req(&module, "page", &sig)
                );
                for layout in route.layouts.iter().rev() {
                    let (lsig, labs) = &scan.layouts[layout];
                    let lmod = module_for(labs);
                    wrap_layout(&mut fns, "            ", layout, &lmod, lsig);
                }
                let _ = writeln!(
                    fns,
                    "            let _ = req;\n            Ok(view)\n        }})\n    }}"
                );
                let mut page = format!("::rusty::Page::new(page{i})");
                // The metadata chain: layouts outermost first, then the page.
                let chain: Vec<(String, &FnSig)> = route
                    .layouts
                    .iter()
                    .filter_map(|l| {
                        let sig = scan.layout_metadata.get(l)?;
                        Some((module_for(&scan.layouts[l].1), sig))
                    })
                    .collect();
                let page_meta = route.metadata.as_ref().map(|sig| (module.clone(), sig));
                if !chain.is_empty() || page_meta.is_some() || route.og_image.is_some() {
                    let _ = writeln!(fns, "    fn meta{i}<'a>(req: &'a ::rusty::Request) -> ::rusty::BoxFuture<'a, ::rusty::Result<::rusty::Metadata>> {{");
                    let _ = writeln!(fns, "        ::std::boxed::Box::pin(async move {{");
                    let _ = writeln!(fns, "            let meta = ::rusty::Metadata::default();");
                    for (m, sig) in &chain {
                        let _ = writeln!(
                            fns,
                            "            let meta = meta.merge(::rusty::IntoMetadata::into_metadata({})?);",
                            call(m, "metadata", sig, &["req"])
                        );
                    }
                    if let Some((m, sig)) = &page_meta {
                        let _ = writeln!(
                            fns,
                            "            let meta = meta.merge(::rusty::IntoMetadata::into_metadata({})?);",
                            call_from_req(m, "metadata", sig)
                        );
                    }
                    if let Some(og) = &route.og_image {
                        let _ = writeln!(
                            fns,
                            "            let meta = ::rusty::image::og_metadata(meta, {og:?}, req);"
                        );
                    }
                    let _ = writeln!(
                        fns,
                        "            let _ = req;\n            Ok(meta)\n        }})\n    }}"
                    );
                    let _ = write!(page, ".with_metadata(meta{i})");
                }
                if let Some(err) = &route.error {
                    let k = error_index(err);
                    let _ = write!(page, ".with_error(error_page{k}, error_section{k})");
                }
                if let Some(sig) = &route.static_params {
                    let _ = writeln!(fns, "    fn static_params{i}() -> ::rusty::BoxFuture<'static, ::rusty::Result<::std::vec::Vec<::rusty::Params>>> {{");
                    let _ = writeln!(
                        fns,
                        "        ::std::boxed::Box::pin(async move {{ ::rusty::IntoStaticParams::into_static_params({}) }})\n    }}",
                        call(&module, "generate_static_params", sig, &[])
                    );
                    let _ = write!(page, ".with_static_params(static_params{i})");
                }
                if route.static_params.is_some() && !route.cache.revalidate && !route.cache.dynamic
                {
                    // Listed params make the page static: cached until revalidated.
                    let _ = write!(
                        page,
                        ".with_cache(::rusty::cache::Policy::new(::std::option::Option::None, ::rusty::cache::Dynamic::ForceStatic))"
                    );
                } else if route.cache.revalidate || route.cache.dynamic {
                    let revalidate = if route.cache.revalidate {
                        format!("{module}::REVALIDATE")
                    } else {
                        "::std::option::Option::None".to_string()
                    };
                    let dynamic = if route.cache.dynamic {
                        format!("{module}::DYNAMIC")
                    } else {
                        "::rusty::cache::Dynamic::Auto".to_string()
                    };
                    let _ = write!(
                        page,
                        ".with_cache(::rusty::cache::Policy::new({revalidate}, {dynamic}))"
                    );
                }
                if !route.actions.is_empty() {
                    let mut entries = Vec::new();
                    for (k, a) in route.actions.iter().enumerate() {
                        let _ = writeln!(fns, "    fn action{i}_{k}<'a>(req: &'a ::rusty::Request) -> ::rusty::BoxFuture<'a, ::rusty::Result<::rusty::ActionResult>> {{");
                        let _ = writeln!(
                            fns,
                            "        ::std::boxed::Box::pin(async move {{ let _ = req; ::rusty::IntoActionResult::into_action_result({}) }})\n    }}",
                            call(&module, &a.func, &a.sig, &["req"])
                        );
                        entries.push(format!(
                            "::rusty::Action {{ name: {:?}, run: action{i}_{k}, csrf: {} }}",
                            a.name, a.csrf
                        ));
                    }
                    let _ = writeln!(
                        fns,
                        "    static ACTIONS{i}: [::rusty::Action; {}] = [{}];",
                        entries.len(),
                        entries.join(", ")
                    );
                    let _ = write!(page, ".with_actions(&ACTIONS{i})");
                }
                let _ = writeln!(handlers, "            ::rusty::Handler::Page({page}),");
            }
            Kind::Api if route.og.is_some() => {
                let og = route.og.as_ref().expect("checked");
                let size = if og.size {
                    format!("{module}::SIZE")
                } else {
                    "::rusty::image::OG_SIZE".into()
                };
                let _ = writeln!(fns, "    fn api{i}_get(req: ::rusty::Request) -> ::rusty::BoxFuture<'static, ::rusty::Response> {{");
                let _ = writeln!(
                    fns,
                    "        ::std::boxed::Box::pin(async move {{\n            let view = ::rusty::IntoPage::into_page({});\n            ::rusty::image::og_image_response(&req, view, {size}).await\n        }})\n    }}",
                    call(&module, "image", &og.sig, &["&req"])
                );
                let _ = writeln!(
                    handlers,
                    "            ::rusty::Handler::Api(::std::vec![(::rusty::Method::Get, api{i}_get as ::rusty::ApiFn)]),"
                );
            }
            Kind::Api => {
                let mut entries = Vec::new();
                for (method, sig) in &route.methods {
                    let fname = format!("api{i}_{}", method.to_lowercase());
                    let _ = writeln!(fns, "    fn {fname}(req: ::rusty::Request) -> ::rusty::BoxFuture<'static, ::rusty::Response> {{");
                    let _ = writeln!(
                        fns,
                        "        ::std::boxed::Box::pin(async move {{ let _ = &req; ::rusty::IntoResponse::into_response({}) }})\n    }}",
                        call(&module, method, sig, &["req"])
                    );
                    let variant = match method.as_str() {
                        "GET" => "Get",
                        "POST" => "Post",
                        "PUT" => "Put",
                        "PATCH" => "Patch",
                        "DELETE" => "Delete",
                        "HEAD" => "Head",
                        _ => "Options",
                    };
                    entries.push(format!(
                        "(::rusty::Method::{variant}, {fname} as ::rusty::ApiFn)"
                    ));
                }
                let _ = writeln!(
                    handlers,
                    "            ::rusty::Handler::Api(::std::vec![{}]),",
                    entries.join(", ")
                );
            }
        }
    }

    let wrap_root = |fns: &mut String, indent: &str| {
        if let Some((lsig, labs)) = root_layout {
            wrap_layout(fns, indent, "app/layout.rs", &module_for(labs), lsig);
        }
    };

    let mut extra = format!(
        "\n            .with_llms_txt({:?})\n            .with_routes_json({:?})",
        llms_txt(scan),
        routes_json(scan)
    );
    if let Some((sig, abs)) = &scan.not_found {
        let module = module_for(abs);
        let _ = writeln!(fns, "    fn not_found<'a>(req: &'a ::rusty::Request) -> ::rusty::BoxFuture<'a, ::rusty::Result<::rusty::View>> {{");
        let _ = writeln!(fns, "        ::std::boxed::Box::pin(async move {{");
        let _ = writeln!(
            fns,
            "            let view = ::rusty::IntoPage::into_page({})?;",
            call(&module, "page", sig, &["req"])
        );
        wrap_root(&mut fns, "            ");
        let _ = writeln!(
            fns,
            "            let _ = req;\n            Ok(view)\n        }})\n    }}"
        );
        extra.push_str(".with_not_found(not_found)");
    }
    // Each error.rs: `error_pageK` wrapped in the layouts at or above its folder
    // (whole-page errors), `error_sectionK` bare (failed `<Suspense>` sections).
    for (k, (rel, file)) in scan.errors.iter().enumerate() {
        let module = module_for(&file.abs);
        for (name, wrapped) in [("error_page", true), ("error_section", false)] {
            let _ = writeln!(fns, "    fn {name}{k}<'a>(req: &'a ::rusty::Request, err: &'a ::rusty::Error) -> ::rusty::BoxFuture<'a, ::rusty::Result<::rusty::View>> {{");
            let _ = writeln!(fns, "        ::std::boxed::Box::pin(async move {{");
            let _ = writeln!(
                fns,
                "            let view = ::rusty::IntoPage::into_page({})?;",
                call(&module, "page", &file.sig, &["req", "err"])
            );
            if wrapped {
                for layout in file.layouts.iter().rev() {
                    let (lsig, labs) = &scan.layouts[layout];
                    wrap_layout(&mut fns, "            ", layout, &module_for(labs), lsig);
                }
            }
            let _ = writeln!(
                fns,
                "            let _ = (req, err);\n            Ok(view)\n        }})\n    }}"
            );
        }
        if rel == "app/error.rs" {
            let _ = write!(
                extra,
                ".with_error(error_page{k}).with_section_error(error_section{k})"
            );
        }
    }

    if let Some(mw) = &scan.middleware {
        let module = module_for(&mw.abs);
        let _ = writeln!(fns, "    fn middleware<'a>(req: &'a mut ::rusty::Request) -> ::rusty::BoxFuture<'a, ::rusty::Result<::rusty::Next>> {{");
        let _ = writeln!(
            fns,
            "        ::std::boxed::Box::pin(async move {{ ::rusty::IntoNext::into_next({}) }})\n    }}",
            call(&module, "middleware", &mw.sig, &["req"])
        );
        let _ = write!(
            extra,
            ".with_middleware(::rusty::Middleware::new(\"app/middleware.rs\", middleware){})",
            if mw.matcher.is_some() {
                format!(".with_matcher({module}::MATCHER)")
            } else {
                String::new()
            }
        );
    }

    if let Some(config) = &scan.i18n {
        let _ = write!(
            extra,
            ".with_i18n({{ static I18N: ::rusty::I18n = {}; &I18N }})",
            config.codegen()
        );
    }

    if let Some((js, wasm)) = &scan.islands {
        let _ = write!(
            extra,
            ".with_islands(::rusty::IslandAssets {{ js: {:?}, wasm: {:?} }})",
            format!("/_rusty/islands/{js}"),
            format!("/_rusty/islands/{wasm}")
        );
    }

    if !scan.images.is_empty() {
        let _ = write!(extra, ".with_images(&[");
        for image in &scan.images {
            let variants: Vec<String> = image
                .variants
                .iter()
                .map(|(w, format, file)| {
                    let format = match format.as_str() {
                        "avif" => "Avif",
                        "webp" => "Webp",
                        "png" => "Png",
                        _ => "Jpeg",
                    };
                    format!(
                        "::rusty::image::Variant {{ width: {w}, format: ::rusty::image::Format::{format}, url: {:?} }}",
                        format!("/_rusty/images/{file}")
                    )
                })
                .collect();
            let _ = write!(
                extra,
                "::rusty::image::ImageInfo {{ src: {:?}, width: {}, height: {}, blur: {:?}, hash: {:?}, variants: &[{}] }}, ",
                image.src,
                image.width,
                image.height,
                image.blur,
                image.hash,
                variants.join(", ")
            );
        }
        let _ = write!(extra, "])");
    }

    if !scan.js.is_empty() {
        let _ = write!(extra, ".with_js_modules(&[");
        for (name, js, css) in &scan.js {
            let css = match css {
                Some(css) => format!("Some({:?})", format!("/_rusty/js/{css}")),
                None => "None".into(),
            };
            let _ = write!(
                extra,
                "::rusty::JsModule {{ name: {name:?}, url: {:?}, css: {css} }}, ",
                format!("/_rusty/js/{js}")
            );
        }
        let _ = write!(extra, "])");
    }

    let mut out = String::new();
    out.push_str("// @generated by rusty-build from app/. Do not edit.\n");
    out.push_str("#[allow(non_snake_case)]\nmod __rusty_app {\n");
    for (abs, module) in &modules {
        let _ = writeln!(
            out,
            "    #[path = {:?}]\n    pub mod {module};",
            abs.to_string_lossy()
        );
    }
    let _ = writeln!(
        out,
        "\n    /// The route table and files discovered in `app/` and `public/`."
    );
    let _ = writeln!(
        out,
        "    pub static MANIFEST: ::rusty::Manifest = ::rusty::Manifest {{\n        routes: &["
    );
    out.push_str(&infos);
    let _ = writeln!(
        out,
        "        ],\n        files: {},\n        public: {},\n    }};\n",
        str_list(&scan.files),
        str_list(&scan.public)
    );
    out.push_str(&fns);
    let _ = writeln!(
        out,
        "\n    /// The app: every route in `app/` with its handlers."
    );
    let _ = writeln!(out, "    pub fn app() -> ::rusty::App {{");
    let _ = writeln!(out, "        ::rusty::App::new(&MANIFEST, ::std::vec![");
    out.push_str(&handlers);
    let _ = writeln!(out, "        ]){extra}\n    }}\n}}");
    out.push_str("#[allow(unused_imports)]\npub use __rusty_app::{app, MANIFEST};\n");
    out.push_str(&routes_module(scan));
    // On Cloudflare Workers (`rusty build --target workers`), `rusty::workers`
    // calls this to build the app: the Worker needs no hand-written entry point.
    out.push_str(
        "#[cfg(target_arch = \"wasm32\")]\n#[doc(hidden)]\n#[unsafe(no_mangle)]\npub fn __rusty_workers_app() -> ::rusty::App {\n    ::rusty::workers::set_build_id(::std::option_env!(\"RUSTY_BUILD_ID\"));\n    __rusty_app::app()\n}\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_by_another_version_of_the_cli_is_refused() {
        // Plain cargo, and the matching command.
        assert_eq!(cli_mismatch(None, false), None);
        assert_eq!(cli_mismatch(Some(VERSION), true), None);
        for (cli, announces) in [(Some("0.1.9"), true), (Some("99.0.0"), false), (None, true)] {
            let error = cli_mismatch(cli, announces).unwrap();
            assert_eq!(error.code, "RUSTY-E179");
            assert!(error.message.contains(VERSION), "{error}");
            assert!(
                error.message.contains(cli.unwrap_or("0.1.0 or older")),
                "{error}"
            );
        }
        let newer = cli_mismatch(Some("99.0.0"), true).unwrap();
        assert!(newer.message.contains("`tag = \"v99.0.0\"`"), "{newer}");
    }

    struct TempApp(PathBuf);
    impl TempApp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("rusty-build-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("app")).unwrap();
            TempApp(dir)
        }
        fn file(&self, rel: &str, body: &str) -> &Self {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
            self
        }
    }
    impl Drop for TempApp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const PAGE: &str = "pub fn page() -> View { todo!() }";

    #[test]
    fn opengraph_images_become_routes_and_metadata() {
        let t = TempApp::new("og");
        t.file("app/page.rs", PAGE)
            .file("app/blog/[slug]/page.rs", PAGE)
            .file("app/blog/opengraph_image.rs", "pub const SIZE: (u32, u32) = (800, 400);\npub async fn image(req: &Request) -> View { todo!() }");
        let found = scan(&t.0).unwrap();
        let paths: Vec<&str> = found.routes.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["/", "/blog/:slug", "/blog/opengraph-image"]);
        let og = &found.routes[2];
        assert_eq!(
            (og.kind, og.file.as_str()),
            (Kind::Api, "app/blog/opengraph_image.rs")
        );
        assert_eq!(og.og.as_ref().map(|o| o.size), Some(true));
        assert_eq!(
            found.routes[1].og_image.as_deref(),
            Some("/blog/opengraph-image")
        );
        assert_eq!(found.routes[0].og_image, None);
        let code = codegen(&found);
        assert!(
            code.contains("::rusty::image::og_metadata(meta, \"/blog/opengraph-image\", req)"),
            "{code}"
        );
        assert!(
            code.contains("::rusty::image::og_image_response(&req, view, m"),
            "{code}"
        );
        assert!(code.contains("::SIZE).await"), "{code}");
        assert!(code.contains("::image(&req).await"), "{code}");

        let t = TempApp::new("og-bad");
        t.file("app/opengraph_image.rs", "pub fn other() {}");
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E166");
        let t = TempApp::new("og-catch-all");
        t.file(
            "app/docs/[...rest]/opengraph_image.rs",
            "pub fn image() -> View { todo!() }",
        );
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E167");
    }

    #[test]
    fn image_manifest_becomes_the_image_table() {
        let manifest = r#"{"images": {
            "/hero.jpg": {"width": 800, "height": 400, "blur": "data:x", "hash": "abc",
                "variants": [{"width": 640, "format": "avif", "file": "hero.abc.640.avif"},
                             {"width": 640, "format": "exe", "file": "x"},
                             {"width": 640, "format": "png", "file": "../escape.png"}]},
            "/gone.jpg": {"width": 1, "height": 1}
        }}"#;
        let images = parse_image_manifest(manifest, &["public/hero.jpg".to_string()]);
        assert_eq!(images.len(), 1);
        assert_eq!(
            images[0].variants,
            vec![(640, "avif".to_string(), "hero.abc.640.avif".to_string())]
        );
        let scan = Scan {
            images,
            ..Scan::default()
        };
        let code = codegen(&scan);
        assert!(code.contains(".with_images(&[::rusty::image::ImageInfo { src: \"/hero.jpg\", width: 800, height: 400, blur: \"data:x\", hash: \"abc\", variants: &[::rusty::image::Variant { width: 640, format: ::rusty::image::Format::Avif, url: \"/_rusty/images/hero.abc.640.avif\" }] }, ])"), "{code}");
        assert!(parse_image_manifest("not json", &[]).is_empty());
    }

    #[test]
    fn maps_files_to_routes() {
        let t = TempApp::new("map");
        t.file("app/page.rs", PAGE)
            .file("app/layout.rs", "pub fn layout(children: View) -> View { children }")
            .file("app/blog/layout.rs", "pub async fn layout(req: &Request, c: View) -> View { c }")
            .file("app/blog/[slug]/page.rs", "pub async fn page(req: &Request) -> View { todo!() }")
            .file("app/(marketing)/about/page.rs", PAGE)
            .file("app/docs/[...rest]/page.rs", PAGE)
            .file("app/_lib/page.rs", PAGE)
            .file("app/api/hello/route.rs", "pub async fn GET() -> Response { todo!() }\npub fn POST(req: Request) -> Response { todo!() }")
            .file("public/robots.txt", "");
        let scan = scan(&t.0).unwrap();
        let paths: Vec<&str> = scan.routes.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(
            paths,
            ["/", "/about", "/api/hello", "/blog/:slug", "/docs/*rest"]
        );
        let blog = &scan.routes[3];
        assert_eq!(blog.params, ["slug"]);
        assert_eq!(blog.layouts, ["app/layout.rs", "app/blog/layout.rs"]);
        assert_eq!(
            blog.page,
            Some(FnSig {
                is_async: true,
                args: 1
            })
        );
        let api = &scan.routes[2];
        assert_eq!(api.kind, Kind::Api);
        assert_eq!(
            api.methods,
            vec![
                (
                    "GET".to_string(),
                    FnSig {
                        is_async: true,
                        args: 0
                    }
                ),
                (
                    "POST".to_string(),
                    FnSig {
                        is_async: false,
                        args: 1
                    }
                ),
            ]
        );
        assert_eq!(scan.public, ["public/robots.txt"]);
        assert!(scan.files.contains(&"app/_lib/page.rs".to_string()));

        let code = codegen(&scan);
        assert!(code.contains("m0::page()"), "{code}");
        assert!(
            code.contains("::page(::rusty::FromRequest::from_request(req)?).await"),
            "{code}"
        );
        // The typed links.
        assert!(code.contains("pub mod routes {"), "{code}");
        assert!(code.contains("pub fn home() -> ::rusty::Href"), "{code}");
        assert!(code.contains("pub fn about() -> ::rusty::Href"), "{code}");
        assert!(
            code.contains("pub fn slug(slug: impl ::std::fmt::Display)"),
            "{code}"
        );
        assert!(code.contains("pub struct SlugParams"), "{code}");
        assert!(code.contains("pub fn rest(rest: impl ::std::iter::IntoIterator<Item = impl ::std::fmt::Display>)"), "{code}");
        assert_eq!(
            route_table(&scan),
            "page /\npage /about\nroute /api/hello\npage /blog/:slug\npage /docs/*rest\n"
        );
        let names: Vec<String> = route_names(&scan.routes)
            .iter()
            .map(RouteName::func_path)
            .collect();
        assert_eq!(
            names,
            [
                "routes::home",
                "routes::about",
                "routes::api::hello",
                "routes::blog::slug",
                "routes::docs::rest"
            ]
        );
        assert!(code.contains("::layout(req, view).await"), "{code}");
        assert!(code.contains("::GET().await"), "{code}");
        assert!(code.contains("::rusty::Method::Post"), "{code}");
        assert!(!code.contains("with_js_modules"), "{code}");
    }

    #[test]
    fn js_entries_become_js_modules() {
        assert_eq!(
            parse_js_env("map=map-3c4d.js,map-3c4d.css  chart=chart-1a2b.js bad =x.js"),
            [
                ("chart".to_string(), "chart-1a2b.js".to_string(), None),
                (
                    "map".to_string(),
                    "map-3c4d.js".to_string(),
                    Some("map-3c4d.css".to_string())
                ),
            ]
        );
        assert!(parse_js_env("").is_empty());

        let t = TempApp::new("js");
        t.file("app/page.rs", PAGE);
        let mut scan = scan(&t.0).unwrap();
        scan.js = parse_js_env("chart=chart-1a2b.js map=map.js,map.css");
        let code = codegen(&scan);
        assert!(
            code.contains(".with_js_modules(&[::rusty::JsModule { name: \"chart\", url: \"/_rusty/js/chart-1a2b.js\", css: None }, ::rusty::JsModule { name: \"map\", url: \"/_rusty/js/map.js\", css: Some(\"/_rusty/js/map.css\") }, ])"),
            "{code}"
        );
    }

    #[test]
    fn reports_missing_page_fn() {
        let t = TempApp::new("missing");
        t.file("app/page.rs", "pub fn index() -> View { todo!() }");
        let e = scan(&t.0).unwrap_err();
        assert_eq!(e.code, "RUSTY-E002");
        assert_eq!(e.file, "app/page.rs");
    }

    #[test]
    fn reports_private_and_bad_arity() {
        let t = TempApp::new("private");
        t.file("app/page.rs", "\nfn page() -> View { todo!() }");
        let e = scan(&t.0).unwrap_err();
        assert_eq!((e.code, e.line), ("RUSTY-E004", 2));

        let t = TempApp::new("arity");
        t.file(
            "app/page.rs",
            "pub fn page(a: u8, b: u8, c: u8) -> View { todo!() }",
        );
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E009");
    }

    #[test]
    fn checks_params_structs() {
        let t = TempApp::new("params");
        t.file(
            "app/blog/[slug]/page.rs",
            "pub fn page(p: crate::routes::blog::SlugParams) -> View { todo!() }",
        )
        .file(
            "app/docs/[...rest]/page.rs",
            "pub fn page(req: &Request, p: routes::blog::SlugParams) -> View { todo!() }",
        );
        let e = scan(&t.0).unwrap_err();
        assert_eq!((e.code, e.line), ("RUSTY-E133", 1));
        assert!(e.message.contains("crate::routes::docs::RestParams"), "{e}");

        let t = TempApp::new("params-ok");
        t.file(
            "app/blog/[slug]/page.rs",
            "pub fn page(p: SlugParams) -> View { todo!() }\npub fn metadata(p: crate::routes::blog::SlugParams) -> Metadata { todo!() }",
        );
        let scan = scan(&t.0).unwrap();
        let code = codegen(&scan);
        assert!(
            code.contains("into_metadata(m0::metadata(::rusty::FromRequest::from_request(req)?))"),
            "{code}"
        );
    }

    #[test]
    fn finds_generate_static_params() {
        let t = TempApp::new("static-params");
        t.file("app/page.rs", PAGE).file(
            "app/blog/[slug]/page.rs",
            "pub async fn generate_static_params() -> Vec<Params> { todo!() }\npub fn page() -> View { todo!() }",
        );
        let s = scan(&t.0).unwrap();
        let blog = s.routes.iter().find(|r| r.path == "/blog/:slug").unwrap();
        assert_eq!(
            blog.static_params,
            Some(FnSig {
                is_async: true,
                args: 0
            })
        );
        assert!(routes_json(&s).contains("\"static_params\": true"));
        let code = codegen(&s);
        assert!(code.contains(".with_static_params(static_params"));
        assert!(code.contains("Dynamic::ForceStatic"));

        let bad = |name: &str, rel: &str, body: &str| {
            let t = TempApp::new(name);
            t.file("app/page.rs", PAGE).file(rel, body);
            let e = scan(&t.0).unwrap_err();
            assert_eq!(e.code, "RUSTY-E120", "{name}: {e}");
        };
        let page = "\npub fn page() -> View { todo!() }";
        bad(
            "sp-private",
            "app/[id]/page.rs",
            &format!("fn generate_static_params() -> Vec<Params> {{ todo!() }}{page}"),
        );
        bad(
            "sp-args",
            "app/[id]/page.rs",
            &format!("pub fn generate_static_params(n: u8) -> Vec<Params> {{ todo!() }}{page}"),
        );
        bad(
            "sp-static-page",
            "app/about/page.rs",
            &format!("pub fn generate_static_params() -> Vec<Params> {{ todo!() }}{page}"),
        );
        bad(
            "sp-route",
            "app/api/[id]/route.rs",
            "pub fn generate_static_params() -> Vec<Params> { todo!() }\npub fn GET() -> Response { todo!() }",
        );
    }

    #[test]
    fn reports_conflicts() {
        let t = TempApp::new("conflict");
        t.file("app/[a]/page.rs", PAGE)
            .file("app/[b]/page.rs", PAGE);
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E005");

        let t = TempApp::new("both");
        t.file("app/x/page.rs", PAGE)
            .file("app/x/route.rs", "pub fn GET() -> Response { todo!() }");
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E006");

        let t = TempApp::new("badname");
        t.file("app/hello world/page.rs", PAGE);
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E008");
    }

    #[test]
    fn finds_root_middleware_and_its_matcher() {
        let t = TempApp::new("middleware");
        t.file("app/page.rs", PAGE).file(
            "app/middleware.rs",
            "pub const MATCHER: &[&str] = &[\"/admin\", \"/admin/*rest\", \"/u/:id\"];\npub async fn middleware(req: &Request) -> Next { todo!() }",
        );
        let found = super::scan(&t.0).unwrap();
        let mw = found.middleware.as_ref().unwrap();
        assert_eq!(
            mw.sig,
            FnSig {
                is_async: true,
                args: 1
            }
        );
        assert_eq!(
            mw.matcher.as_deref(),
            Some(&["/admin".to_string(), "/admin/*rest".into(), "/u/:id".into()][..])
        );
        let code = codegen(&found);
        assert!(code.contains("::middleware(req).await"), "{code}");
        assert!(
            code.contains(".with_middleware(::rusty::Middleware::new(\"app/middleware.rs\", middleware).with_matcher("),
            "{code}"
        );
        let json: serde_json::Value = serde_json::from_str(&routes_json(&found)).unwrap();
        assert_eq!(json["middleware"]["file"], "app/middleware.rs");
        assert_eq!(json["middleware"]["matcher"][1], "/admin/*rest");
        assert_eq!(json["middleware"]["async"], true);

        let t = TempApp::new("middleware-all");
        t.file("app/page.rs", PAGE).file(
            "app/middleware.rs",
            "pub fn middleware(req: &Request) -> Next { todo!() }",
        );
        let found = super::scan(&t.0).unwrap();
        assert_eq!(found.middleware.as_ref().unwrap().matcher, None);
        assert!(!codegen(&found).contains("with_matcher"));
        let json: serde_json::Value = serde_json::from_str(&routes_json(&found)).unwrap();
        assert_eq!(json["middleware"]["matcher"], serde_json::Value::Null);

        let t = TempApp::new("middleware-none");
        t.file("app/page.rs", PAGE);
        let found = super::scan(&t.0).unwrap();
        let json: serde_json::Value = serde_json::from_str(&routes_json(&found)).unwrap();
        assert_eq!(json["middleware"], serde_json::Value::Null);
    }

    #[test]
    fn reports_middleware_errors() {
        let mw = |name: &str, rel: &str, body: &str| {
            let t = TempApp::new(name);
            t.file("app/page.rs", PAGE).file(rel, body);
            scan(&t.0).unwrap_err()
        };
        let ok_fn = "pub fn middleware(req: &Request) -> Next { todo!() }";
        let e = mw("mw-nested", "app/admin/middleware.rs", ok_fn);
        assert_eq!(
            (e.code, e.file.as_str()),
            ("RUSTY-E110", "app/admin/middleware.rs")
        );
        assert_eq!(
            mw("mw-group", "app/(x)/middleware.rs", ok_fn).code,
            "RUSTY-E110"
        );
        assert_eq!(
            mw("mw-missing", "app/middleware.rs", "pub fn other() {}").code,
            "RUSTY-E111"
        );
        assert_eq!(
            mw(
                "mw-private",
                "app/middleware.rs",
                "fn middleware(req: &Request) -> Next { todo!() }"
            )
            .code,
            "RUSTY-E004"
        );
        assert_eq!(
            mw(
                "mw-arity",
                "app/middleware.rs",
                "pub fn middleware() -> Next { todo!() }"
            )
            .code,
            "RUSTY-E009"
        );
        for matcher in [
            "pub const MATCHER: &[&str] = &[\"admin\"];",
            "pub const MATCHER: &[&str] = &[\"/admin/(.*)\"];",
            "pub const MATCHER: &[&str] = &[\"/*rest/x\"];",
            "pub const MATCHER: &[&str] = &[\"/u/:1\"];",
            "const MATCHER: &[&str] = &[\"/admin\"];",
            "pub static MATCHER: &[&str] = &[\"/admin\"];",
            "pub const MATCHER: &[&str] = OTHER;",
            "pub const MATCHER: &[&str] = &[A];",
        ] {
            let e = mw(
                "mw-matcher",
                "app/middleware.rs",
                &format!("{matcher}\n{ok_fn}"),
            );
            assert_eq!(e.code, "RUSTY-E112", "{matcher}: {e}");
        }
    }

    #[test]
    fn finds_server_actions() {
        let t = TempApp::new("actions");
        t.file(
            "app/items/page.rs",
            "pub fn page() -> View { todo!() }\n\
             pub async fn action(req: &Request) -> ActionResult { todo!() }\n\
             #[action] pub fn create() -> ActionResult { todo!() }\n\
             #[rusty::action(csrf = false)] pub async fn hook(req: &Request) -> ActionResult { todo!() }\n\
             pub fn helper() {}",
        );
        let scan = scan(&t.0).unwrap();
        let names: Vec<(&str, bool)> = scan.routes[0]
            .actions
            .iter()
            .map(|a| (a.name.as_str(), a.csrf))
            .collect();
        assert_eq!(names, [("", true), ("create", true), ("hook", false)]);
        let code = codegen(&scan);
        assert!(
            code.contains("static ACTIONS0: [::rusty::Action; 3]"),
            "{code}"
        );
        assert!(code.contains("m0::action(req).await"), "{code}");
        assert!(code.contains("m0::create()"), "{code}");
        assert!(code.contains("csrf: false"), "{code}");
        assert!(code.contains(".with_actions(&ACTIONS0)"), "{code}");
        assert!(code.contains("\"POST\""), "{code}");
        assert!(routes_json(&scan).contains("\"actions\""));
    }

    #[test]
    fn reports_bad_actions() {
        let t = TempApp::new("action-private");
        t.file(
            "app/page.rs",
            "pub fn page() -> View { todo!() }\n#[action]\nasync fn save() {}",
        );
        let e = scan(&t.0).unwrap_err();
        assert_eq!((e.code, e.line), ("RUSTY-E004", 3));

        let t = TempApp::new("action-arity");
        t.file(
            "app/page.rs",
            "pub fn page() -> View { todo!() }\npub async fn action(a: &Request, b: u8) {}",
        );
        assert_eq!(scan(&t.0).unwrap_err().code, "RUSTY-E009");

        let t = TempApp::new("action-attr");
        t.file(
            "app/page.rs",
            "pub fn page() -> View { todo!() }\n#[action(csrf = \"no\")]\npub async fn save() {}",
        );
        let e = scan(&t.0).unwrap_err();
        assert_eq!((e.code, e.line), ("RUSTY-E019", 2));
    }

    #[test]
    fn syntax_errors_are_left_to_rustc() {
        let t = TempApp::new("syntax");
        t.file("app/page.rs", "pub fn page( -> View {");
        assert!(scan(&t.0).is_ok());
    }
}
