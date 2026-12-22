//! Static generation: build-time prerendering into the page cache, and static export.
//!
//! `rusty build` runs the app binary with `--prerender` ([`prerender`]): every page the
//! page cache may store (`REVALIDATE`, `DYNAMIC = ForceStatic`, or a dynamic page with
//! `generate_static_params()`) is rendered once, for each of its param sets, into the
//! cache's store, so the first visitor already gets `x-rusty-cache: HIT`.
//!
//! `rusty build --static` runs it with `--export <dir>` ([`export`]): every page, every
//! param set and every `GET`-only API route is written as a plain file, with a Markdown
//! twin per page, `404.html`, `llms.txt`, `public/` and the `/_rusty/*` assets. A route a
//! file server cannot answer fails the export with `RUSTY-E121` (see [`Problem`]).
//!
//! ```ignore
//! // app/blog/[slug]/page.rs
//! pub fn generate_static_params() -> Vec<rusty::Params> {
//!     crate::posts::all().into_iter().map(|p| rusty::Params::from([("slug", p.slug)])).collect()
//! }
//! ```

use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

use futures_util::FutureExt;
use serde::Serialize;

use crate::app::{panic_message, parse_pattern, App, Handler, RouteKind, Segment};
use crate::cache;
use crate::http::{Method, Request, Response};

/// Settings for [`render`] and [`export`].
#[derive(Clone, Debug)]
pub struct Options {
    /// The project root: `public/`, `.rusty/` (CSS, islands, JS bundles) and `AGENTS.md`.
    pub root: PathBuf,
    /// `false` (the default): `/docs/intro` → `docs/intro.html`. `true`:
    /// `docs/intro/index.html`, for file servers that only map folders to `index.html`.
    pub trailing_slash: bool,
    /// The `Host` header of every rendered request (pages build absolute URLs from it).
    pub host: String,
}

impl Options {
    /// Defaults for the project at `root`: `.html` files, host `localhost`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Options {
            root: root.into(),
            trailing_slash: false,
            host: "localhost".into(),
        }
    }
}

/// A route that cannot be written as static files, or a page that failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// `RUSTY-E121` (cannot be static), `RUSTY-E122` (bad `generate_static_params`),
    /// `RUSTY-E123` (the page did not answer 200), `RUSTY-E125` (two sources write the
    /// same file).
    pub code: &'static str,
    /// The URL, or the route pattern when no URL was rendered; for `RUSTY-E125`, the
    /// file both sources write (`about.html`).
    pub path: String,
    /// The source file: `app/blog/[slug]/page.rs`.
    pub file: String,
    /// What is wrong.
    pub reason: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}] {} ({}): {}",
            self.code, self.path, self.file, self.reason
        )
    }
}

/// Where a file's bytes come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// Rendered.
    Bytes(Vec<u8>),
    /// Copied from this file.
    Copy(PathBuf),
}

/// One file of a static site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Relative to the output folder, `/`-separated: `blog/hello.html`.
    pub path: String,
    /// Its bytes.
    pub content: Content,
}

/// A rendered static site: what [`render`] returns.
#[derive(Debug, Default)]
pub struct Site {
    /// The URLs rendered (pages and API routes), sorted.
    pub pages: Vec<String>,
    /// Every file, sorted by path.
    pub files: Vec<File>,
    /// Routes that cannot be static; empty when the site can be written.
    pub problems: Vec<Problem>,
}

impl Site {
    /// The file at `path`, if any.
    pub fn file(&self, path: &str) -> Option<&File> {
        self.files.iter().find(|f| f.path == path)
    }
}

/// What [`export`] wrote.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// The output folder.
    pub out: PathBuf,
    /// The URLs rendered.
    pub pages: Vec<String>,
    /// How many files were written.
    pub files: usize,
}

/// A page [`prerender`] did not store, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skipped {
    /// The URL, or the route pattern.
    pub path: String,
    /// The source file.
    pub file: String,
    /// Why it was not stored.
    pub reason: String,
}

/// What [`prerender`] did.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Prerendered {
    /// URLs now in the page cache (HTML and Markdown).
    pub stored: Vec<String>,
    /// Pages left to render per request.
    pub skipped: Vec<Skipped>,
    /// `generate_static_params()` failures and pages that failed to render.
    pub problems: Vec<Problem>,
}

/// One URL to render.
struct Target {
    url: String,
    /// The decoded path segments (file names on disk).
    segments: Vec<String>,
}

/// The URLs of `route` in every locale of the app (pages only; API URLs have none): the
/// unprefixed URL is the default locale's, unless `prefix_default`.
async fn urls(app: &App, i: usize) -> Result<Option<Vec<Target>>, Problem> {
    let targets = route_urls(app, i).await?;
    let config = match (app.i18n(), &targets) {
        (Some(config), Some(_)) if app.manifest().routes[i].kind == RouteKind::Page => config,
        _ => return Ok(targets),
    };
    let targets = targets.unwrap_or_default();
    let mut out = Vec::new();
    for t in targets {
        for locale in config.locales() {
            if config.prefix(locale).is_empty() {
                out.push(Target {
                    url: t.url.clone(),
                    segments: t.segments.clone(),
                });
            } else {
                let mut segments = vec![locale.to_string()];
                segments.extend(t.segments.iter().cloned());
                out.push(Target {
                    url: config.localize(&t.url, locale),
                    segments,
                });
            }
        }
    }
    Ok(Some(out))
}

/// The URLs of `route`: its path, or one per param set from `generate_static_params()`.
/// `Ok(None)`: a dynamic route without it.
async fn route_urls(app: &App, i: usize) -> Result<Option<Vec<Target>>, Problem> {
    let route = &app.manifest().routes[i];
    let pattern = parse_pattern(route.path);
    if route.params.is_empty() {
        let segments = pattern
            .iter()
            .map(|s| match s {
                Segment::Static(s) | Segment::Param(s) | Segment::CatchAll(s) => s.clone(),
            })
            .collect();
        return Ok(Some(vec![Target {
            url: route.path.to_string(),
            segments,
        }]));
    }
    // The Open Graph image of a dynamic page: one per param set of that page.
    let i = og_page(app, i).unwrap_or(i);
    let Handler::Page(page) = app.handler(i) else {
        return Ok(None);
    };
    let Some(generate) = page.static_params else {
        return Ok(None);
    };
    let problem = |reason: String| Problem {
        code: "RUSTY-E122",
        path: route.path.to_string(),
        file: route.file.to_string(),
        reason,
    };
    let sets = match AssertUnwindSafe(generate()).catch_unwind().await {
        Ok(Ok(sets)) => sets,
        Ok(Err(err)) => {
            return Err(problem(format!(
                "generate_static_params() failed: {}",
                err.message()
            )))
        }
        Err(panic) => {
            return Err(problem(format!(
                "generate_static_params() panicked: {}",
                panic_message(&panic)
            )))
        }
    };
    let mut targets: Vec<Target> = Vec::new();
    for params in sets {
        let (url, segments) = fill(&pattern, &params).map_err(problem)?;
        if !targets.iter().any(|t| t.url == url) {
            targets.push(Target { url, segments });
        }
    }
    Ok(Some(targets))
}

/// The URL (percent-encoded) and decoded segments of `pattern` filled with `params`.
fn fill(pattern: &[Segment], params: &crate::Params) -> Result<(String, Vec<String>), String> {
    let names: Vec<&str> = pattern
        .iter()
        .filter_map(|s| match s {
            Segment::Param(n) | Segment::CatchAll(n) => Some(n.as_str()),
            Segment::Static(_) => None,
        })
        .collect();
    let shown = format!("{params:?}");
    if let Some((extra, _)) = params.iter().find(|(k, _)| !names.contains(k)) {
        return Err(format!(
            "a param set names `{extra}`, which is not a segment of this route: {shown}"
        ));
    }
    let mut segments = Vec::new();
    for seg in pattern {
        match seg {
            Segment::Static(s) => segments.push(s.clone()),
            Segment::Param(name) | Segment::CatchAll(name) => {
                let value = params
                    .get(name)
                    .ok_or_else(|| format!("a param set has no `{name}`: {shown}"))?;
                let catch_all = matches!(seg, Segment::CatchAll(_));
                let parts: Vec<&str> = if catch_all {
                    value.split('/').collect()
                } else {
                    vec![value]
                };
                for part in parts {
                    if part.is_empty() || part == "." || part == ".." {
                        return Err(format!(
                            "`{name}` = {value:?} is not a path segment (empty, `.` or `..`{}): {shown}",
                            if catch_all { "" } else { ", or contains `/`" }
                        ));
                    }
                    if part.contains(['/', '\\', '\0']) {
                        return Err(format!(
                            "`{name}` = {value:?} contains `/`, `\\` or a NUL byte{}: {shown}",
                            if catch_all {
                                ""
                            } else {
                                " (only a `[...rest]` segment takes `/`)"
                            }
                        ));
                    }
                    segments.push(part.to_string());
                }
            }
        }
    }
    let url = format!(
        "/{}",
        segments
            .iter()
            .map(|s| encode_segment(s))
            .collect::<Vec<_>>()
            .join("/")
    );
    Ok((url, segments))
}

/// Percent-encodes one path segment (RFC 3986 `pchar`s stay as they are).
fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'.'
                    | b'_'
                    | b'~'
                    | b'!'
                    | b'$'
                    | b'&'
                    | b'\''
                    | b'('
                    | b')'
                    | b'*'
                    | b'+'
                    | b','
                    | b';'
                    | b'='
                    | b':'
                    | b'@'
            );
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// For the route of an `opengraph_image.rs` in a dynamic folder: the page in that folder,
/// when it exports `generate_static_params()` (its param sets name the images too).
fn og_page(app: &App, i: usize) -> Option<usize> {
    let route = &app.manifest().routes[i];
    if !route.file.ends_with("/opengraph_image.rs") || route.params.is_empty() {
        return None;
    }
    let folder = route.path.strip_suffix("/opengraph-image")?;
    app.manifest().routes.iter().position(|r| {
        r.kind == RouteKind::Page
            && r.path == folder
            && r.static_params
            && r.params.len() == route.params.len()
    })
}

/// Why route `i` cannot be static, if it cannot (before rendering anything).
fn static_blocker(app: &App, i: usize) -> Option<String> {
    let route = &app.manifest().routes[i];
    match app.handler(i) {
        Handler::Page(page) => {
            if !page.actions.is_empty() {
                return Some("has Server Actions: a static host cannot answer their POSTs".into());
            }
            if page
                .cache
                .is_some_and(|p| p.dynamic == cache::Dynamic::ForceDynamic)
            {
                return Some("sets `DYNAMIC = Dynamic::ForceDynamic`".into());
            }
            if !route.params.is_empty() && page.static_params.is_none() {
                return Some(
                    "is dynamic and has no `generate_static_params()` listing its params".into(),
                );
            }
            None
        }
        Handler::Api(methods) => {
            let other: Vec<&str> = methods
                .iter()
                .map(|(m, _)| m)
                .filter(|m| !matches!(m, Method::Get | Method::Head | Method::Options))
                .map(Method::as_str)
                .collect();
            if !other.is_empty() {
                return Some(format!(
                    "is an API route answering {}: a static host serves GET only",
                    other.join(", ")
                ));
            }
            if !methods.iter().any(|(m, _)| *m == Method::Get) {
                return Some("is an API route without GET".into());
            }
            if !route.params.is_empty() && og_page(app, i).is_none() {
                if route.file.ends_with("/opengraph_image.rs") {
                    return Some(
                        "is the Open Graph image of a dynamic folder whose page.rs has no `generate_static_params()`".into(),
                    );
                }
                return Some("is a dynamic API route: its URLs are not known at build time".into());
            }
            None
        }
    }
}

/// The file a page URL is written to: `index.html`, `docs/intro.html` or
/// `docs/intro/index.html`.
fn page_file(segments: &[String], trailing_slash: bool, ext: &str) -> String {
    if segments.is_empty() {
        return format!("index.{ext}");
    }
    let path = segments.join("/");
    if trailing_slash {
        format!("{path}/index.{ext}")
    } else {
        format!("{path}.{ext}")
    }
}

/// The files of a site being rendered, with where each one comes from. A file a route
/// renders is never silently replaced, nor replaces anything: two sources writing the same
/// path is `RUSTY-E125`, and the first one is kept. Files that come from no route keep the
/// native server's precedence (the last one added wins: `public/404.html` replaces the
/// rendered not-found page).
#[derive(Default)]
struct Files {
    files: BTreeMap<String, (Content, Source)>,
    problems: Vec<Problem>,
}

/// Where a file of the export comes from.
struct Source {
    /// The route's file (`app/about/page.rs`), or empty for a file no route renders.
    file: String,
    /// For the message: `app/about/page.rs (/about)`, `public/about.html`.
    what: String,
}

impl Source {
    fn route(file: &str, url: &str) -> Self {
        Source {
            file: file.to_string(),
            what: format!("{file} ({url})"),
        }
    }

    fn other(what: impl Into<String>) -> Self {
        Source {
            file: String::new(),
            what: what.into(),
        }
    }
}

impl Files {
    fn add(&mut self, path: String, content: Content, source: Source) {
        if let Some((_, first)) = self.files.get(&path) {
            if !first.file.is_empty() || !source.file.is_empty() {
                let file = if first.file.is_empty() {
                    &source.file
                } else {
                    &first.file
                };
                self.problems.push(Problem {
                    code: "RUSTY-E125",
                    reason: format!(
                        "is written by both {} and {}: one would silently replace the other, so rename or remove one of them",
                        first.what, source.what
                    ),
                    file: file.clone(),
                    path,
                });
                return;
            }
        }
        self.files.insert(path, (content, source));
    }
}

fn request(url: &str, host: &str) -> Request {
    Request::get(url).with_header("host", host)
}

fn status_problem(url: &str, file: &str, response: &Response) -> Problem {
    let status = response.status_code();
    let reason = match response.header_value("location") {
        Some(location) => format!("answered {status} (a redirect to {location}), not 200"),
        None => format!("answered {status}, not 200"),
    };
    Problem {
        code: "RUSTY-E123",
        path: url.to_string(),
        file: file.to_string(),
        reason,
    }
}

/// Renders the whole app as static files, in memory. Routes that cannot be static are
/// in [`Site::problems`]; everything else is rendered anyway.
pub async fn render(app: &App, opts: &Options) -> Site {
    let mut site = Site::default();
    let mut files = Files::default();
    let routes = app.manifest().routes;
    for (i, route) in routes.iter().enumerate() {
        if let Some(reason) = static_blocker(app, i) {
            site.problems.push(Problem {
                code: "RUSTY-E121",
                path: route.path.to_string(),
                file: route.file.to_string(),
                reason,
            });
            continue;
        }
        let targets = match urls(app, i).await {
            Ok(Some(targets)) => targets,
            Ok(None) => continue,
            Err(problem) => {
                site.problems.push(problem);
                continue;
            }
        };
        for target in targets {
            let (response, reads, _) = app.respond_static(request(&target.url, &opts.host)).await;
            if let Some(what) = reads {
                site.problems.push(Problem {
                    code: "RUSTY-E121",
                    path: target.url.clone(),
                    file: route.file.to_string(),
                    reason: format!(
                        "{what}: its answer depends on the visitor, so it cannot be a file"
                    ),
                });
                continue;
            }
            if response.status_code() != 200 {
                site.problems
                    .push(status_problem(&target.url, route.file, &response));
                continue;
            }
            site.pages.push(target.url.clone());
            if route.kind == RouteKind::Api {
                let path = if target.segments.is_empty() {
                    "index.html".to_string()
                } else {
                    target.segments.join("/")
                };
                files.add(
                    path,
                    Content::Bytes(response.body_bytes().to_vec()),
                    Source::route(route.file, &target.url),
                );
                continue;
            }
            files.add(
                page_file(&target.segments, opts.trailing_slash, "html"),
                Content::Bytes(response.body_bytes().to_vec()),
                Source::route(route.file, &target.url),
            );
            let md = request(&target.url, &opts.host).with_header("accept", "text/markdown");
            let (md, _, _) = app.respond_static(md).await;
            if md.status_code() == 200 {
                files.add(
                    page_file(&target.segments, opts.trailing_slash, "md"),
                    Content::Bytes(md.body_bytes().to_vec()),
                    Source::route(route.file, &format!("{}, Markdown", target.url)),
                );
            }
        }
    }

    let not_found = app.not_found_page(request("/404", &opts.host)).await;
    files.add(
        "404.html".into(),
        Content::Bytes(not_found.body_bytes().to_vec()),
        Source::other("the not-found page"),
    );
    let mut framework = vec!["/llms.txt".to_string()];
    if let Some(config) = app.i18n() {
        for locale in config.locales() {
            let prefix = config.prefix(locale);
            if !prefix.is_empty() {
                framework.push(format!("{prefix}/llms.txt"));
            }
        }
        if config.prefixes_default() {
            // Every page lives under a locale: the root sends visitors to the default one.
            let to = config.localize("/", config.default_locale());
            let html = format!(
                "<!DOCTYPE html><html lang=\"{l}\"><head><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"0; url={to}\"><link rel=\"canonical\" href=\"{to}\"><title>{l}</title></head><body><a href=\"{to}\">{to}</a></body></html>",
                l = crate::escape(config.default_locale()),
                to = crate::escape(&to),
            );
            files.add(
                "index.html".into(),
                Content::Bytes(html.into_bytes()),
                Source::other("the redirect to the default locale"),
            );
        }
    }
    if app.spa_enabled() {
        framework.push(crate::nav::NAV_SCRIPT_PATH.to_string());
    }
    for path in framework {
        let (response, _, _) = app.respond_static(request(&path, &opts.host)).await;
        if response.status_code() == 200 {
            files.add(
                path.trim_start_matches('/').to_string(),
                Content::Bytes(response.body_bytes().to_vec()),
                Source::other(format!("the framework's {path}")),
            );
        }
    }

    // What the native server serves before the routes, in the same order of precedence:
    // the last one written wins.
    let rusty_dir = opts.root.join(".rusty");
    let css = rusty_dir.join("globals.css");
    if css.is_file() {
        files.add(
            "_rusty/globals.css".into(),
            Content::Copy(css),
            Source::other(".rusty/globals.css"),
        );
    }
    let mut copies = Vec::new();
    collect(&rusty_dir.join("islands"), "", &mut copies);
    for (rel, abs) in copies.drain(..) {
        if rel.starts_with("rusty_islands-") {
            files.add(
                format!("_rusty/islands/{rel}"),
                Content::Copy(abs),
                Source::other(format!(".rusty/islands/{rel}")),
            );
        }
    }
    collect(&rusty_dir.join("js"), "", &mut copies);
    for (rel, abs) in copies.drain(..) {
        if !rel.starts_with("manifest") {
            files.add(
                format!("_rusty/js/{rel}"),
                Content::Copy(abs),
                Source::other(format!(".rusty/js/{rel}")),
            );
        }
    }
    // The image copies `rusty build --static` wrote (named by `<Image>` in the pages).
    collect(&rusty_dir.join("images"), "", &mut copies);
    for (rel, abs) in copies.drain(..) {
        if !rel.starts_with("manifest") {
            files.add(
                format!("_rusty/images/{rel}"),
                Content::Copy(abs),
                Source::other(format!(".rusty/images/{rel}")),
            );
        }
    }
    let agents = opts.root.join("AGENTS.md");
    if agents.is_file() {
        files.add(
            "AGENTS.md".into(),
            Content::Copy(agents),
            Source::other("AGENTS.md"),
        );
    }
    collect(&opts.root.join("public"), "", &mut copies);
    for (rel, abs) in copies {
        let source = Source::other(format!("public/{rel}"));
        files.add(rel, Content::Copy(abs), source);
    }

    site.pages.sort();
    site.problems.append(&mut files.problems);
    site.files = files
        .files
        .into_iter()
        .map(|(path, (content, _))| File { path, content })
        .collect();
    site
}

/// Every file under `dir` (relative, `/`-separated, sorted), skipping dot files.
fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name.starts_with('.') {
            continue;
        }
        let rel = format!("{prefix}{name}");
        if path.is_dir() {
            collect(&path, &format!("{rel}/"), out);
        } else if path.is_file() {
            out.push((rel, path));
        }
    }
}

/// Renders the app ([`render`]) and, when every route can be static, replaces `out` with
/// the files. Nothing is written when there is a problem.
pub async fn export(app: &App, opts: &Options, out: &Path) -> Result<Report, Vec<Problem>> {
    let site = render(app, opts).await;
    if !site.problems.is_empty() {
        return Err(site.problems);
    }
    let io = |what: String| {
        vec![Problem {
            code: "RUSTY-E124",
            path: out.display().to_string(),
            file: String::new(),
            reason: what,
        }]
    };
    check_out(&opts.root, out).map_err(io)?;
    if out.exists() {
        std::fs::remove_dir_all(out)
            .map_err(|e| io(format!("cannot clear {}: {e}", out.display())))?;
    }
    for file in &site.files {
        let dest = out.join(&file.path);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| io(format!("cannot create {}: {e}", dir.display())))?;
        }
        let written = match &file.content {
            Content::Bytes(bytes) => std::fs::write(&dest, bytes),
            Content::Copy(from) => std::fs::copy(from, &dest).map(|_| ()),
        };
        written.map_err(|e| io(format!("cannot write {}: {e}", dest.display())))?;
    }
    Ok(Report {
        out: out.to_path_buf(),
        pages: site.pages,
        files: site.files.len(),
    })
}

/// Refuses an output folder whose removal would delete the project: the root, a folder
/// above it, or one of its source folders.
fn check_out(root: &Path, out: &Path) -> Result<(), String> {
    let absolute = |p: &Path| -> PathBuf {
        let p = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(p)
        };
        // Resolve what exists (symlinks, `..`), keep the rest as written.
        let mut existing = p.clone();
        let mut rest = Vec::new();
        while !existing.exists() {
            match (existing.file_name(), existing.parent()) {
                (Some(name), Some(parent)) => {
                    rest.push(name.to_os_string());
                    existing = parent.to_path_buf();
                }
                _ => break,
            }
        }
        let mut resolved = existing.canonicalize().unwrap_or(existing);
        for name in rest.into_iter().rev() {
            resolved.push(name);
        }
        resolved
    };
    let (root, out) = (absolute(root), absolute(out));
    if root.starts_with(&out) {
        return Err(format!(
            "{} holds the project: pass an output folder of its own, like `--out dist`",
            out.display()
        ));
    }
    const SOURCES: &[&str] = &[
        "app",
        "src",
        "public",
        "content",
        "js",
        "migrations",
        "node_modules",
        "target",
        ".rusty",
        ".git",
    ];
    if let Ok(rel) = out.strip_prefix(&root) {
        let first = rel
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string());
        if first.is_some_and(|f| SOURCES.contains(&f.as_str())) {
            return Err(format!(
                "{} is inside a project folder that `rusty build --static` would replace: pass an output folder of its own, like `--out dist`",
                out.display()
            ));
        }
    }
    Ok(())
}

/// Renders every page the page cache may store into the cache (HTML and Markdown), so
/// first requests are `x-rusty-cache: HIT`. Natively the cache only outlives this process
/// with `RUSTY_CACHE_DISK` (`rusty build` sets it to `.rusty/cache`, `rusty start` reads it).
pub async fn prerender(app: &App) -> Prerendered {
    let mut done = Prerendered::default();
    let routes = app.manifest().routes;
    for (i, route) in routes.iter().enumerate() {
        let Handler::Page(page) = app.handler(i) else {
            continue;
        };
        let skip = |reason: &str| Skipped {
            path: route.path.to_string(),
            file: route.file.to_string(),
            reason: reason.to_string(),
        };
        let lifetime = page.cache.and_then(cache::Policy::lifetime);
        if page
            .cache
            .is_some_and(|p| p.dynamic == cache::Dynamic::ForceDynamic)
        {
            done.skipped.push(skip("DYNAMIC = ForceDynamic"));
            continue;
        }
        if lifetime.is_none() {
            done.skipped.push(skip(
                "not cached: rendered per request (no REVALIDATE, DYNAMIC or generate_static_params)",
            ));
            continue;
        }
        if !cache::enabled() {
            done.skipped
                .push(skip("the page cache is off (RUSTY_CACHE=off)"));
            continue;
        }
        let targets = match urls(app, i).await {
            Ok(Some(targets)) => targets,
            Ok(None) => {
                done.skipped
                    .push(skip("dynamic, with no generate_static_params()"));
                continue;
            }
            Err(problem) => {
                done.problems.push(problem);
                continue;
            }
        };
        for target in targets {
            for markdown in [false, true] {
                let mut req = request(&target.url, "localhost");
                if markdown {
                    req = req.with_header("accept", "text/markdown");
                }
                let (response, reads, read_host) = app.respond_static(req).await;
                let status = response.header_value(cache::HEADER).unwrap_or("");
                if matches!(status, "MISS" | "HIT") {
                    if !markdown {
                        done.stored.push(target.url.clone());
                    }
                    continue;
                }
                if !markdown {
                    let skipped = |reason: String| Skipped {
                        path: target.url.clone(),
                        file: route.file.to_string(),
                        reason,
                    };
                    match reads {
                        // Personal: rendered per request, whatever this render answered.
                        Some(what) => done
                            .skipped
                            .push(skipped(format!("{what} (rendered per request)"))),
                        None if response.status_code() != 200 => done
                            .problems
                            .push(status_problem(&target.url, route.file, &response)),
                        None if read_host => done.skipped.push(skipped(
                            "reads the `host` header (rendered per request)".into(),
                        )),
                        None => done.skipped.push(skipped(
                            "not storable (a failed <Suspense> section, or data cached with Some(0))"
                                .into(),
                        )),
                    }
                }
                break;
            }
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Params;

    #[test]
    fn fills_patterns() {
        let p = parse_pattern("/blog/:slug");
        assert_eq!(
            fill(&p, &Params::from([("slug", "hello world")])).unwrap(),
            (
                "/blog/hello%20world".into(),
                vec!["blog".into(), "hello world".into()]
            )
        );
        assert!(fill(&p, &Params::new()).unwrap_err().contains("no `slug`"));
        assert!(fill(&p, &Params::from([("slug", "a/b")])).is_err());
        assert!(fill(&p, &Params::from([("slug", "")])).is_err());
        assert!(fill(&p, &Params::from([("slug", "..")])).is_err());
        assert!(fill(&p, &Params::from([("slug", "a"), ("id", "1")]))
            .unwrap_err()
            .contains("`id`"));
        let c = parse_pattern("/docs/*rest");
        assert_eq!(
            fill(&c, &Params::from([("rest", "a/b")])).unwrap().0,
            "/docs/a/b"
        );
        assert!(fill(&c, &Params::from([("rest", "a//b")])).is_err());
    }

    #[test]
    fn page_files() {
        let segs = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(page_file(&[], false, "html"), "index.html");
        assert_eq!(page_file(&[], true, "md"), "index.md");
        assert_eq!(
            page_file(&segs(&["docs", "a"]), false, "html"),
            "docs/a.html"
        );
        assert_eq!(
            page_file(&segs(&["docs", "a"]), true, "html"),
            "docs/a/index.html"
        );
    }

    #[test]
    fn refuses_unsafe_output_folders() {
        let root = std::env::temp_dir().join(format!("rusty-export-out-{}", std::process::id()));
        std::fs::create_dir_all(root.join("public")).unwrap();
        assert!(check_out(&root, &root).is_err());
        assert!(check_out(&root, root.parent().unwrap()).is_err());
        assert!(check_out(&root, &root.join("public")).is_err());
        assert!(check_out(&root, &root.join("src/x")).is_err());
        assert!(check_out(&root, &root.join("dist")).is_ok());
        assert!(check_out(&root, &root.join("public/../dist")).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reports_files_written_twice_by_a_route() {
        let bytes = |s: &str| Content::Bytes(s.as_bytes().to_vec());
        let mut files = Files::default();
        // A page and an API route writing the same file.
        files.add(
            "about.html".into(),
            bytes("page"),
            Source::route("app/about/page.rs", "/about"),
        );
        files.add(
            "about.html".into(),
            bytes("route"),
            Source::route("app/about.html/route.rs", "/about.html"),
        );
        // A page at /404 and the rendered not-found page.
        files.add(
            "404.html".into(),
            bytes("page"),
            Source::route("app/404/page.rs", "/404"),
        );
        files.add(
            "404.html".into(),
            bytes("not found"),
            Source::other("the not-found page"),
        );
        // Files no route renders keep the server's precedence: the last one wins.
        files.add(
            "llms.txt".into(),
            bytes("framework"),
            Source::other("the framework's /llms.txt"),
        );
        files.add(
            "llms.txt".into(),
            bytes("public"),
            Source::other("public/llms.txt"),
        );

        let problems: Vec<_> = files
            .problems
            .iter()
            .map(|p| (p.code, p.path.as_str(), p.file.as_str(), p.reason.as_str()))
            .collect();
        assert_eq!(problems.len(), 2, "{problems:#?}");
        assert_eq!(problems[0].0, "RUSTY-E125");
        assert_eq!(problems[0].1, "about.html");
        assert_eq!(problems[0].2, "app/about/page.rs");
        assert!(problems[0].3.contains("app/about/page.rs (/about)"));
        assert!(problems[0]
            .3
            .contains("app/about.html/route.rs (/about.html)"));
        assert_eq!(problems[1].1, "404.html");
        assert_eq!(problems[1].2, "app/404/page.rs");
        assert!(problems[1].3.contains("the not-found page"));
        // The first file is kept.
        assert_eq!(files.files["about.html"].0, bytes("page"));
        assert_eq!(files.files["404.html"].0, bytes("page"));
        assert_eq!(files.files["llms.txt"].0, bytes("public"));
    }
}
