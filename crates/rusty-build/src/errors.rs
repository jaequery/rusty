//! The index of every `RUSTY-*` error code: what it means and how to fix it.
//!
//! Codes are stable: once published, a code keeps its meaning and is never
//! renumbered. Add new codes at the end of their range. Each code has a heading
//! `#### RUSTY-E005` in the project's `AGENTS.md` (the docs anchor), and a test in
//! `rusty-cli` checks that the template documents every code listed here.

/// One entry of the error index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ErrorInfo {
    /// The stable code: `RUSTY-E005`.
    pub code: &'static str,
    /// What went wrong, in a few words.
    pub title: &'static str,
    /// How to fix it.
    pub hint: &'static str,
}

const fn e(code: &'static str, title: &'static str, hint: &'static str) -> ErrorInfo {
    ErrorInfo { code, title, hint }
}

/// Every code Rusty emits. `RUSTY-E0xx`/`RUSTY-E1xx`: routing, the CLI and the runtime.
/// `RUSTY-V0xx`: the `view!`, `#[component]` and `#[island]` macros.
/// `RUSTY-H0xx`: islands in the browser (logged to the browser console).
pub const ERRORS: &[ErrorInfo] = &[
    // Routing (rusty-build).
    e("RUSTY-E001", "no app/ directory", "create app/page.rs with `pub fn page() -> View`"),
    e("RUSTY-E002", "page.rs has no `pub fn page`", "add `pub fn page() -> View` or `pub async fn page(req: &Request) -> View`"),
    e("RUSTY-E003", "route.rs exports no handlers", "add `pub async fn GET(req: Request) -> Response` (or POST, PUT, PATCH, DELETE, HEAD, OPTIONS)"),
    e("RUSTY-E004", "the function is not public", "write `pub fn` instead of `fn`"),
    e("RUSTY-E005", "two files map to the same URL", "rename or remove one of the folders; `[a]` and `[b]` at the same level are the same route"),
    e("RUSTY-E006", "page.rs and route.rs in the same folder", "a URL is either a page or an API route: move one of them into another folder"),
    e("RUSTY-E007", "a catch-all folder is not last", "`[...rest]` must be the last segment: move the folders below it elsewhere"),
    e("RUSTY-E008", "invalid folder name", "use letters, digits, `-`, `.`, `[param]`, `[...rest]` or `(group)`; parameter names must be identifiers"),
    e("RUSTY-E009", "wrong number of arguments", "use one of the signatures in AGENTS.md: `page()`, `page(req: &Request)`, `layout(children: View)`, `GET(req: Request)`"),
    // Native server (rusty).
    e("RUSTY-E010", "PORT is not a number", "set PORT to a port number, e.g. `PORT=3000`"),
    e("RUSTY-E011", "HOST is not an IP address", "set HOST to an IP address, e.g. `HOST=0.0.0.0` in containers"),
    e("RUSTY-E012", "the port is in use", "stop the other server, or pass `--port 3001`"),
    e("RUSTY-E013", "no free local port", "free some local ports and run `rusty dev` again"),
    // Forms and Server Actions (rusty, rusty-build).
    e("RUSTY-E014", "the request body is too large", "send less, or raise RUSTY_MAX_BODY (bytes, or e.g. `20m`; default 10 MiB); on Workers set it as a var"),
    e("RUSTY-E015", "the form could not be read", "post `application/x-www-form-urlencoded` or `multipart/form-data` (UTF-8 text, at most 1000 fields), and make the struct passed to `req.form()` match the fields; read numbers as `String` to validate them yourself"),
    e("RUSTY-E016", "an uploaded file is too large", "upload a smaller file, or raise RUSTY_MAX_FILE_SIZE (bytes, or e.g. `20m`; default 5 MiB) and RUSTY_MAX_BODY with it"),
    e("RUSTY-E017", "a form post was refused as cross-site", "post from a page of this site whose `<form method=\"post\">` the app rendered (it carries `_rusty_csrf`), keep RUSTY_SECRET set and stable, set RUSTY_ALLOWED_ORIGINS behind a proxy that changes Host, or mark a webhook action `#[action(csrf = false)]`"),
    e("RUSTY-E018", "no such Server Action", "post to `?/<name>` of an `#[action]` fn in the page's page.rs, or add `pub async fn action(req: &Request) -> ActionResult` for plain posts"),
    e("RUSTY-E019", "invalid `#[action]` attribute", "write `#[action]` or `#[action(csrf = false)]`"),
    // CLI: project and build.
    e("RUSTY-E020", "not inside a Rusty project", "run the command from a directory with Cargo.toml and app/, or create one with `rusty new my-app`"),
    e("RUSTY-E021", "cargo is not installed", "install Rust from https://rustup.rs"),
    e("RUSTY-E022", "cargo built no binary", "make sure src/main.rs exists and calls `rusty::run(app())`"),
    e("RUSTY-E023", "the build failed", "fix the errors listed with it; `rusty build --json` lists them as JSON"),
    e("RUSTY-E024", "no release build", "run `rusty build` before `rusty start`"),
    e("RUSTY-E025", "the app binary could not run", "rebuild with `rusty build`; check that the binary exists and is executable"),
    e("RUSTY-E026", "the app exited during startup", "read the panic or error in the terminal; often a bad PORT/HOST or a panic in main"),
    e("RUSTY-E027", "the app did not start listening", "make sure src/main.rs calls `rusty::run(app())` and does not block before it"),
    e("RUSTY-E028", "a required project file is missing", "restore it from a fresh `rusty new` project: Cargo.toml, build.rs, src/main.rs and app/ are required"),
    // Tailwind.
    e("RUSTY-E030", "no Tailwind binary for this platform", "set RUSTY_TAILWIND_BIN to a tailwindcss v4 binary"),
    e("RUSTY-E031", "no cache directory", "set RUSTY_CACHE_DIR to a writable directory"),
    e("RUSTY-E032", "Tailwind could not be downloaded", "check the network, or set RUSTY_TAILWIND_BIN to a local tailwindcss binary"),
    e("RUSTY-E033", "Tailwind failed its checksum", "delete the cached binary and run `rusty dev` again; never skip the checksum"),
    e("RUSTY-E034", "Tailwind could not run", "check the binary in the cache (or RUSTY_TAILWIND_BIN) is executable"),
    e("RUSTY-E035", "Tailwind failed on app/globals.css", "fix the CSS error it reports in app/globals.css"),
    // rusty new.
    e("RUSTY-E040", "invalid project name", "start with a letter, then letters, digits, `-` or `_`"),
    e("RUSTY-E041", "unknown template", "use `--template minimal` (the default), `blog` or `api-sqlite`"),
    e("RUSTY-E042", "the directory is not empty", "choose a new name, or remove the directory"),
    // Streaming SSR.
    e("RUSTY-E050", "a <Suspense> section failed", "the nearest error.rs was rendered in its place; read the message and the file in the log line"),
    // Islands (rusty dev / rusty build / the server).
    e("RUSTY-E051", "the wasm32-unknown-unknown target is missing", "run `rustup target add wasm32-unknown-unknown`; until then islands render as static HTML"),
    e("RUSTY-E052", "cannot read the project's rusty dependency", "make sure Cargo.toml depends on `rusty` and `cargo metadata` works in the project"),
    e("RUSTY-E053", "wasm-bindgen is not available", "check the network (it downloads once from github.com), or set RUSTY_WASM_BINDGEN_BIN to a wasm-bindgen of the same version as the rusty crate's"),
    e("RUSTY-E054", "wasm-bindgen failed its checksum", "delete the cached download and run again; never skip the checksum"),
    e("RUSTY-E055", "wasm-bindgen failed", "read its output in the message; the CLI and the `wasm-bindgen` crate versions must match"),
    e("RUSTY-E056", "src/islands.rs does not compile for the browser", "fix the error shown; islands may only use `rusty`, `std` and their own submodules"),
    e("RUSTY-E057", "the island assets could not be written", "check that .rusty/ in the project is writable"),
    e("RUSTY-E058", "an island's props do not serialize to JSON", "use prop types that serde serializes to JSON (maps need string keys)"),
    // rusty capture.
    e("RUSTY-E060", "no Chrome or Chromium for `rusty capture`", "install Chrome or Chromium, or set RUSTY_CHROME to its binary"),
    e("RUSTY-E061", "the browser failed during `rusty capture`", "read the browser output in the message; try again, or point RUSTY_CHROME at another Chrome or Chromium"),
    e("RUSTY-E062", "robots.txt could not be read", "capturing is not allowed without it; pass --respect-robots=false only for a site you own or may crawl"),
    e("RUSTY-E063", "robots.txt does not allow capturing that page", "capture a page you may crawl"),
    e("RUSTY-E064", "not a page URL", "pass a full http(s) URL, e.g. `rusty capture https://example.com`"),
    e("RUSTY-E065", "the page could not be captured", "check the URL loads in a browser; slow pages must finish loading within 30 s"),
    e("RUSTY-E066", "the capture could not be written", "check that design/refs/ in the project is writable"),
    // Compiling the app.
    e("RUSTY-E070", "the app does not compile", "fix the Rust error at the file and line shown; `rustc --explain <code>` explains the rustc code"),
    // Cloudflare Workers build and preview (rusty-cli), rusty::db (rusty).
    e("RUSTY-E080", "a Workers build needs the app in src/lib.rs", "move `mod ...;` and `rusty::routes!();` into src/lib.rs, call `rusty::run(<crate>::app())` from src/main.rs, and add `[lib] crate-type = [\"cdylib\", \"rlib\"]` to Cargo.toml"),
    e("RUSTY-E081", "worker-build is not installed", "run `cargo install worker-build --version 0.9.0 --locked` and `rustup target add wasm32-unknown-unknown`, or set RUSTY_WORKER_BUILD"),
    e("RUSTY-E082", "the wasm32 build failed", "read the compiler errors above; keep native-only crates (tokio, rusqlite, std::fs) out of code compiled for wasm32"),
    e("RUSTY-E083", "wrangler not found", "install Node.js 22+ (rusty runs `npx wrangler`), or `npm i -g wrangler`, or set RUSTY_WRANGLER"),
    e("RUSTY-E084", "wrangler failed", "read wrangler's output above; check wrangler.jsonc and the SQL in migrations/"),
    e("RUSTY-E085", "`rusty preview` only previews Workers", "use `rusty preview --target workers`; for native, run `rusty build` then `rusty start`"),
    e("RUSTY-E086", "a database query failed", "read the SQLite/D1 message and the SQL it names; check the table exists (run `rusty db migrate`)"),
    e("RUSTY-E087", "the database is unavailable", "natively check RUSTY_DB and that .rusty/ is writable; on Workers bind D1 as `DB` under `d1_databases` in wrangler.jsonc"),
    e("RUSTY-E088", "a row does not match the requested type", "make the struct's fields match the selected columns (names and types), or read `rusty::serde_json::Value`"),
    e("RUSTY-E089", "a migration failed", "fix the SQL in the named file and run it again; nothing from it was applied, and it must not contain BEGIN/COMMIT"),
    e("RUSTY-E090", "`REVALIDATE` or `DYNAMIC` is not a `pub const`", "write `pub const REVALIDATE: Option<u64> = Some(60);` or `pub const DYNAMIC: rusty::cache::Dynamic = rusty::cache::Dynamic::ForceStatic;` in page.rs"),
    e("RUSTY-E091", "the page cache could not store or read an entry", "the response was still served; check that RUSTY_CACHE_DISK is a writable directory, or the Cache API / `RUSTY_CACHE` KV binding on Workers"),
    e("RUSTY-E092", "a cached fetch failed", "read the URL and status in the message; errors are never cached, so the next call tries again"),
    e("RUSTY-E093", "a background revalidation failed", "the stale copy is still served and the next request retries; fix the error in the page named in the log line"),
    e("RUSTY-E094", "no Dockerfile in the project", "copy Dockerfile and .dockerignore from a fresh `rusty new` project into the project root"),
    // Cookies and sessions (rusty, feature `sessions`).
    e("RUSTY-E095", "RUSTY_SECRET is not set", "set RUSTY_SECRET to a random string of at least 32 bytes (`openssl rand -base64 48`); on Workers `wrangler secret put RUSTY_SECRET`. Signed and encrypted cookies and sessions fail until it is set"),
    e("RUSTY-E096", "RUSTY_SECRET is invalid", "every comma-separated secret in RUSTY_SECRET must be at least 32 bytes; put the newest first"),
    e("RUSTY-E097", "the session store failed", "for RUSTY_SESSION_STORE=db run `rusty db add-sessions` then `rusty db migrate` and enable the `db` feature; keep cookie-store sessions under about 3 KB"),
    e("RUSTY-E098", "a cookie could not be set", "use a cookie name made of letters, digits and `-_.`, no `;` in Path/Domain, `Path=/` and no Domain for `__Host-` names, and set cookies and session values in the page body, not inside <Suspense>"),
    e("RUSTY-E099", "an internal I/O error", "check file permissions in the project; report it if it persists"),

    // npm packages and JS bundling (rusty add/remove, esbuild, js/).
    e("RUSTY-E100", "no package manager (npm, pnpm or bun)", "install Node.js 22+ (it brings npm) from https://nodejs.org, or pnpm or bun; set RUSTY_PACKAGE_MANAGER to choose one"),
    e("RUSTY-E101", "installing npm packages failed", "read the package manager's output in the message; after editing package.json by hand, run `rusty add` (or your package manager) to update the lockfile, and commit both"),
    e("RUSTY-E102", "no esbuild binary for this platform", "set RUSTY_ESBUILD_BIN to an esbuild binary"),
    e("RUSTY-E103", "esbuild could not be downloaded", "check the network (it downloads once from registry.npmjs.org), or set RUSTY_ESBUILD_BIN to a local esbuild binary"),
    e("RUSTY-E104", "esbuild failed its checksum", "delete the cached download and run again; never skip the checksum"),
    e("RUSTY-E105", "a js/ entry does not bundle", "fix the JavaScript or TypeScript error at the file and line shown; run `rusty add <package>` for a missing import"),
    e("RUSTY-E106", "invalid js/ entry", "name entries js/<name>.{js,mjs,jsx,ts,tsx} with letters, digits, `-` or `_`, one file per name"),
    // The committed Workers deploy bundle (`npm run build`, scripts/hosting-build.mjs).
    e("RUSTY-E107", "no complete Worker bundle in deploy/", "run `rusty build --target workers` where Rust is installed and commit deploy/; `npm run build` only copies it (Fredrin hosting builds with JavaScript only)"),
    e("RUSTY-E108", "deploy/ was built from other sources", "run `rusty build --target workers` again and commit deploy/ with your changes; RUSTY_ALLOW_STALE_BUNDLE=1 deploys the old bundle anyway"),
    e("RUSTY-E109", "the Worker bundle is over a hosting limit", "keep the compressed Worker under 10 MB (drop unused features and crates, move data to public/ or the database), every static file under 25 MB (split it, or store it with rusty::files) and the wasm memory under 128 MB"),

    // Middleware (rusty-build, runtime).
    e("RUSTY-E110", "middleware.rs is not at the root of app/", "move it to app/middleware.rs and limit it with `pub const MATCHER: &[&str] = &[\"/section\", \"/section/*rest\"];`"),
    e("RUSTY-E111", "middleware.rs has no `pub fn middleware`", "add `pub fn middleware(req: &Request) -> Next` or `pub async fn middleware(req: &Request) -> Result<Next>`"),
    e("RUSTY-E112", "invalid MATCHER in middleware.rs", "write `pub const MATCHER: &[&str] = &[\"/admin\", \"/admin/*rest\"];` with string literals in the route syntax (`/path`, `:param`, `*rest` last)"),
    e("RUSTY-E113", "invalid rewrite target", "`Next::Rewrite` takes a path on this site starting with `/` (not `//host`, a full URL, a `#fragment` or `/_rusty/*`); use `Next::Redirect` for other sites"),
    e("RUSTY-E114", "a response header could not be set", "`set_response_header` takes a header-token name and a value without line breaks; use `set_cookie` for cookies, and leave `content-length`, `transfer-encoding` and `connection` to the framework"),
    e("RUSTY-E115", "a hot patch does not match the running app", "the app keeps the markup it was compiled with; save the file again (rusty dev rebuilds when a patch cannot apply) or restart `rusty dev`"),
    // Static generation (rusty-build, `rusty build`, `rusty build --static`).
    e("RUSTY-E120", "bad `generate_static_params`", "write `pub fn generate_static_params() -> Vec<rusty::Params>` (or `pub async fn`) with no arguments, in the page.rs of a dynamic route (`[slug]`, `[...rest]`)"),
    e("RUSTY-E121", "a route cannot be static", "`rusty build --static` writes files a plain file server can answer: give dynamic pages `generate_static_params()`, drop Server Actions, non-GET API routes, dynamic API routes and `DYNAMIC = ForceDynamic`, and keep pages and middleware from reading cookies, headers or the session (or deploy with `rusty build` instead)"),
    e("RUSTY-E122", "`generate_static_params` returned an unusable param set", "every set must name each dynamic segment of the route, and nothing else, with a non-empty value; only a `[...rest]` value may contain `/`. Errors and panics in the function are reported here too"),
    e("RUSTY-E123", "a page did not answer 200 while prerendering or exporting", "render the URL with `rusty dev` to see why; a `generate_static_params()` entry for a missing item answers 404, middleware may redirect it"),
    e("RUSTY-E124", "the static export could not write its output folder", "pass an output folder of its own (`--out dist`), not the project root or a source folder, and check that it is writable"),
    e("RUSTY-E125", "two sources write the same file in the static export", "a page, API route, `public/` file or framework file maps to a path another one already writes (`app/about/page.rs` and `public/about.html` both write `about.html`; with `--trailing-slash`, `about/index.html`): rename or remove one of them"),
    // Typed routes: `href!`, the generated `routes` module, `rusty doctor` link checks.
    e("RUSTY-E130", "href! links to no route", "fix the path to match a folder in app/ (the error names the nearest route), or add the page; `rusty routes` lists them"),
    e("RUSTY-E131", "href! is missing a parameter or has an unknown one", "give a value for every `[param]` in the path (`href!(\"/blog/[slug]\", slug = post.slug)`) and nothing else besides `query =` and `fragment =`"),
    e("RUSTY-E132", "invalid href! call", "write `href!(\"/path\")` or `href!(\"/blog/[slug]\", slug = value)` with a string literal starting with `/`, in a crate whose build.rs calls `rusty_build::generate()`"),
    e("RUSTY-E133", "a page takes the params struct of another route", "take the struct generated for this page's own route (`crate::routes::blog::SlugParams` for app/blog/[slug]/page.rs), or `req: &Request`"),
    e("RUSTY-E134", "a link string matches no route", "a warning from `rusty doctor`: use `href!(..)` or `routes::..` for internal links, fix the path, or ignore it for links served elsewhere"),
    // Testing (rusty::test, `rusty test`).
    e("RUSTY-E140", "a test failed", "read the panic message and the file:line it names; run `rusty test <name>` to rerun only the tests whose name contains it"),
    e("RUSTY-E141", "a snapshot does not match", "if the new output is right, run `RUSTY_UPDATE_SNAPSHOTS=1 rusty test` and commit tests/snapshots/; otherwise fix the page"),
    e("RUSTY-E142", "a response assertion failed", "compare the expected and actual values in the message; `res.text()` prints the whole body"),
    e("RUSTY-E143", "invalid CSS selector", "use tags, `#id`, `.class`, `[attr]`, `[attr=value]`, `:first-child`, `:last-child`, ` `, `>`, `+`, `~` and `,`; select a list and index it instead of `:nth-child`"),
    // Internationalization: `rusty.toml` `[i18n]`, `messages/*.toml`, `t!`.
    e("RUSTY-E150", "invalid [i18n] in rusty.toml", "write `[i18n]` with `locales = [\"en\", \"fr\"]` (language tags), and optionally `default_locale` (one of them), `prefix_default = true|false` and `base_url = \"https://example.com\"`"),
    e("RUSTY-E151", "a messages file is missing or invalid", "give every locale a messages/<locale>.toml of strings and tables; placeholders are `{name}` (write `{{` for a brace) and a plural message is a table with `other` (plus `zero`, `one`, `two`, `few`, `many`)"),
    e("RUSTY-E152", "t! names no message", "use a key that exists in messages/<locale>.toml, dotted through its tables (`home.title` for `[home] title = \"…\"`); the error names the nearest key"),
    e("RUSTY-E153", "a message is missing from a locale", "add the key to every messages/<locale>.toml file the error lists"),
    e("RUSTY-E154", "t! arguments do not match the message's placeholders", "pass one `name = value` for every `{name}` the message uses in any locale, and nothing else (`count` is also allowed for plural messages)"),
    e("RUSTY-E155", "a plural message without `count`", "write `t!(\"cart.items\", count = n)`: the number picks the `one`/`other`/... form by the locale's plural rules"),
    e("RUSTY-E156", "an app/ folder is named like a locale", "rename the folder: `/fr/…` URLs serve every page in French, so app/fr/ would never be reached"),
    e("RUSTY-E157", "invalid t! call or locale", "write `t!(\"key\")` with a string literal key in a crate with `[i18n]` in rusty.toml, and give `href!(.., locale = \"fr\")` a locale listed there (page links only)"),
    // Runtime.
    e("RUSTY-E500", "a page or handler failed at runtime", "read the message and the file in the log line; return `Err(Error::new(status, ..))` for expected failures"),
    // view! and #[component].
    e("RUSTY-V001", "closing tag without an opening tag", "remove the stray `</tag>` or add the opening tag"),
    e("RUSTY-V002", "unquoted text in view!", "quote text (`<p>\"Hello\"</p>`) and put expressions in braces (`{value}`)"),
    e("RUSTY-V003", "malformed doctype", "write exactly `<!DOCTYPE html>`"),
    e("RUSTY-V004", "unclosed element, fragment or component", "add the closing tag, or write `<tag />`"),
    e("RUSTY-V005", "mismatched closing tag", "close the innermost open tag first"),
    e("RUSTY-V006", "invalid component prop name", "props must be Rust identifiers like `title`"),
    e("RUSTY-V007", "expected an attribute", "write `name=\"value\"`, a bare `name`, `>` or `/>`"),
    e("RUSTY-V008", "invalid attribute value", "use a \"string\", a literal, a name, or {expression}"),
    e("RUSTY-V009", "unsupported literal in an attribute", "use a string, number or bool, or an {expression}"),
    e("RUSTY-V010", "#[component] takes no arguments", "write `#[component]` on its own"),
    e("RUSTY-V011", "async component", "components are synchronous: load data in the page and pass it as a prop"),
    e("RUSTY-V012", "a component cannot take self", "write a free function: `#[component] pub fn Card(title: String) -> View`"),
    e("RUSTY-V013", "invalid component prop pattern", "props must be plain names, like `title: String`"),
    e("RUSTY-V014", "<Suspense> misuse", "write `<Suspense fallback={view! { .. }}>children</Suspense>`: `fallback` is the only prop and children are required"),
    // Images (rusty::image, opengraph_image.rs, rusty build).
    e("RUSTY-E160", "a bad or refused image request", "request `/_rusty/image?url=/file.jpg&w=640&q=75` with a file in public/, a width from RUSTY_IMAGE_SIZES and a quality from 1 to 100; allow remote hosts with RUSTY_IMAGE_REMOTE_PATTERNS=https://images.example.com/**"),
    e("RUSTY-E161", "an image could not be fetched, decoded or encoded", "use a JPEG, PNG, WebP or GIF file; for a remote image, check that its URL answers 200 without a redirect"),
    e("RUSTY-E162", "an image is too large to resize", "use a smaller file, or raise RUSTY_IMAGE_MAX_BYTES (default 20 MiB) or RUSTY_IMAGE_MAX_PIXELS (default 40000000)"),
    e("RUSTY-E163", "too many images are being resized at once", "retry; run `rusty build` so images are resized ahead of time, or raise RUSTY_IMAGE_CONCURRENCY"),
    e("RUSTY-E164", "opengraph_image.rs could not be rendered", "return SVG markup from `image()`: `view! { <svg viewBox=\"0 0 1200 630\"><rect width=\"1200\" height=\"630\" fill=\"#111\"/><text x=\"60\" y=\"320\" font-size=\"72\" fill=\"#fff\">\"Title\"</text></svg> }`"),
    e("RUSTY-E165", "opengraph_image.rs needs the `og` feature", "add \"og\" to the features of the rusty dependency in Cargo.toml (AGENTS.md, \"Optional features\")"),
    e("RUSTY-E166", "opengraph_image.rs has no `pub fn image`", "add `pub fn image(req: &Request) -> View` (or `pub async fn`) returning SVG markup, and optionally `pub const SIZE: (u32, u32) = (1200, 630);`"),
    e("RUSTY-E167", "opengraph_image.rs is in a catch-all folder", "move it to the folder above the `[...name]` folder"),
    e("RUSTY-E168", "the image variants could not be generated", "fix or remove the file named in the error (a JPEG, PNG, WebP or GIF in public/); the app still serves it through /_rusty/image"),

    // Fredrin hosting (`rusty doctor --hosting fredrin`, rusty::files, rusty::rate_limit).
    e("RUSTY-E170", "the wrangler config does not deploy on Fredrin hosting", "compare it with the wrangler.jsonc of a new `rusty new` app: `main` dist/worker/index.js, `assets.directory` dist/assets, no `build.command`, D1 bound as DB without `database_id`, one R2 bucket bound as FILES, `ratelimits` with a period of 10 or 60"),
    e("RUSTY-E171", "a migration does not run on Fredrin hosting", "name migrations/ files 0001_name.sql with a unique number each, keep a file under 10 MB and one SQL statement under 100 KB"),
    e("RUSTY-E172", "the JavaScript-only hosting build is missing", "set \"build\": \"node scripts/hosting-build.mjs\" under \"scripts\" in package.json, copy scripts/hosting-build.mjs from a new `rusty new` app, and commit both with deploy/ and wrangler.jsonc"),
    e("RUSTY-E173", "code that cannot run on Workers", "use rusty::db instead of DATABASE_URL or a Postgres driver, rusty::files instead of std::fs, and no threads or background tasks; put native-only code behind #[cfg(not(target_arch = \"wasm32\"))]"),
    e("RUSTY-E174", "a session or auth cookie without the `__Host-` prefix", "name it `__Host-...` and keep Path=/ and no Domain (or use rusty::session): apps on a shared domain could plant it otherwise"),
    e("RUSTY-E175", "invalid file key", "use `/`-separated names you choose (`photos/42.png`): at most 512 bytes, no empty segment, none starting with a dot, no backslash or colon, not under `_rusty/`"),
    e("RUSTY-E176", "file storage is unavailable", "on Workers bind an R2 bucket as FILES under `r2_buckets` in wrangler.jsonc; natively check that RUSTY_FILES (default .rusty/files) is writable"),
    e("RUSTY-E177", "a rate limiter is unavailable", "declare it under `ratelimits` in wrangler.jsonc: { \"name\": \"RATE_LIMITER\", \"namespace_id\": \"1001\", \"simple\": { \"limit\": 20, \"period\": 60 } }"),
    e("RUSTY-E178", "a template's prebuilt Worker bundle is out of date", "in a Rusty checkout run `cargo run -p rusty-cli -- template-bundles` and commit crates/rusty-cli/bundles/ (needed after a template, dependency or version change); in a project, run `rusty build --target workers`"),

    // Which Rusty an app uses, and which `rusty` command builds it.
    e("RUSTY-E179", "the `rusty` command and the app use different versions of Rusty", "install the `rusty` command of the app's version, or point `rusty` (also under [dev-dependencies]) and `rusty-build` in Cargo.toml at the command's version; the error has both lines"),
    e("RUSTY-E180", "`rusty` or `rusty-build` comes from crates.io", "Rusty is not on crates.io (`rusty` there is someone else's project): use the git dependency the error prints"),
    e("RUSTY-E181", "this `rusty` does not know which commit it was built from", "set RUSTY_PATH=/path/to/rusty (a checkout) before `rusty new`, or install a release or a git revision: `cargo install --locked --git https://github.com/jaequery/rusty --tag v<version> rusty-cli`"),
    // #[island] and on:event.
    e("RUSTY-V015", "`on:event` without a handler", "write `on:click={move |ev| ...}` with the handler in braces"),
    e("RUSTY-V016", "an island takes `children`", "pass data as props, or wrap the island in a #[component] that takes children"),
    e("RUSTY-V017", "a generic island", "islands are looked up by name in the browser: use concrete prop types"),
    e("RUSTY-V018", "an async island", "islands are synchronous: load data in the page and pass it as a prop"),
    e("RUSTY-V019", "#[island] takes no arguments", "write `#[island]` on its own"),
    e("RUSTY-V020", "<JsIsland> misuse", "write `<JsIsland module=\"chart\" props={data} class=\"..\">fallback</JsIsland>`: `module` is required"),
    // Server Actions.
    e("RUSTY-V021", "invalid #[action]", "put `#[action]` (or `#[action(csrf = false)]`) on a `pub async fn name(req: &Request) -> ActionResult` in page.rs"),
    e("RUSTY-V022", "a list in an island has no keys", "give each item a stable key: `for item in items.iter() { <li key={item.id}>..</li> }` (a browser console warning)"),
    e("RUSTY-V023", "`key` without a value", "write `key={item.id}`: a value that identifies the item among its siblings"),
    // <Image>.
    e("RUSTY-V030", "<Image> misuse", "write `<Image src=\"/hero.jpg\" alt=\"What it shows\" width=1200 height=600 sizes=\"100vw\" />`: `src` and `alt` are required (`alt=\"\"` only for decorative images)"),
    // Islands in the browser (console).
    e("RUSTY-H001", "hydration mismatch", "render the same HTML on the server and in the browser: no randomness, clocks or browser-only state while rendering (read those in use_effect and keep them in state)"),
    e("RUSTY-H002", "an island's props could not be read in the browser", "use prop types whose JSON round-trips (Serialize and Deserialize agree)"),
    e("RUSTY-H003", "the islands WASM or an island export is missing", "check the islands build finished and the island is defined in src/islands.rs"),
    e("RUSTY-H004", "a signal was used after its island was disposed", "keep signals inside the island that created them"),
    e("RUSTY-H005", "an island panicked", "read the panic message in the console and fix the island code"),
    e("RUSTY-H006", "a signal was written while it is being read", "read the value first (`let v = s.get();`), then `set` it, instead of writing inside `with`/`update`"),
    e("RUSTY-H007", "a JS island module is missing or has no mount export", "check js/<module>.{js,ts} exists, exports `mount(el, props)`, and the bundle built (`rusty dev` shows errors)"),
    e("RUSTY-H008", "a JS island's mount() or unmount() threw", "read the error in the console and fix the module in js/"),
    e("RUSTY-H009", "a component changed the order of its hooks", "call hooks (use_state, use_effect, signal, ...) at the top of the component, the same ones in the same order on every render: never inside `if`, loops or closures"),
    e("RUSTY-H010", "a hook was called outside a component render", "call hooks in the body of an #[island] or of a #[component] rendered inside one, not in event handlers, effects or server-only pages"),
    e("RUSTY-H011", "too many re-renders", "set state in event handlers, not unconditionally while rendering; give use_effect dependencies that stop changing"),
];

/// The index entry for `code`, if there is one.
pub fn lookup(code: &str) -> Option<&'static ErrorInfo> {
    ERRORS.iter().find(|e| e.code == code)
}

/// The fix for `code`, or an empty string for an unknown code.
pub fn hint(code: &str) -> &'static str {
    lookup(code).map(|e| e.hint).unwrap_or("")
}

/// The docs anchor for `code`: `AGENTS.md#rusty-e005`. Every project serves it at `/AGENTS.md`.
pub fn docs(code: &str) -> String {
    format!("AGENTS.md#{}", code.to_ascii_lowercase())
}

/// Finds the first `[RUSTY-X000]` code in `text`.
pub fn find_code(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(i) = rest.find("[RUSTY-") {
        let candidate = &rest[i + 1..];
        let end = candidate.find(']')?;
        let code = &candidate[..end];
        let tail = &code["RUSTY-".len()..];
        let mut chars = tail.chars();
        if matches!(chars.next(), Some('E' | 'V' | 'H'))
            && tail.len() >= 4
            && chars.all(|c| c.is_ascii_digit())
        {
            return Some(code);
        }
        rest = &rest[i + 1..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_well_formed() {
        let mut seen = std::collections::BTreeSet::new();
        for e in ERRORS {
            assert!(seen.insert(e.code), "duplicate {}", e.code);
            assert_eq!(find_code(&format!("[{}]", e.code)), Some(e.code));
            assert!(!e.title.is_empty() && !e.hint.is_empty(), "{}", e.code);
        }
        assert_eq!(docs("RUSTY-E005"), "AGENTS.md#rusty-e005");
        assert!(hint("RUSTY-E005").contains("rename"));
    }

    #[test]
    fn finds_codes_in_messages() {
        assert_eq!(
            find_code("error: [RUSTY-V002] unexpected `Hello`"),
            Some("RUSTY-V002")
        );
        assert_eq!(
            find_code("[RUSTY-nope] then [RUSTY-E012] x"),
            Some("RUSTY-E012")
        );
        assert_eq!(find_code("no code here"), None);
    }
}
