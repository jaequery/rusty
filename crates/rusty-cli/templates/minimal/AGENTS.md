# AGENTS.md: {{name}}

This is a Rusty app: a Next.js-style web framework written in Rust. Pages are
Rust functions that return HTML built with the `view!` macro and rendered on the server. Routes come from
files in `app/`. This file is the contract for coding agents; follow it exactly. This project was created
from the `{{template}}` template (see [Templates](#templates)).

## Commands

| Command | What it does |
|---|---|
| `rusty dev` | Dev server on http://localhost:3000 (`--port N` to change). Watches `app/`, `src/`, `js/`, `public/`, `content/`, `migrations/`, `package.json` and CSS, rebuilds (or re-bundles `js/`) and reloads the browser. Edits that only change `view!` markup are hot-patched without a rebuild (see "Dev loop"). Compile errors appear in the terminal and in the browser. |
| `rusty dev --json` | The same, printing one JSON event per line on stdout: `ready`, `change`, `build` (`ok`, `kind` = `hot`/`rebuild`/`bundle`, `ms`, `timing`, or `diagnostics`), `hot_skipped` (`reason`), `css`, `stopping`. |
| `rusty build [--json]` | Minified CSS, the `js/` bundles (see JS islands), the islands' WASM (see Islands) and `cargo build --release`, then prerenders every cached page into `.rusty/cache` (see "Static generation"). `--json` prints `{"ok","binary","diagnostics","prerender"}` on stdout. |
| `rusty build --static [--out dist] [--trailing-slash] [--host H]` | The same build, then writes the whole app as plain files for any file server (see "Static generation"). `--json` adds `export` (`out`, `pages`, `files`). |
| `rusty start` | Runs the release build (`--port N`), serving prerendered pages from `.rusty/cache`. Run it from the project root. |
| `rusty routes [--json]` | The route table: every page, API route and layout with its methods, params and file. `--json` is exactly what `/_rusty/routes.json` serves. |
| `rusty doctor --hosting fredrin [--json]` | Checks only what Fredrin hosting asks: the bundle and its size, `wrangler.jsonc`, migrations, cookies. No Rust or network needed. See "Cloudflare Workers". |
| `rusty --version` | The command's version and commit. The app must use the same version: see "Which Rusty this app uses". |
| `rusty doctor [--json]` | Read-only health check: toolchain, Rusty's version (`version`), Tailwind binary and checksum, project layout, route conflicts, the esbuild binary and package manager (checks `esbuild` and `packages`), build speed (`dev-profile`, `linker`, `cranelift`: suggestions only), `cargo check`. Exit 0 when nothing failed, 1 otherwise. |
| `rusty add <pkg>[@version]...` | Adds browser npm packages to `package.json` and the lockfile with npm, pnpm or bun (whichever lockfile the project has, else the first installed). Import them from `js/`. See "JS islands and npm packages". |
| `rusty remove <pkg>...` | Removes them again. |
| `rusty capture <url>` | Saves a site's look as a design reference in `design/refs/<domain>/` (see "To match a site's look"). `--json` for machine output. |
| `rusty build --target workers` | Builds the app as a Cloudflare Worker (wasm32) into `.rusty/workers/`, writes the deploy bundle `deploy/` (commit it) and copies it to `dist/`, and writes `wrangler.jsonc` if it is missing. See "Cloudflare Workers". |
| `rusty preview --target workers` | Builds the Worker quickly (not optimized, in `.rusty/preview/`; `deploy/` and `dist/` are left alone), applies `migrations/` to a local D1 database, then runs `wrangler dev` on it (default port 8787, `--port N`). Run it again after an edit. |
| `npm run build` | Deploy step, no Rust needed (what Fredrin hosting runs): checks the committed `deploy/` is complete and built from these sources (`RUSTY-E107`, `RUSTY-E108`), then copies it to `dist/`. |
| `rusty db migrate` | Applies new `migrations/*.sql` files to the native SQLite database (`.rusty/db.sqlite`). The app also applies them when it starts. |
| `rusty db add-sessions` | Adds a migration creating the `rusty_sessions` table, for `RUSTY_SESSION_STORE=db` (see "Cookies and sessions"). |
| `rusty docker [--json]` | Prints the `docker build` and `docker run` commands for this project's `Dockerfile` (runs nothing). See "Docker". |
| `rusty new <name> --template T ` | Creates a project from `minimal` (default), `blog`, `api-sqlite` or `i18n`, starts a git repository and adds a prebuilt `deploy/`, so the first push deploys. See "Templates". |
| `rusty test [--json]` | Runs `cargo test` (the tests in `tests/`, written with `rusty::test`) and reports each failure as a coded diagnostic with its file and line (`RUSTY-E140`..`RUSTY-E142`). Arguments go to `cargo test`: `rusty test home_page`. `--json` prints one event per line: `building`, `build`, `test` (`name`, `ok`, `diagnostics`), `done`. See "Testing". |
| `cargo check` | The fastest way to type-check without running anything. |
| `curl -s localhost:3000/<path>` | Check a route while `rusty dev` runs. Add `-H 'Accept: text/markdown'` to read a page as Markdown. |

The first build compiles dependencies (one to two minutes on 4 CPUs); later rebuilds take a few seconds, and
markup-only edits apply in well under a second (see "Dev loop").

## Which Rusty this app uses

Rusty is not on crates.io: `rusty` there is someone else's project. `rusty`, its copy under
`[dev-dependencies]` and `rusty-build` in `Cargo.toml` name one version of
https://github.com/jaequery/rusty: `tag = "v0.2.0"` for a release, `rev = "<commit>"` for a `-dev` version
(or a local `path`, when the project was created with `RUSTY_PATH`). Those lines and `Cargo.lock` are the only
record of the version: commit both, and keep the three lines the same.

The `rusty` command must be **exactly** that version. `rusty build`, `rusty dev` and `rusty preview` compare
before building anything and stop with `RUSTY-E179` (`RUSTY-E180` for a crates.io package); `rusty doctor`
reports it as `version`. Two ways to fix it:

```sh
# Install the command this app needs. Linux x64: download the release `tag` names, check it, put it on PATH.
version=v0.2.0 # the `tag` in Cargo.toml
curl -fLO "https://github.com/jaequery/rusty/releases/download/$version/rusty-linux-x64"
curl -fLO "https://github.com/jaequery/rusty/releases/download/$version/rusty-linux-x64.sha256"
sha256sum -c rusty-linux-x64.sha256 && install -D -m 755 rusty-linux-x64 ~/.local/bin/rusty
# Any other platform, or a `rev`: compile it (the error prints the exact line).
cargo install --locked --git https://github.com/jaequery/rusty --tag v0.2.0 rusty-cli
# Or move the app to the command's version: change `tag` on all three lines of Cargo.toml.
```

Plain `cargo build` and `cargo test` need no `rusty` command and skip the comparison. To move the app to a newer
release (the lockfile, the template files to refresh), follow
https://github.com/jaequery/rusty#upgrade-an-existing-app.

## Dev loop

`rusty dev` picks the fastest way to show each save:

- **Hot patch (no build).** An edit that changes only the literal markup of `view!` calls (quoted
  text, attribute values such as `class="..."`, and static elements and attributes) is applied to
  the running app in a few milliseconds. The terminal says `→ hot-patched 1 template in N ms`. Any other
  change (a `{expression}`, an `if`/`for`, a component or its props, code outside `view!`, a new
  or deleted file, `Cargo.toml`) rebuilds, and so does a save that mixes both. The terminal names
  the reason (`hot_skipped` under `--json`).
- **Islands always rebuild.** `src/islands.rs` (and `src/islands/`) is also compiled to WebAssembly, so
  its edits rebuild both sides. Server and browser markup never disagree.
- **Rebuild.** `cargo build` plus a restart. The template's `Cargo.toml` keeps it lean with
  `[profile.dev] debug = "line-tables-only"` and no debug info for dependencies. With `mold`
  installed (Linux), the app links through `mold -run` (`RUSTY_MOLD=0` turns that off). `rusty doctor` reports
  the profile, the linker and Cranelift (nightly only, so never used).

Every reload prints its steps, for example
`Edited app/page.rs → reloaded in 1830 ms (classify 52 · build 1700 · restart 40 · first byte 4 ms)`
or `Edited app/page.rs → hot-patched 1 template in 61 ms (classify 55 · patch 3 · first byte 2 ms)`.
`classify` counts from the first file event (a 50 ms debounce included). `first byte` times a request for the page the
browser last loaded. With `--json` the same numbers are the `build` event's `timing` object
(`classify_ms`, `build_ms`, `restart_ms`, `patch_ms`, `first_byte_ms`), next to `kind` and `ms`.

How it works: in debug builds, `view!` reads its static strings through a table keyed by the call's
file and position. `rusty dev` diffs the saved file against what the running build compiled (the
same lowering the macro uses) and posts only the changed strings to the app's dev-only
`/_rusty/dev/templates` (`RUSTY_DEV=1` plus a per-run token). Release builds compile `view!` exactly as before: no
table, no lookup. Cached pages (`REVALIDATE`) rendered before a patch are dropped.

## File layout

```
app/                      routes (one folder per URL segment)
  layout.rs               root layout: <html>, <head>, <body>; wraps every page
  page.rs                 GET /
  middleware.rs           optional: runs before routes (auth gates, redirects, rewrites, headers)
  globals.css             Tailwind v4 input (@import "tailwindcss" + @theme tokens)
  api/hello/route.rs      GET /api/hello (JSON)
  counter/page.rs         GET /counter: an example page with an island
  chart/page.rs           GET /chart: an example page with a JS island (minimal template)
  opengraph_image.rs      optional: the link-preview PNG, drawn as SVG with view! (feature `og`)
js/chart.ts               a JS island entry: draws a chart with Chart.js from npm (minimal template)
package.json              browser npm packages (`rusty add`) and `npm run build`; commit it with package-lock.json
scripts/hosting-build.mjs `npm run build`: checks deploy/ and copies it to dist/ (plain Node, no Rust)
src/lib.rs                the app: declares modules and includes the route table
src/main.rs               native entry point (`rusty::run(<crate>::app())`); rarely edited
src/components.rs         starter components: Nav, Hero, Button, FeatureGrid, Card, CtaBand, Footer
src/islands.rs            interactive components (#[island]); also compiled to WebAssembly (minimal template)
public/                   static files served at / (public/favicon.svg → /favicon.svg); images for <Image>
build.rs                  generates the route table from app/ on every build
tests/app.rs              example tests (`rusty test`); snapshots go to tests/snapshots/ (commit them)
migrations/               plain SQL migrations (0001_init.sql, ...), when the app has a database
content/posts/            Markdown posts (blog template)
Dockerfile                multi-stage image for the native server; .dockerignore beside it
wrangler.jsonc            Cloudflare Workers config (D1 as DB, R2 as FILES), written by `rusty new`, then yours
deploy/                   the prebuilt Worker + static assets, written by `rusty build --target workers`; commit it
.githooks/pre-commit      rebuilds deploy/ when a commit changes the sources
.github/workflows/        deploy-bundle.yml: the same on push
FREDRIN.md                the short version for Fredrin Workers
dist/                     what wrangler serves: a copy of deploy/ made by `npm run build`; git-ignored
.rusty/                   generated (compiled CSS, JS bundles, island WASM, resized images, Worker build, SQLite file); git-ignored
node_modules/             installed npm packages; git-ignored
```

Put shared code (components, data access, helpers) in `src/` modules declared in `src/lib.rs` and import
them from pages with `use crate::module::Item;`. Other `.rs` files inside `app/` are **not** compiled.

## Routing rules

| File | URL |
|---|---|
| `app/page.rs` | `/` |
| `app/about/page.rs` | `/about` |
| `app/blog/[slug]/page.rs` | `/blog/:slug`. Read it with `req.param("slug")` or take `routes::blog::SlugParams`. |
| `app/docs/[...rest]/page.rs` | `/docs/*rest`: one or more segments, joined with `/`. |
| `app/(marketing)/pricing/page.rs` | `/pricing`. `(group)` folders are not part of the URL. |
| `app/_lib/...` | not routed (folders starting with `_` are private) |
| `app/**/layout.rs` | wraps every page in that folder and below, outermost first |
| `app/api/**/route.rs` | API handlers: `GET`, `POST`, `PUT`, `PATCH`, `DELETE` (and `HEAD`, `OPTIONS`; without a `HEAD` handler, `HEAD` runs `GET`; `HEAD` bodies are always dropped) |
| `action` / `#[action]` fns in `page.rs` | Server Actions: `POST` to the page (`?/name` for named ones), see "Forms and Server Actions" |
| `app/not_found.rs` | the 404 page (inside the root layout) |
| `app/middleware.rs` | runs before route matching for the paths in its `MATCHER` (root only; see "Middleware") |
| `app/**/opengraph_image.rs` | `<folder>/opengraph-image`: a PNG drawn from `view!` SVG, used as `og:image` by the pages at and below that folder (feature `og`, see "Optional features") |
| `app/**/error.rs` | shown when a page at or below that folder fails (inside the layouts at or above it), and in place of a failed `<Suspense>` section (without layouts). The nearest one wins. |

- Static segments win over `[param]`, which wins over `[...rest]`. A trailing slash is ignored.
- A folder has either a `page.rs` or a `route.rs`, never both.
- Files in `public/` are served before routes.

## Links (typed routes)

Never write internal links as strings. The build generates a `routes` module from `app/` (a crate-level
`crate::routes`, so do not name your own module `routes`), and `href!` checks a path against the same
table at compile time. A moved or deleted page, a typo or a missing parameter fails the build with a
`RUSTY-E12x` code and the nearest route.

```rust
use crate::routes;

routes::home()                                   // "/"
routes::about()                                  // "/about" (groups like `(marketing)` are left out)
routes::blog()                                   // "/blog"
routes::blog::slug(&post.slug)                   // "/blog/hello%20world": values are percent-encoded
routes::docs::rest(&["guide", "intro"])          // "/docs/guide/intro" (`[...rest]` takes a list)
routes::api::items::id(42)                       // API routes too
routes::blog::slug("x").query("page", 2).fragment("top")   // "/blog/x?page=2#top"

href!("/about")                                  // checked: RUSTY-E130 if no route matches
href!("/blog/[slug]", slug = post.slug)          // a value for every `[param]` (RUSTY-E131)
href!("/blog/[slug]", slug)                      // shorthand for `slug = slug`
href!("/docs/[...rest]", rest = &parts)
href!("/search", query = [("q", term)], fragment = "results")
href!("/blog/hello#comments")                    // a concrete path is checked too
href!("/about", locale = "fr")                   // another locale (apps with [i18n] in rusty.toml)
routes::about().locale("fr")                     // same, on any Href
```

In an app with locales, page links keep the current request's locale (`/fr/about` while rendering a
French page); API links never get a prefix.

Each item names the route: `routes::<static segments>::<last segment>`, `home` for `/`, `-` becomes `_`.
Both return `rusty::Href`: use it as an attribute (`<a href={routes::about()}>`), as text, with `Display`, or
convert it with `.into()` / `&href` for `String`/`&str` APIs (`Next::Redirect(routes::login().into())`,
`ActionResult::redirect(routes::home())`, `Response::redirect(&routes::home())`).

A dynamic route also gets a params struct (`routes::blog::SlugParams { slug }`, `routes::docs::RestParams { rest: Vec<String> }`,
values decoded). A page or its `metadata` may take it instead of `req: &Request`:

```rust
use crate::routes::blog::SlugParams;
pub async fn page(params: SlugParams) -> Result<View> { .. }          // or page(req: &Request, params: SlugParams)
```

Taking the struct of another route fails the build (`RUSTY-E133`). `params.href()` links back to the page.
`rusty doctor` warns (`RUSTY-E134`) about `href="/…"` strings in `view!` that match no route or public file.

## Internationalization (i18n)

Locales are declared in `rusty.toml` next to Cargo.toml; the build bakes them into `app()`:

```toml
[i18n]
locales = ["en", "fr"]           # the first is the default
default_locale = "en"            # optional
prefix_default = false           # optional: true serves the default under /en/ and redirects `/` (307)
base_url = "https://example.com" # optional: absolute hreflang URLs
```

- Every page is served under `/{locale}/…` too (`app/about/page.rs` → `/about` and `/fr/about`). Do not
  create `app/fr/` folders (`RUSTY-E156`). API routes are never localized (`/fr/api/x` is a 404).
- `req.locale()` is the active locale: the path, else the `rusty-locale` cookie, else `Accept-Language`,
  else the default. `req.path()` has no locale prefix. It never makes a page personal: the page cache keys
  by locale. A language switcher sets the cookie: `req.set_cookie(Cookie::new("rusty-locale", "fr"))`.
- Messages live in `messages/<locale>.toml`, one file per locale, same keys in each:

```toml
# messages/en.toml
[home]
title = "Welcome"
greeting = "Hello, {name}!"
items = { one = "{count} item", other = "{count} items" }   # plural forms: zero one two few many other
```

```rust
view! {
    <h1>{t!("home.title")}</h1>
    <p>{t!("home.greeting", name = user.name)}</p>
    <p>{t!("home.items", count = cart.len())}</p>
    <a href={routes::home().locale("fr")}>"Français"</a>
}
```

`t!` is checked at compile time against every locale: unknown key `RUSTY-E152`, key missing from a locale
`RUSTY-E153`, placeholder/argument mismatch `RUSTY-E154`, plural message without `count` `RUSTY-E155`.
It returns a `String`, escaped by `view!`. When you add a message, add it to every `messages/*.toml`.
Every page automatically gets `<html lang>`, `hreflang` alternates (+ `x-default`) and `og:locale`;
`/fr/llms.txt` lists French URLs; `rusty build --static` writes every locale (`fr/about.html`).

## Function signatures

Each file exports one public function. It may be `async`. The build checks the signatures and fails with a
`RUSTY-Exxx` code naming the file and line.

```rust
// page.rs: one of
pub fn page() -> View
pub fn page(req: &Request) -> View
pub async fn page(req: &Request) -> Result<View>     // `?` works; Err renders error.rs
pub fn page(params: routes::blog::SlugParams) -> View   // this route's params struct (see "Links")
pub fn page(req: &Request, params: routes::blog::SlugParams) -> View

// layout.rs: one of
pub fn layout(children: View) -> View
pub async fn layout(req: &Request, children: View) -> View

// route.rs: any of GET POST PUT PATCH DELETE HEAD OPTIONS
pub async fn GET(req: Request) -> Response           // or no argument
pub async fn POST(req: Request) -> Result<Json<MyType>>

// not_found.rs
pub fn page() -> View                                // or page(req: &Request)

// error.rs
pub fn page(err: &Error) -> View                     // or page(req: &Request, err: &Error)

// middleware.rs (root only; see "Middleware")
pub fn middleware(req: &Request) -> Next
pub async fn middleware(req: &Request) -> Result<Next>  // Err renders error.rs
pub const MATCHER: &[&str] = &["/admin", "/admin/*rest"];  // optional; default: every path

// page.rs and layout.rs may also export (sync or async, with or without `req`):
pub fn metadata() -> Metadata
pub async fn metadata(req: &Request) -> Result<Metadata>

// page.rs may also export Server Actions (see "Forms and Server Actions"):
pub async fn action(req: &Request) -> ActionResult   // a plain POST to the page
#[action] pub async fn create(req: &Request) -> Result<ActionResult>   // POST ?/create

// page.rs may also export cache settings (see "Caching"):
pub const REVALIDATE: Option<u64> = Some(60);       // seconds; None = not cached
pub const DYNAMIC: rusty::cache::Dynamic = rusty::cache::Dynamic::Auto;

// a dynamic page.rs ([slug], [...rest]) may list its params (see "Static generation"):
pub fn generate_static_params() -> Vec<Params>      // or async, or -> Result<Vec<Params>>
```

Return `Err(Error::not_found())` from a page to render the 404 page. Use `Error::new(status, "message")`
for other statuses. Any `std::error::Error` converts with `?` (status 500).

Route handlers return anything that implements `IntoResponse`: `Response`, `Json(value)`, `View` (HTML),
`String` (text), `(status, body)`, `()` (204), or `Result<T>` (errors become JSON
`{"error":{"status":..,"message":..}}`).

`Request` gives `method()`, `path()`, `param(name)`, `query_param(name)`, `header(name)`, `cookie(name)`,
`cookies()`, `body()`, `text()`, `json::<T>()`, `form::<T>()`, `form_fields()`, `multipart()`,
`action_data()`, `manifest()` (the route table), `matches(pattern)`, `set_response_header(k, v)`, and `set_cookie(Cookie)`,
`signed_cookie(name)`, `encrypted_cookie(name)` and `session().await` (see "Cookies and sessions").
`Response` has `html`, `text`, `json`, `redirect`, `new(status)`, `.status(n)`, `.header(k, v)`
(replaces), `.append_header(k, v)`, `.set_cookie(Cookie)` and `.delete_cookie(name)`.

## `view!` syntax

```rust
use rusty::prelude::*;

view! {
    <section class="card" data-id={post.id}>
        <h2>{&post.title}</h2>                              // {expr}: escaped
        <p>"Text is always quoted. " {count} " items"</p>   // whitespace is exactly what is quoted
        <input type="checkbox" checked disabled={!editable} /> // boolean attributes
        <a href={format!("/blog/{}", post.slug)}>"Read"</a>
        {raw(trusted_svg)}                                  // raw(): the only way to skip escaping
        if posts.is_empty() {
            <p>"No posts yet."</p>
        } else if let Some(first) = posts.first() {
            <p>{&first.title}</p>
        }
        for post in posts.iter() {
            <li key={post.id}>{&post.title}</li>          // key: used inside islands only
        }
        {items.iter().map(|i| view! { <li>{i}</li> })}       // iterators of views
        <Card title="Hello" highlighted>                    // a component, with children
            <p>"body"</p>
        </Card>
        <>"fragments"</>
    </section>
}
```

- **Text must be in quotes.** `<p>Hello</p>` is a compile error (`RUSTY-V002`); write `<p>"Hello"</p>`.
- `{expr}` accepts `View`, `String`, `&str`, numbers, `char`, `Option<T>`, `Vec<T>` and iterator adapters
  (`map`, `filter`, ...). Everything except `View` is HTML-escaped.
- Attribute values: `"literal"`, a number, `true`/`false`, a variable name, or `{expression}`.
  `Option` values render only when `Some`; `bool` values render a bare attribute when `true`.
- Text inside `<style>` and `<script>` is not escaped. Prefer Tailwind classes over `<style>`.
- `<br>`, `<img>`, `<input>`, `<meta>`, `<link>` and the other void elements need no closing tag.
- Closing tags must match; errors point at the exact tag.

### Components

```rust
use rusty::prelude::*;

#[component]
pub fn Card(title: String, highlighted: bool, children: View) -> View {
    view! { <section class={if highlighted { "card hi" } else { "card" }}><h2>{title}</h2>{children}</section> }
}
```

Every argument is a prop. Props go through `Into`, so `title="Hello"` works for a `String`. Write a
`children: View` argument to accept nested markup. Components are synchronous; load data in the page.

## How to add things

**A page.** Create `app/<path>/page.rs`:

```rust
use rusty::prelude::*;

pub fn page() -> View {
    view! { <main class="mx-auto max-w-2xl p-8"><h1 class="text-3xl">"About"</h1></main> }
}
```

**A dynamic page.** Create `app/blog/[slug]/page.rs`, then request `/blog/hello`:

```rust
use rusty::prelude::*;

pub async fn page(req: &Request) -> View {
    let slug = req.param("slug").unwrap_or_default();
    view! { <h1>{slug}</h1> }
}
```

**A layout.** Create `app/<path>/layout.rs`. It wraps every page at and below `<path>`:

```rust
use rusty::prelude::*;

pub fn layout(children: View) -> View {
    view! { <div class="mx-auto max-w-3xl">{children}</div> }
}
```

Only the root layout (`app/layout.rs`) renders `<html>`, `<head>` and `<body>`.

**Title, description and social tags.** Export `metadata()` from a `page.rs` or `layout.rs`. Do not write
`<title>` or `<meta name="description">` by hand: Rusty inserts the merged tags (HTML-escaped) before
`</head>`.

```rust
use rusty::prelude::*;

// app/layout.rs: defaults for every page. The template applies to titles set below this file.
pub fn metadata() -> Metadata {
    Metadata::new().title("Acme").title_template("%s · Acme").description("Acme makes things")
}

// app/blog/[slug]/page.rs: "Hello · Acme"
pub async fn metadata(req: &Request) -> Result<Metadata> {
    let slug = req.param("slug").unwrap_or_default();
    Ok(Metadata {
        title: Some(slug.to_string()),
        canonical: Some(format!("https://acme.dev/blog/{slug}")),
        open_graph: Some(OpenGraph { kind: Some("article".into()), images: vec!["/og.png".into()], ..Default::default() }),
        twitter: Some(Twitter { card: Some("summary_large_image".into()), ..Default::default() }),
        ..Default::default()
    })
}
```

Fields: `title`, `absolute_title` (skips templates), `title_template`, `description`, `keywords`, `robots`,
`canonical`, `open_graph`, `twitter`, `icons` (`Icon::new("/favicon.svg").mime("image/svg+xml")`) and
`other` (`.meta(name, content)`). Merging goes from the outermost layout to the page: the deeper file wins
field by field (`open_graph`/`twitter` too). `metadata()` runs alongside the page; an `Err` fails the page.

**A slow section (streaming).** Wrap it in `<Suspense>`. The page shell (layouts, `<head>`, everything
outside `<Suspense>`) is sent at once; the section follows when its data is ready.

```rust
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let id = req.param("id").unwrap_or_default().to_string();   // owned: the section outlives `req`
    view! {
        <h1>"Dashboard"</h1>
        <Suspense fallback={view! { <p class="animate-pulse">"Loading stats…"</p> }}>
            <Stats stats={load_stats(&id).await?} />           // `.await` and `?` work here
        </Suspense>
    }
}
```

- The children of `<Suspense>` render in an `async move` block: use `.await`, and `?` for anything that
  converts into `Error`. Move owned values in (clone `String`s out of `req` first).
- Browsers with JavaScript see the `fallback`, and then the section is swapped in by a tiny inline script.
  Without JavaScript, and on the first visit, the response pauses at the section and continues in order,
  so the page is correct without JavaScript. Bots, `HEAD`, `Accept: text/markdown` and client navigations
  (`x-rusty-nav: 1`) get the whole page at once. The response header `x-rusty-render` says which happened (`streamed-in-order`,
  `streamed-out-of-order`, `buffered`).
- If a section fails (`Err` or panic), the nearest `error.rs` renders in its place, without layouts, and the
  log shows `RUSTY-E050`. The status stays 200 because the shell was already sent.
- Function form: `{suspense(fallback, async move { .. })}`. Several sections load concurrently, and they
  may nest.
- Check it: `curl -sN $URL/dashboard` prints the shell at once and the section later.

**An API route.** Create `app/api/<name>/route.rs`:

```rust
use rusty::prelude::*;

pub async fn GET(req: Request) -> Response {
    Response::json(&json!({ "ok": true, "id": req.param("id") }))
}

pub async fn POST(req: Request) -> Result<Json<rusty::serde_json::Value>> {
    let body: rusty::serde_json::Value = req.json()?;   // 400 if the body is not JSON
    Ok(Json(body))
}
```

A method that is not exported answers `405` with an `Allow` header.

**Styles.** Use Tailwind v4 utility classes in `class="..."` attributes in `app/**/*.rs` and `src/**/*.rs`.
Design tokens live in the `@theme` block of `app/globals.css`: `--color-accent` gives `bg-accent`,
`text-accent` and so on. `--breakpoint-desk` gives the `desk:` variant (900px and up). Fonts are
self-hosted in `public/fonts/`. Class names must appear literally in the source: build them with
`if`/`match` choosing between complete strings, never by concatenating fragments.

**Starter components.** `src/components.rs` has a polished set in the app's dark theme. Import them
with `use crate::components::{Nav, Hero, Button, GhostButton, FeatureGrid, Feature, Card, CardGrid, CtaBand, Footer, Link};`:

```rust
let links = vec![Link::new("Docs", "/docs"), Link::new("Pricing", "/pricing")];
view! {
    <Nav brand="Acme" links={links.clone()} />
    <Hero eyebrow="New" title="Ship it." lead="One sentence about the product.">
        <Button href="/start" label="Get started" />
        <GhostButton href="/docs" label="Read the docs" />
    </Hero>
    <FeatureGrid title="Why" features={vec![Feature::new("Fast", "Rendered on the server.")]} />
    <CardGrid>
        <Card eyebrow="Guide" title="Install" href="/docs/install"><p>"Two commands."</p></Card>
    </CardGrid>
    <CtaBand title="Try it today." body="Free while in beta."><Button href="/start" label="Start" /></CtaBand>
    <Footer brand="Acme" links={links} note="© Acme" />
}
```

Every prop is required (`children` is the markup between the tags). The components use only the `@theme`
tokens (`ink`, `panel`, `line`, `paper`, `muted`, `faint`, `accent`, `rounded-card`, the two fonts).
**To restyle the whole app, change token values in `app/globals.css`, not classes**: keep the names,
change the values. For example, a light theme:

```css
@theme {
  --color-ink: #fafaf9;    /* page background */
  --color-panel: #f4f4f1;  /* cards, panels */
  --color-line: #e2e0da;   /* borders */
  --color-paper: #1c1b19;  /* main text */
  --color-muted: #5f5d57;  /* secondary text */
  --color-faint: #8a877f;
  --color-accent: #2f5bea; /* buttons, links, highlights */
  --radius-card: 0.75rem;  /* rounder cards and buttons */
}
```

Edit a component's classes only to change that one component. Add new tokens to `@theme` rather than
hard-coding colors (`bg-[#123456]`).

**An interactive component.** Add an `#[island]` to `src/islands.rs` and render it from a page. See
[Islands](#islands).

**To match a site's look.** Run `rusty capture https://example.com` (it needs Chrome or Chromium; see
`RUSTY-E060`), then read `design/refs/example.com/README.md` and follow it:

1. Look at `desktop.png` and `mobile.png`. Read `layout.md`: one entry per section, with its height,
   columns, alignment, background, headings and buttons. The text there is placeholder text of the
   same length.
2. Add `@import "../design/refs/example.com/theme.css";` to `app/globals.css` on the line after
   `@import "tailwindcss"`. Delete clashing tokens from the template's own `@theme` block (it comes
   later and wins). The tokens become utilities: `bg-background`, `text-foreground`, `bg-accent`,
   `font-sans`, `text-4xl`, `rounded-lg`, `md:` and so on.
3. Build one `#[component]` per section in `src/`, in the same order, using those utilities.
4. Fill it with the person's own content. The pack never contains the site's text, images, logos or
   fonts. Do not fetch them, and do not reproduce the site's logo or trademarks.

`rusty capture` obeys `robots.txt` (`--respect-robots=false` turns that off; use it only with the
owner's permission). It sends no cookies and downloads no assets.

**Static files.** Put them in `public/`. `public/img/logo.svg` is served at `/img/logo.svg`.

## Machine-readable endpoints

| Endpoint | What it serves |
|---|---|
| `/AGENTS.md` | this file |
| `/llms.txt` | an index of the docs, every page and every API route ([llms.txt](https://llmstxt.org) format). Always served. |
| `/_rusty/routes.json` | the route table (same as `rusty routes --json`). Served under `rusty dev`; in production only with `RUSTY_EXPOSE_ROUTES=1`. |
| `/_rusty/nav.js` | the client navigation script every page loads (see Client navigation). |
| any page with `Accept: text/markdown` | the page converted to Markdown (headings, links, lists, tables, code), `content-type: text/markdown`. Pages send `Vary: Accept`. |

`/_rusty/routes.json` looks like this. `kind` is `page`, `route` (API) or `layout`; `layouts` is the chain that wraps
the entry, outermost first. `middleware` is `null`, or `{"file": "app/middleware.rs", "matcher": [..] or null, "async": bool}`:

```json
{
  "app": "{{name}}",
  "routes": [
    { "path": "/", "kind": "layout", "methods": [], "params": [], "file": "app/layout.rs", "layouts": [], "async": false },
    { "path": "/", "kind": "page", "methods": ["GET", "HEAD"], "params": [], "file": "app/page.rs", "layouts": ["app/layout.rs"], "async": false },
    { "path": "/api/hello", "kind": "route", "methods": ["GET"], "params": [], "file": "app/api/hello/route.rs", "layouts": [], "async": true }
  ],
  "not_found": null,
  "error": null,
  "middleware": null
}
```

To add to `/llms.txt`, create `app/llms.txt`: its contents are appended to the generated index (use `## Section`
headings and `- [name](url): notes` lists). To replace the index, call `app().with_llms_txt(include_str!("../llms.txt"))`
in `src/main.rs` (native only: the Worker builds `app()` as generated, so on Workers use `app/llms.txt`).
A file at `public/llms.txt` is served instead of both.

## Database (`rusty::db`)

One async API over SQLite: a local file natively, Cloudflare D1 (bound as `env.DB`) on Workers, which
Fredrin hosting provides. Turn it on in `Cargo.toml`:

```toml
rusty = { ..., features = ["workers", "db"] }
```

Write the schema as plain SQL files in `migrations/`, applied in name order and recorded in
`d1_migrations`: `0001_init.sql`, `0002_add_tags.sql`, and so on. Never edit a migration that has
shipped; add a new one. Natively the app applies new ones when it starts (`rusty dev`, `rusty start`,
Docker; `RUSTY_MIGRATE=0` turns that off; `rusty db migrate` applies them without starting it), and
`rusty dev` restarts the app when a file in `migrations/` changes. `rusty preview --target workers`
applies them to the local D1, and the host applies them on deploy. The `api-sqlite` template is a
complete example.

```sql
-- migrations/0001_init.sql
CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL);
```

```rust
// app/api/notes/route.rs
use rusty::db::{db, params};
use rusty::prelude::*;

#[derive(rusty::serde::Serialize, rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Note { id: i64, body: String }

pub async fn GET() -> Result<Json<Vec<Note>>> {
    let notes = db()?.query("SELECT id, body FROM notes ORDER BY id", params![]).await?;
    Ok(Json(notes))
}

pub async fn POST(req: Request) -> Result<(u16, Json<rusty::serde_json::Value>)> {
    let body: String = req.json::<rusty::serde_json::Value>()?["body"].as_str().unwrap_or("").into();
    let done = db()?.execute("INSERT INTO notes (body) VALUES (?1)", params![body]).await?;
    Ok((201, Json(json!({ "id": done.last_insert_id }))))
}
```

- `db()?` returns the database handle (`RUSTY-E087` if it cannot be opened or `DB` is not bound).
- `query::<T>(sql, params)` returns `Vec<T>`, `query_one::<T>` returns `Option<T>`. Rows deserialize
  with serde from `{column: value}`, so `T` can be a struct or `rusty::serde_json::Value`.
- `execute(sql, params)` returns `Executed { rows_affected, last_insert_id }`. `execute_batch(sql)` runs
  several statements without parameters.
- Bind values with `?1`, `?2`... and `params![a, b]`, or `params![]` for none. `Option` binds `NULL`.
  Never format values into SQL strings.
- Natively the file is `.rusty/db.sqlite` (`RUSTY_DB` to change it), and a query runs on the request's
  thread, so keep queries short and indexed. On D1, integers travel as JavaScript numbers, so they are
  exact up to 2^53. On both, a float with no fractional part (`3.0`) reads back as an integer.

## Cookies and sessions

Rusty has no built-in login; it gives the pieces. Everything below works in pages, layouts, `metadata()`
and `route.rs` handlers, natively and on Workers.

```rust
use rusty::prelude::*;   // Cookie, SameSite

// Read (decoded; a name sent twice: the first wins).
let theme = req.cookie("theme");                     // Option<String>

// Set from a page or layout (Next.js `cookies().set`): added to this response.
req.set_cookie(Cookie::new("theme", "dark").max_age(60 * 60 * 24 * 365));
req.delete_cookie("old");

// Or on a handler's response (several cookies = several Set-Cookie headers).
Response::json(&body).set_cookie(Cookie::new("seen", "1")).delete_cookie("old")
```

- `Cookie::new(name, value)` defaults: `Path=/`, `HttpOnly`, `SameSite=Lax`, `Secure` (off only under
  `rusty dev`). Builders: `.max_age(secs)`, `.expires_at(unix_secs)`, `.path(p)`, `.domain(d)`,
  `.secure(bool)`, `.http_only(bool)`, `.same_site(SameSite::Strict)`. `__Host-`/`__Secure-` names are
  always `Secure`; `__Host-` needs `Path=/` and no `Domain`. Values are percent-encoded for you. A cookie
  with an invalid name or attribute is dropped with `RUSTY-E098`.
- Session, auth and CSRF cookies on a shared host (Fredrin hosting serves apps under `fredrin.dev`) must use
  a `__Host-` name, so a neighbouring app cannot plant them.
- Reading or setting a cookie, or reading the session, makes a cached page personal: it is never stored
  (`x-rusty-cache: BYPASS`). In a streamed page, set cookies in the page body: a cookie set inside a
  `<Suspense>` section comes after the head was sent and is dropped (`RUSTY-E098`).

**Signed and encrypted cookies** need `RUSTY_SECRET` (comma-separated secrets, 32+ bytes each, newest first;
`openssl rand -base64 48`; on Workers `wrangler secret put RUSTY_SECRET`). To rotate, put the new secret
first and remove the old one once its cookies expired. Without it they fail with `RUSTY-E095` (the server
logs it at start); `rusty dev` and `rusty preview` use a random one.

```rust
req.set_cookie(Cookie::new("__Host-cart", cart_id).signed()?);     // value + HMAC-SHA256, visible
req.set_cookie(Cookie::new("__Host-prefs", json).encrypted()?);    // XChaCha20-Poly1305, hidden
let cart = req.signed_cookie("__Host-cart");         // None if missing or tampered with
let prefs = req.encrypted_cookie("__Host-prefs");
```

**Sessions**: `req.session().await?` returns a `rusty::session::Session`.

```rust
pub async fn page(req: &Request) -> Result<View> {
    let session = req.session().await?;
    let visits = session.get::<u64>("visits").unwrap_or(0) + 1;
    session.insert("visits", &visits)?;
    Ok(view! { <p>"Visits: " {visits}</p> })
}
```

- `get::<T>(key)`, `insert(key, &value)` (any serde type), `remove(key)`, `contains(key)`, `is_new()`.
- `regenerate_id()` on every privilege change (sign in, sign out, role change), so an ID someone learned
  earlier stops working. `clear()` signs out: drops the data, the stored session and the cookie.
- A session with no data sets no cookie. The cookie is `__Host-rusty-session` (`Secure`, `HttpOnly`,
  `SameSite=Lax`). Expiry: `RUSTY_SESSION_MAX_AGE` (default 30 days) and idle timeout `RUSTY_SESSION_IDLE`
  (default 7 days).
- Stores (`RUSTY_SESSION_STORE`): `cookie` (default) keeps the session encrypted in the cookie (no database,
  about 3 KB at most, `clear()` cannot revoke a stolen copy); `db` keeps a random 256-bit ID in a signed
  cookie and the data in the `rusty_sessions` table (feature `db`; SQLite natively, D1 on Workers; run
  `rusty db add-sessions` then `rusty db migrate`). Prefer `db` for logins. Custom stores implement
  `rusty::session::SessionStore` and register with `rusty::session::set_store` in `main`.
- Sessions are saved after the page shell or the handler. Values changed inside a `<Suspense>` section
  are not saved (`RUSTY-E098`).

**Passwords** (feature `auth`: `features = ["workers", "auth"]`): `rusty::auth::hash_password(&pw)?` returns
an Argon2id PHC string to store; `rusty::auth::verify_password(&pw, &hash)` returns `bool`. Never store or log
plain passwords, and call `session.regenerate_id()?` after a successful sign-in.

## Middleware

`app/middleware.rs` runs before route matching, once per request, for every URL its `MATCHER` covers: protect
whole sections (`/admin/*`, `/app/*`), redirect old URLs, rewrite, or add headers in one place. Root only: a
`middleware.rs` in a sub-folder is `RUSTY-E110`; narrow the root one with `MATCHER` instead.

```rust
// app/middleware.rs
use rusty::prelude::*;

// Optional. Route syntax: `/path`, `:param`, `*rest` (one or more segments, last).
// `/admin/*rest` does not match `/admin` itself: list both. Without MATCHER: every path.
pub const MATCHER: &[&str] = &["/admin", "/admin/*rest"];

pub async fn middleware(req: &Request) -> Result<Next> {
    // To treat paths differently inside, use `req.matches("/admin/users/*rest")`, never
    // `req.path() == ..`: `req.path()` is raw, and `//admin` or `/%61dmin` reach `/admin` too.
    let session = req.session().await?;
    if session.get::<bool>("admin") != Some(true) {
        return Ok(Next::Redirect(format!("/login?next={}", req.path())));
    }
    req.set_response_header("x-frame-options", "DENY");
    Ok(Next::Continue)
}
```

- `Next::Continue`: go on to the route. `Next::Redirect(url)`: `307` to `url`. `Next::Respond(response)`: send
  it, no route runs (`Response::text("Forbidden").status(403)`). `Next::Rewrite("/other?x=1")`: serve that route
  while the browser keeps its URL; params come from the new path, its query (if any) replaces the old one.
  Middleware does not run again for it, so rewrites cannot loop. A target that is not a path on this site
  (`//host`, a full URL, a `#fragment`, `/_rusty/*`) is `RUSTY-E113` and a 500.
- Headers set with `req.set_response_header(k, v)` and cookies set with `req.set_cookie(..)` (or session
  changes) are added to the response, whatever the outcome. A header replaces the route's header of the
  same name, except `vary`, which is merged. Invalid names, values with line breaks, `set-cookie` and
  framework headers (`content-length`, `transfer-encoding`, `connection`) are dropped with `RUSTY-E114`.
- `Err(..)` (or `?`) renders `error.rs`, or `not_found.rs` for `Error::not_found()`; on a URL an API route
  serves it is JSON like a handler's error (`{"error":{"status","message"}}`). A panic is a 500.
- Signature: `middleware(req: &Request)`, sync or async, returning `Next` or `Result<Next>` (`RUSTY-E111` when
  missing, `RUSTY-E009` for other arguments). `MATCHER` must be a `pub const` list of string literals
  (`RUSTY-E112`); `rusty routes` and `/_rusty/routes.json` show it.
- Never runs for framework files (`/_rusty/*`, `/llms.txt`) or static files (`public/`, `/AGENTS.md`), which
  are served before it, even when `MATCHER` matches them. It runs on every method, and for URLs with no route
  (before the 404).
- **Page cache:** middleware runs before the cache lookup, so a gate also protects cached pages, and a
  redirect or `Respond` is never cached. Headers it sets are added to every response (a `HIT` too) and never
  stored. If it loads the session or sets a cookie, the page renders `BYPASS` (never stored). A rewrite
  is cached under the rewritten path, so choosing a variant from a cookie (`/` → `/variant/b`) keeps one
  copy per variant.
- Same code natively and on Workers; `App::handle` and `App::handle_stream` both run it (streamed pages
  get its headers and cookies in their head).

## Forms and Server Actions

A form posts to its page; a Rust function in that `page.rs` handles it (Next.js Server Actions, SvelteKit
form actions). It works with JavaScript off (normal POST, then a `303` redirect or the re-rendered page) and,
with the navigation script, without a page reload.

```rust
// app/items/new/page.rs
use rusty::prelude::*;
use rusty::form::{field_error, invalid, value};

#[derive(serde::Deserialize)]
struct NewItem {
    title: String,
    #[serde(default)]
    urgent: bool,            // a checkbox: absent when unchecked, so `default`
}

pub fn page(req: &Request) -> View {
    let data = req.action_data();   // Some(..) when an action re-rendered this page
    view! {
        <form method="post">
            <input name="title" value={value(data, "title")} aria-invalid={invalid(data, "title")}
                aria-describedby="title-error" />
            {field_error(data, "title")}
            <label><input type="checkbox" name="urgent" />" Urgent"</label>
            <button>"Add"</button>
        </form>
    }
}

/// A plain `POST /items/new`.
pub async fn action(req: &Request) -> Result<ActionResult> {
    let item: NewItem = req.form()?;
    let mut errors = FieldErrors::new();
    errors.check("title", !item.title.trim().is_empty(), "Give it a title");
    if !errors.is_empty() {
        return Ok(ActionResult::invalid(errors));        // 422, the page again with errors + values
    }
    // ... save it, then
    rusty::cache::revalidate_path("/items");              // if /items is cached
    Ok(ActionResult::redirect("/items"))                  // 303
}

/// `POST /items/new?/archive` (or a `_action=archive` field / button `name="_action" value="archive"`).
#[action]
pub async fn archive(req: &Request) -> Result<ActionResult> { Ok(ActionResult::ok().message("Archived")) }
```

- **Discovery.** `rusty-build` finds `pub [async] fn action` and every fn marked `#[action]` in `page.rs`.
  Each must be `pub` (`RUSTY-E004`) and take `()` or `(req: &Request)` (`RUSTY-E009`). They live in
  `page.rs`, next to the page they re-render, because a failed submission shows that same page with the
  errors. A page with actions answers `POST` (others still answer `405`); an unknown `?/name` is `404`
  (`RUSTY-E018`). `rusty routes --json` lists them under `actions`.
- **Results** (`ActionResult`): `redirect(path)` → `303 See Other`; `invalid(errors)` → the page again with
  `422`; `fail(status, errors)`; `ok()` → the page again with `200` and `data.ok == true`; `.message(..)`
  and `.data(&value)` add to a re-render; `json(&value)` or `response(Response)` answer as is. An `Err`
  renders the nearest `error.rs`. Return `Result<ActionResult>` to use `?`.
- **Re-rendering.** The page reads `req.action_data()`: `values` (the submitted text fields, so inputs keep
  what was typed; do not fill passwords back in), `errors`, `message`, `ok`, `data`. Helpers in
  `rusty::form`: `value(data, name)`, `invalid(data, name)` (for `aria-invalid`) and `field_error(data, name)`
  (`<p id="name-error" class="field-error" role="alert" data-rusty-error="name">`). A re-render is never
  cached.
- **Parsing.** `req.form::<T>()` deserializes urlencoded or multipart text fields with serde (the query for
  `GET`): repeated names fill a `Vec`, `on`/`true`/`1` is `true`, an empty field is `None` for an `Option`,
  a missing field needs `#[serde(default)]`. A field that does not parse fails with `400` (`RUSTY-E015`):
  take numbers as `String` and validate them yourself for friendly messages. `req.form_fields()` gives
  the raw pairs.
- **Uploads.** `<form method="post" enctype="multipart/form-data">`, then `req.multipart()?`: `.field(name)`,
  `.form::<T>()`, `.file(name)`, `.files()`. A `FilePart` has `name()`, `filename()` (last path component,
  control characters removed: still never a path), `content_type()` (what the client claims),
  `detected_type()` / `extension()` (from the first bytes: png, jpeg, gif, webp, avif, pdf, zip),
  `bytes()`, `len()`. An empty file input sends no file. Save it with
  `rusty::files::put(&format!("photos/{id}.{ext}"), file.bytes(), file.detected_type().unwrap_or("")).await?` and
  your own `id`; never trust the client's name or type.
- **Stored files.** `rusty::files::{put, get, delete}` keep them in the R2 bucket bound as `FILES` on Workers and
  in `.rusty/files` natively (`RUSTY_FILES`). There is no public URL: serve them from a `route.rs` that
  checks who may read them, `rusty::files::get(&key).await?` gives an `Option<StoredFile>` (`bytes`,
  `content_type`) that is a response (`into_response()`: `nosniff`, HTML and SVG as downloads). Bad keys are
  `RUSTY-E175`, a missing bucket `RUSTY-E176`.
- **Limits.** The whole body: `RUSTY_MAX_BODY` (default 10 MiB) → `413` (`RUSTY-E014`), checked by the app
  and while the native and Workers servers read it. Each file: `RUSTY_MAX_FILE_SIZE` (default 5 MiB) →
  `413` (`RUSTY-E016`). At most 1000 fields or parts.
- **Cross-site posts are refused** (`403`, `RUSTY-E017`). Every HTML response gets a hidden
  `_rusty_csrf` field inside each `<form method="post">` that posts to this site (never in forms to other
  origins, never in a cached page), and the visitor gets a `__Host-rusty-csrf` cookie (a random token signed
  with `RUSTY_SECRET`; on `localhost`/`127.0.0.1` it is `rusty-csrf` without `Secure`, since browsers refuse
  `__Host-` cookies over plain http). An action runs only if the field (or an `x-rusty-csrf` header) matches the cookie,
  `Origin` (when sent) is this host, and `Sec-Fetch-Site` (when sent) is `same-origin`. You write nothing
  for it. Needs `RUSTY_SECRET` in production (without it every action is refused). Behind a proxy that
  rewrites `Host`, forward `X-Forwarded-Host` or list your origins in `RUSTY_ALLOWED_ORIGINS`. A webhook that
  posts to a page: `#[action(csrf = false)]` (better: a `route.rs`, which is never checked).
- **No reload with JavaScript on.** POST forms to this site are sent with `fetch`. While pending the form
  has `aria-busy="true"` and `data-pending` (style it: `form[data-pending] button { opacity: .5 }`), and a
  second submit is ignored. A redirect becomes a client navigation; a re-render is swapped in place, keeps
  the scroll position and focuses the first `aria-invalid="true"` field; a JSON answer fires
  `rusty:action` on the form (`detail: { status, json }`). `data-rusty-reload` on the form submits it
  normally.
- **A lost connection never resends the form.** The action may have run even though its answer did not
  arrive, so the form stops being pending, keeps its values and fires `rusty:action` with
  `detail: { status: 0, json: null, error }`. Nothing is shown by default: listen for `status === 0`, say
  that the result is unknown, and let the visitor decide whether to send it again.

## Caching (ISR)

Pages are rendered on every request unless `page.rs` opts in. Caching works like Next.js incremental static
regeneration, natively and on Workers:

```rust
// app/blog/[slug]/page.rs
pub const REVALIDATE: Option<u64> = Some(60);   // serve the stored copy for 60 s, then refresh it
```

| Setting | Effect |
|---|---|
| `REVALIDATE: Option<u64> = Some(n)` | stored for `n` seconds, then stale-while-revalidate |
| `REVALIDATE = None` or `Some(0)` (the default) | not cached |
| `DYNAMIC = Dynamic::ForceDynamic` | never cached, whatever `REVALIDATE` says |
| `DYNAMIC = Dynamic::ForceStatic` | cached until revalidated on demand (or for `REVALIDATE` seconds if set) |

Both must be `pub const` (`RUSTY-E090`). `Dynamic` is `rusty::cache::Dynamic`.

Every cached page answers with `x-rusty-cache`:

| Value | Meaning |
|---|---|
| `MISS` | no stored copy: rendered now and stored |
| `HIT` | served from the cache, inside the window |
| `STALE` | past the window: the old copy is served while the page re-renders in the background (once); the next request gets the new copy |
| `BYPASS` | rendered and not stored (see below) |

- The key is the path, the query string and the variant (HTML, or Markdown for `Accept: text/markdown`).
- A cached page is rendered fully (`<Suspense>` sections resolved) and sent in one piece, not streamed.
- Never cached (`BYPASS`): requests with an `Authorization` header; renders that read any request header
  (`req.header("cookie")`, `req.headers()`, ...): the output may differ per visitor; renders that read data
  cached with `Some(0)`; responses that are not `200` or set a cookie; pages where a `<Suspense>` section failed. Only `GET` and
  `HEAD` use the cache. Read personal headers unconditionally (or use `ForceDynamic`): a page that reads
  a cookie only sometimes can be stored from a render that did not.
- Error and 404 pages are never cached. If a background refresh fails, the stale copy stays and the
  next request retries (`RUSTY-E093` in the log).

**On demand**, from a route handler after a write. The next request renders afresh (`MISS`):

```rust
// app/api/posts/route.rs
pub async fn POST(req: Request) -> Result<Response> {
    // ... save the post ...
    rusty::cache::revalidate_path("/blog/hello").await;   // that page: every query, HTML and Markdown
                                                          // (the path as in the URL, percent-encoded)
    rusty::cache::revalidate_tag("posts").await;          // every page and value tagged "posts"
    Ok(Response::new(204))
}
```

**Data cache.** `cached(key, revalidate, tags, future)` stores any serde value (errors are not stored).
Pages are tagged with the tags of the data they read, and a page's window shrinks to its data's:

```rust
let posts: Vec<Post> = rusty::cache::cached("posts:all", Some(300), &["posts"], async {
    db()?.query("SELECT id, title FROM posts", params![]).await
}).await?;
```

With the `fetch` feature (`features = ["fetch"]`), `rusty::cache::fetch(url, revalidate, tags)` is a cached
`GET` (`.text()`, `.json::<T>()`); a failure or a non-2xx status is `RUSTY-E092` and is not cached.

**Where it is stored.** Natively: memory, least recently used out first (`RUSTY_CACHE_MAX_ENTRIES`, default
1000; `RUSTY_CACHE_MAX_BYTES`, default 64 MiB); set `RUSTY_CACHE_DISK=.rusty/cache` to also keep it on disk
(a sub-folder per build, so a new build never serves old pages). The disk store is not size-bounded and is
read and written synchronously: use it for a bounded set of pages, and delete old `build-*` folders. Restarting the app (as `rusty dev` does on
every change) empties the memory. On Workers: the isolate's memory plus a named cache of the Cache API (never `caches.default`, which
Fredrin hosting turns off); revalidation times go to the `FILES` R2 bucket (under `_rusty/`), shared by every
location, or to KV when you bind a namespace as `RUSTY_CACHE` in `wrangler.jsonc` (eventually consistent, one
write per key per second), or to the Cache API (per location) with neither. Stored pages belong to one
build (`rusty build --target workers` hashes the sources), so a deploy starts with an empty page cache.
Other isolates see a revalidation within about 2 seconds (plus KV propagation). Where the Cache API is unavailable (`*.workers.dev`), each isolate caches in memory only.
`RUSTY_CACHE=off` turns all caching off.

## Static generation

A dynamic `page.rs` lists the params it is built for, like Next.js `generateStaticParams`:

```rust
// app/blog/[slug]/page.rs
pub fn generate_static_params() -> Vec<Params> {
    crate::posts::all()
        .into_iter()
        .map(|post| Params::from([("slug", post.slug)]))
        .collect()
}
```

- Sync or `async`, no arguments, `pub`; it may return `Result<Vec<Params>>`. Only in the `page.rs` of a
  dynamic route (`RUSTY-E120` otherwise). Each set names every dynamic segment of the route, and nothing
  else; a `[...rest]` value may hold `/` (`Params::from([("rest", "guides/intro")])`) (`RUSTY-E122`).
- It makes the page static: cached until revalidated (`x-rusty-cache`), unless `page.rs` sets `REVALIDATE`
  or `DYNAMIC` itself. Params that are not listed still render on request (and are cached after).
  `rusty routes --json` and `/_rusty/routes.json` mark the page `"static_params": true`.

**Prerendering.** `rusty build` runs the release binary with `--prerender`: every page the cache may store
(`REVALIDATE`, `DYNAMIC = ForceStatic`, or `generate_static_params`) is rendered once per URL, HTML and
Markdown, into `.rusty/cache` (or `RUSTY_CACHE_DISK`). `rusty start` serves from it, so the first request is
already `x-rusty-cache: HIT`. The build lists the pages left to render per request and why:
`ForceDynamic`, no cache setting, or a render that read cookies, headers or the session. A page that fails
to render is a warning (`RUSTY-E123`), not a failed build.

**Static export.** `rusty build --static` (`--out dist` by default; the folder is replaced) writes:

| File | From |
|---|---|
| `index.html`, `docs/intro.html` (`docs/intro/index.html` with `--trailing-slash`) | every page, and every param set of dynamic pages |
| `index.md`, `docs/intro.md` | the Markdown twin of each page (what `Accept: text/markdown` returns) |
| `api/feed.json` | the body of a `GET`-only API route, at its path |
| `404.html` | `not_found.rs` |
| `llms.txt`, `AGENTS.md`, `_rusty/nav.js`, `_rusty/globals.css`, `_rusty/islands/*`, `_rusty/js/*` | the framework files and built assets |
| everything in `public/` | copied as is |

Pages render with `Host: <--host>` (default `localhost`), so absolute URLs built from `req.header("host")`
point at the real site. Use `--trailing-slash` for file servers that only map folders to `index.html`
(`python3 -m http.server`, S3); Cloudflare Workers static assets and Netlify serve `docs/intro.html` at
`/docs/intro`.

It fails with `RUSTY-E121`, listing each route and why, and writes nothing when a route cannot be a file:
a dynamic page without `generate_static_params`, a page with Server Actions, `DYNAMIC = ForceDynamic`, an API
route with a method other than `GET`, a dynamic API route, or a page (or `app/middleware.rs`) that reads
cookies, request headers other than `Host`, or the session, or sets a cookie. A page that does not answer
`200` (a param set for a missing item, a middleware redirect) is `RUSTY-E123`. A file a page or API route writes
that another route, the not-found page or a `public/` file also writes (`app/about/page.rs` and
`public/about.html`) is `RUSTY-E125`, with the file and both sources. Headers set by middleware are
not part of the files.

## Optional features

Two features of the `rusty` dependency are off in a new app, because they compile large crates:

| Feature | What it adds | While it is off |
|---|---|---|
| `og` | `opengraph_image.rs`: link previews drawn with `view!`, rendered to PNG by resvg, natively and on Workers | the image's URL answers `501` (`RUSTY-E165`) |
| `images` | `/_rusty/image` resizes and encodes AVIF, WebP, JPEG and PNG in the native server | `/_rusty/image` redirects (`307`) to the original file. `rusty build` still writes the resized copies of `public/` images, so `<Image>` is optimized in production |

To turn one on, edit `Cargo.toml` twice (`rusty dev` picks it up and compiles the new crates once):

1. Add it to the features of `rusty`: `features = ["workers", "og"]`.
2. Uncomment the `[profile.dev.package]` header at the end of the file and the lines marked with the
   feature. Without them image work is unoptimized, and slow, under `rusty dev`.

In an app without those lines, add the ones you need:

```toml
[profile.dev.package]
tiny-skia.opt-level = 3       # og
image.opt-level = 3           # images
zune-jpeg.opt-level = 3       # images
png.opt-level = 3             # images
fdeflate.opt-level = 3        # images
rav1e.opt-level = 3           # images
libwebp-sys.opt-level = 3     # images
```

Turn `images` on for remote images, for other `quality` values, or to see resized images under `rusty dev`.
To turn a feature off again, undo both edits: cargo warns about an override for a crate that is not used.

## Images

Show images with `<Image>`, never a bare `<img>` for files in `public/`:

```rust
view! {
    <Image src="/images/hero.jpg" alt="What the image shows" width=1600 height=1000
           sizes="(max-width: 720px) 100vw, 672px" priority class="h-auto w-full" />
}
```

- `src` and `alt` are required (`RUSTY-V030`); `alt=""` only for a decorative image. Other props: `width`,
  `height` (CSS pixels; give one and the other follows from the file), `sizes`, `priority` (the main image
  above the fold: eager, `fetchpriority="high"`), `quality` (1–100, default 75), `class`, `placeholder=false`.
- It renders an `<img>` with `width`/`height` (no layout shift), `loading="lazy" decoding="async"` and a
  blurred preview, plus `srcset`: every allowed width with `sizes`, else the 1x and 2x copies of `width`.
- Under `rusty dev` each copy is `/_rusty/image?url=/images/hero.jpg&w=640&q=75&v=<hash>`: resized on request
  and encoded AVIF, WebP or JPEG/PNG from `Accept` with the feature `images`; without it, a redirect to the original file (see "Optional
  features"). Only widths in `RUSTY_IMAGE_SIZES`,
  files in `public/` and remote URLs matching `RUSTY_IMAGE_REMOTE_PATTERNS` are accepted (`RUSTY-E160`).
- `rusty build` (also `--static` and `--target workers`) writes AVIF, WebP and JPEG/PNG copies of every
  JPEG, PNG and WebP in `public/` to `.rusty/images/`; `<Image>` then renders a `<picture>` of those static
  files (`/_rusty/images/…`, cached forever), so nothing is resized while serving.
- SVG and GIF files are not resized. Remote images need `RUSTY_IMAGE_REMOTE_PATTERNS=https://host/path/**`.
- On Workers, the optimizer (remote images, other qualities) uses Cloudflare Image Resizing with
  `RUSTY_IMAGE_RESIZING=cloudflare`, else redirects to the original file.

**Open Graph images.** An `opengraph_image.rs` in any route folder draws that folder's link preview:

```rust
// app/blog/[slug]/opengraph_image.rs: served as /blog/:slug/opengraph-image (PNG)
use rusty::prelude::*;

pub const SIZE: (u32, u32) = (1200, 630); // optional, this is the default

pub fn image(req: &Request) -> View {
    let slug = req.param("slug").unwrap_or_default().to_string();
    view! {
        <svg viewBox="0 0 1200 630">
            <rect width="1200" height="630" fill="#0b0b0c" />
            <text x="80" y="330" font-size="80" font-weight="700" fill="#f4f1ea">{slug}</text>
        </svg>
    }
}
```

- `image` returns SVG markup (sync or async, with or without `req`, `View` or `Result<View>`); text uses the
  bundled Inter. Markup that is not an `<svg>` is wrapped in one of `SIZE`.
- Pages in that folder and below get `og:image`, `twitter:image` and `twitter:card=summary_large_image`
  unless their `metadata()` sets images. Set `RUSTY_SITE_URL` to make the URLs absolute.
- Cached like a page until `revalidate_path` of its page; `rusty build --static` writes it (once per
  `generate_static_params()` set of the page beside it in a dynamic folder).
- Needs the `og` feature (`RUSTY-E165` while it is off, see "Optional features"); no `pub fn image` is `RUSTY-E166`; not in a `[...rest]` folder
  (`RUSTY-E167`).

## Cloudflare Workers

The same app runs on Cloudflare Workers, which is what Fredrin hosting runs. `rusty build --target
workers` compiles `src/lib.rs` to WebAssembly with `worker-build` (workers-rs), copies `public/`, the
CSS and `AGENTS.md` into `.rusty/workers/assets/`, writes the deploy bundle `deploy/` (`worker/`,
`assets/`, `rusty-bundle.json`), copies it to `dist/`, and writes `wrangler.jsonc` (once; edit it
freely) with `main` = `dist/worker/index.js`, `assets.directory` = `dist/assets`, no build command,
the D1 database bound as `DB` and the R2 bucket bound as `FILES`. Pages, layouts, async pages, API routes, 404 and error pages all behave
as they do natively.

The first Worker build of your own (after you change a source file) installs what it needs: the wasm32 target (through rustup) and the pinned
worker-build (into the user cache; or `cargo install worker-build --version 0.9.0 --locked`). `rusty preview`
runs wrangler through `npx` (Node.js 22+) unless `wrangler` is installed.

**Deploying (Fredrin hosting, or any JavaScript-only builder).** `rusty new` leaves a project that deploys
from its first commit: it comes with a prebuilt `deploy/`, `Cargo.lock` and `wrangler.jsonc`. The host never compiles Rust: it
runs `npm run build` (`scripts/hosting-build.mjs`, plain Node), which checks the committed `deploy/` and copies it to
`dist/`, applies new `migrations/*.sql` to D1 and deploys. A host that has Rust can compile the app instead:
https://github.com/jaequery/rusty#deploy lists what it needs and the commands. Keep the `Dockerfile` until a deploy
without it has worked.

**Before you commit a change, run `rusty build --target workers` and commit `deploy/` with it.** That is
the one command. These run it for you:

- **The pre-commit hook** (`.githooks/pre-commit`, on after `rusty new`; in a clone or worktree run
  `git config core.hooksPath .githooks`). It checks the files being committed, rebuilds `deploy/` when they do
  not match, adds it, and refuses the commit (`RUSTY-E108`) if it still does not match, for example because
  other source changes are not staged.
- **`rusty dev`** rebuilds `deploy/` in the background after 30 s without an edit (`RUSTY_DEV_BUNDLE=0`: off),
  and **`rusty build`** after the native build (`--no-bundle`: off). Both only when `deploy/` exists and is out of date.
- **`.github/workflows/deploy-bundle.yml`** rebuilds and commits it on a push that skipped the hook, and
  fails a pull request from a fork.

`deploy/rusty-bundle.json` records a hash of the sources (`Cargo.toml`, `Cargo.lock`, `build.rs`,
`rusty.toml`, `app/`, `src/`, `public/`, `js/`, `messages/`, `content/`; dotfiles skipped, CRLF read as LF)
and one of the npm lockfile. `npm run build` refuses a missing or incomplete bundle (`RUSTY-E107`), one
built from other sources (`RUSTY-E108`) and one over a size limit (`RUSTY-E109`), so a deploy never serves old
code. `node scripts/hosting-build.mjs --check` runs only the check, and `RUSTY_ALLOW_STALE_BUNDLE=1` deploys an old
bundle on purpose. A `wrangler.jsonc` from an older `rusty` (its `main` in
`.rusty/workers/`, `build.command` = `rusty build --target workers`) is never rewritten: `rusty build
--target workers` prints the three lines to change.

**`rusty doctor --hosting fredrin`** checks all of it without Rust or network, each failure with a code and a
fix: the bundle and its size, `npm run build`, what git ignores, `wrangler.jsonc` (`RUSTY-E170`), migrations
(`RUSTY-E171`), code that cannot run there (`RUSTY-E173`) and cookie names (`RUSTY-E174`).

**One secret.** Forms (Server Actions), sessions and signed cookies need `RUSTY_SECRET` set as a secret on
the host (`openssl rand -base64 48`). Pages and API routes work without it; a form post is refused.

**Rate limits.** Declare a binding in `wrangler.jsonc`, then call it first in an action or handler:

```rust
// "ratelimits": [{ "name": "RATE_LIMITER", "namespace_id": "1001", "simple": { "limit": 20, "period": 60 } }]
rusty::rate_limit::per_visitor(req, "RATE_LIMITER").await?; // 429 over the limit, keyed on cf-connecting-ip
let ok = rusty::rate_limit::allow("RATE_LIMITER", &format!("login:{email}")).await?; // your own key
```

`period` is 10 or 60 seconds; counts are per Cloudflare location and approximate. Natively everything is
allowed. A binding that is not declared is `RUSTY-E177` on Workers.

On Workers:
- `src/lib.rs` must include `rusty::routes!();` exactly once: the Worker gets the app from it.
- Only code that compiles to `wasm32-unknown-unknown` runs: no threads, no files, no tokio, no native
  SQLite (use `rusty::db`). Gate native-only code with `#[cfg(not(target_arch = "wasm32"))]`.
- Other bindings (KV, R2, secrets) are available through `rusty::workers::env()` inside
  `#[cfg(target_arch = "wasm32")]` code.
- A panic aborts the WebAssembly instance (the request fails) instead of rendering `error.rs`.
  Return `Err` instead of panicking.
- At most 10 MB of compressed Worker and 25 MB per static file (`RUSTY-E109`), 128 MB of memory per request.
- No background work: no cron triggers, queues or tasks that outlive the response.

## Client navigation

Links navigate like a single-page app by default. Every HTML page loads `/_rusty/nav.js` (about 4 KB
gzipped). A plain click on a same-site `<a href>` fetches the next page with `x-rusty-nav: 1`, keeps the
layouts both pages share (and their islands, with their state), swaps in the rest, syncs `<title>` and
the `metadata()` tags, and pushes the URL. With JavaScript off, links are normal links. You write
nothing for it: plain `<a href>` and `<form method="get">` are enough.

- **Layout boundaries.** Each layout's children are wrapped in
  `<!--rusty-layout:app/x/layout.rs:<hash>-->…<!--/rusty-layout:…-->`. The hash covers the layout's own
  markup, so a layout that renders differently on the next page (an active nav link) is replaced, and
  one that renders the same stays. Do not strip these comments.
- **Navigation requests** (`x-rusty-nav: 1`) are rendered buffered: `<Suspense>` sections arrive
  resolved, no streaming.
- **Prefetch** on hover, focus and touch (30 s); `data-rusty-prefetch` on a link prefetches it when it
  scrolls into view, `data-rusty-prefetch="false"` never. Not with Save-Data, `rel="nofollow"` or other
  origins. A successful Server Action (a redirect or a 2xx answer, not a `422`) drops every prefetched
  page, so the next click shows fresh data.
- **Back/forward** restore the page and its scroll position. New pages scroll to the top or `#hash`,
  focus `<main>`, and the title is announced in an `aria-live` region.
- **Falls back to a full load** on a 5xx, a non-HTML response, a network error, links to files
  (`/report.pdf`), `target`, `download`, modifier keys, and pages whose `<html>`/`<body>` has
  `data-rusty-reload`. This is for links and GET forms: a POST is never sent twice.
- **Opt out:** `data-rusty-reload` on a link, a form, any element around them, or `<body>` in a layout;
  `rusty::run(app().spa(false))` for the whole app (native).
- **Forms:** GET forms navigate the same way. POST forms to this site submit with `fetch` (see "Forms and
  Server Actions"), after a cancelable `rusty:submit` event (`detail: { form, submitter, method, action }`)
  on the form: cancel it to take the submission over yourself.
- **Scripts** inside swapped-in HTML run again on each visit. Code that must run after every navigation
  listens for `rusty:navigate` on `document` (`detail: { url, status }`). `window.rusty.navigate(url)`
  navigates from JavaScript.

## Islands

Pages are server-rendered HTML with no JavaScript of their own (only the navigation script above). For interactivity, write an **island**: a component
in `src/islands.rs` (or `src/islands/mod.rs`) marked `#[island]`. The server renders its HTML, then
the browser hydrates it from WebAssembly compiled from the same Rust code. Only pages that render an
island load anything: a small loader, then the WASM when the first island scrolls into view, and
each island hydrates when it becomes visible.

Islands work like **React components**: the function runs again whenever its state changes, and the
page is patched to match (only the text, attributes and nodes that changed). Plain `if`, `for`, `let`
and `match` in the body are fine: they run on every render.

```rust
// src/islands.rs
use rusty::prelude::*;

#[island]
pub fn Counter(start: i32) -> View {
    let (count, set_count) = use_state(start);                  // state: a value + a Copy setter
    let size = if count > 9 { "big" } else { "small" };         // plain Rust, re-runs every render
    use_effect((count,), move || {                              // browser only, after the render
        rusty::log(&format!("count is {count}"));
        move || rusty::log("cleanup")                          // optional cleanup
    });
    view! {
        <button on:click={move |_| set_count.set(count + 1)}>"+"</button>
        <output>{count}" ("{size}")"</output>
        if count > 0 {
            <button on:click={move |_| set_count.set(0)}>"reset"</button>
        }
    }
}

#[derive(Clone, PartialEq, rusty::serde::Serialize, rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Todo { pub id: u32, pub text: String }

#[island]
pub fn Todos(initial: Vec<Todo>) -> View {
    let (todos, set_todos) = use_state(initial);
    let (draft, set_draft) = use_state(String::new());
    let next_id = use_ref(1000u32);                             // survives renders, no re-render
    let new_text = draft.clone();                               // owned copy for the move closure
    view! {
        <input value={draft} on:input={move |ev: Event| set_draft.set(ev.value())} />   // controlled
        <button on:click={move |_| {
            let id = next_id.get();
            next_id.set(id + 1);
            let todo = Todo { id, text: new_text.clone() };
            set_todos.update(move |list| { let mut l = list.clone(); l.push(todo); l });
            set_draft.set(String::new());                       // two updates, one re-render
        }}>"Add"</button>
        <ul>
            for todo in todos.iter().cloned() {
                <li key={todo.id}>{todo.text.clone()}           // key: rows move, not re-render
                    <button on:click={move |_| set_todos.update(move |l| l.iter().filter(|t| t.id != todo.id).cloned().collect())}>"×"</button>
                </li>
            }
        </ul>
    }
}
```

```rust
// app/counter/page.rs
use crate::islands::Counter;
use rusty::prelude::*;

pub fn page() -> View {
    view! { <main><Counter start=0 /></main> }
}
```

**Coming from React:**

| React | Rusty |
|---|---|
| `const [n, setN] = useState(0)` | `let (n, set_n) = use_state(0);` then `set_n.set(5)` or `set_n.update(\|n\| n + 1)` |
| `useEffect(() => {..; return cleanup}, [a, b])` | `use_effect((a, b), move \|\| { ..; move \|\| cleanup() })` |
| `useEffect(f, [])` / no deps array | `use_effect(Mount, f)` / `use_effect((), f)` |
| `useMemo(() => x, [a])` | `use_memo((a,), \|\| x)` |
| `useRef(v)` | `use_ref(v)`: `.get()`, `.set(v)`, `.with_mut(\|v\| ..)`; no re-render |
| `useReducer(reducer, init)` | `use_reducer(\|s: &S, a: A\| next, init)` then `dispatch.dispatch(a)` |
| `<li key={id}>` | `<li key={id}>` (elements and components) |
| `onClick={e => ..}` | `on:click={move \|ev: Event\| ..}` |
| `{cond && <p/>}`, `items.map(..)` | `if cond { <p /> }`, `for item in items.iter() { .. }` |
| child components with their own state | `#[component]`s rendered inside an island (each has its own hooks) |

What differs:

- **Closures are Rust closures.** Handlers are `move` closures and must own what they use. Setters,
  `use_ref` and `Signal` handles are `Copy`; clone a `String`/`Vec` into a local before the `view!`
  (`let text = draft.clone();`) and clone again inside a handler that runs more than once.
  `set.update(|prev| next)` takes `&T` and returns the new value.
- **Props travel as JSON.** Island props are serialized into the HTML (`data-props`) and read back in
  the browser, so every prop type implements serde's `Serialize` and `Deserialize`. For your own types:
  `#[derive(rusty::serde::Serialize, rusty::serde::Deserialize)] #[serde(crate = "rusty::serde")]`.
  `#[component]`s inside an island take ordinary props; when all of them are `Clone`, the component
  re-renders on its own; otherwise (or when it takes a `View` such as `children`) its parent
  re-renders it.
- **Dependencies** are a tuple `(a, b)` (or an array `[a, b]`) of `PartialEq` values, `()` for every
  render, `Mount` for the first render only.
- **Updates are batched.** Setters schedule one re-render (in a microtask); several calls in one handler
  cause one render. A component that changes state on every render stops with `RUSTY-H011`.
- **Rules of hooks.** Call hooks at the top of the component, the same ones in the same order on every
  render: never inside `if`, loops or closures. A changed order logs `RUSTY-H009` (naming the component)
  in the browser console and starts that hook's state over. A hook outside a component render (an event
  handler, an effect, a server-only page) panics with `RUSTY-H010`.
- **Keys.** Give list items a stable `key=` (elements or components). Keyed rows are moved, not rebuilt,
  so focus, caret, typed text and component state stay with their row. A `for` loop rendering unkeyed
  elements inside an island logs a one-time `RUSTY-V022` warning in the browser console; items are then
  matched by position. Outside islands, `key` renders nothing.
- **Inputs.** `value={state}` with `on:input` is a controlled input (the live value follows the state);
  without `value` the input keeps what was typed. Focus and the caret survive re-renders.
- **Events:** `on:click`, `on:input`, `on:submit`, ... take `move |ev: Event| ...`. `Event` has
  `value()`, `checked()`, `key()`, `prevent_default()` and `stop_propagation()`. Outside an island,
  `on:` handlers are ignored. `rusty::log(msg)` writes to the browser console.
- **Signals still work** (secondary API): `signal(v)`, `memo(f)` and `effect(f)` inside an island are
  hooks too (the same handle on every render), and reading a signal while rendering re-renders the
  component when it changes. `{signal}` and `{move || expr}` render their current value. Prefer
  `use_state`/`use_memo`/`use_effect` in new code.
- Islands cannot take `children`, be `async` or be generic. Island names must be unique.
- `src/islands.rs` is also compiled on its own for the browser: it may use `rusty`, `std` and its own
  submodules (`crate::islands::...`), but nothing else from `src/` and no other crates.
- **Render the same HTML on both sides.** No randomness, clocks or browser-only state while rendering;
  read those in `use_effect` and keep them in state. The browser's first render must match the server
  HTML: then the existing nodes are kept as they are. A difference logs `RUSTY-H001` in the browser
  console (with both HTML versions), and the island is patched to the browser's render.
- **Effects never run on the server**, where islands render once. Client navigation that removes an
  island runs its effect cleanups.
- To check an island, open the page in a browser (`curl` only shows the server HTML), watch the
  console for `RUSTY-H…` errors, and look for `data-hydrated` on the `<rusty-island>` element.

The build needs the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).
`rusty` downloads the matching wasm-bindgen CLI once. `rusty build` also runs `wasm-opt -Oz` when
binaryen's `wasm-opt` is installed, and prints the WASM size. Assets go to `.rusty/islands/` with
content hashes in their names, and are served at `/_rusty/islands/`. Without the wasm32 target,
`rusty dev` warns and serves islands as plain HTML.

## JS islands and npm packages

For browser libraries from npm (charts, maps, editors, date pickers, animation), write a **JS island**:
a JavaScript or TypeScript module in `js/` that the server-rendered page mounts on an element. The
server stays Rust: npm packages run only in the browser.

```sh
rusty add chart.js          # or chart.js@4.6.3; runs npm/pnpm/bun, updates package.json + the lockfile
```

```ts
// js/chart.ts: every js/<name>.{js,mjs,jsx,ts,tsx} is an entry, mounted as module="<name>"
import { Chart, BarController, BarElement, CategoryScale, LinearScale } from "chart.js";
Chart.register(BarController, BarElement, CategoryScale, LinearScale);

export function mount(el: HTMLElement, props: { labels: string[]; values: number[] }) {
  const canvas = document.createElement("canvas");
  el.replaceChildren(canvas);                      // replaces the server-rendered fallback
  const chart = new Chart(canvas, { type: "bar", data: { labels: props.labels, datasets: [{ data: props.values }] } });
  return () => chart.destroy();                    // optional cleanup, run on unmount
}
```

```rust
// app/chart/page.rs
use rusty::prelude::*;

#[derive(rusty::serde::Serialize)]
#[serde(crate = "rusty::serde")]
struct ChartProps { labels: Vec<String>, values: Vec<u32> }

pub fn page() -> View {
    let props = ChartProps { labels: vec!["Mon".into(), "Tue".into()], values: vec![3, 5] };
    view! {
        <JsIsland module="chart" props={props} class="h-64">
            <p>"Loading the chart…"</p>
        </JsIsland>
    }
}
```

- `<JsIsland module="name" props={value} class="..">fallback</JsIsland>` renders
  `<rusty-js data-module="name" data-props="{json}" class=".." style="display:block">fallback</rusty-js>`.
  `module` is required; `props` (any `Serialize` value, default `null`) and `class` are optional. Props
  are serialized with serde and attribute-escaped like island props. Outside `view!`:
  `JsIsland::new("chart", &props).class("h-64").children(view! { .. })`.
- **Only pages that render a `<JsIsland>` load JS island code:** one small loader before `</body>`. When an
  element comes within 200 px of the viewport, the loader imports its module from `/_rusty/js/` and calls
  `mount(el, props)`. If the module imports CSS (`import "leaflet/dist/leaflet.css"`), its stylesheet is
  added first.
- **Module contract:** `export function mount(el, props)` (required); it may return a cleanup function.
  `export function unmount(el)` is optional. Client navigation calls both for you: JS islands in content
  it removes are unmounted (`unmount(el)`, then the cleanup), and those in new content are mounted
  (islands in kept layouts stay mounted). Custom code can do the same with `window.rustyJs.unmount(root)`
  and `window.rustyJs.mount(root)`.
- Files in `js/` whose name starts with `_` (`js/_shared.ts`) are shared modules, not entries. Entry
  names use letters, digits, `-` and `_` (`RUSTY-E106` otherwise).
- **Bundling** uses a pinned esbuild ({{esbuild_version}}), downloaded once into the user cache and SHA-256
  checked before it runs (no Node.js needed to bundle). `rusty dev` bundles on every change in `js/`,
  `package.json` or the lockfile and reloads the page (the app keeps running); errors show in the
  browser overlay as `RUSTY-E105` with the file and line. `rusty build` writes minified, content-hashed
  bundles (shared code in `chunks/`) to `.rusty/js/` with `manifest.json`, served at `/_rusty/js/` by the
  native server, Workers and the Docker image.
- **Packages:** `package.json` and the lockfile (`package-lock.json`, `pnpm-lock.yaml` or `bun.lock`) are
  committed. Builds install exactly what the lockfile says (`npm ci`, `pnpm install --frozen-lockfile`,
  `bun install --frozen-lockfile`) when `node_modules/` is missing or older than the lockfile. Without a
  package manager, `rusty add` and builds stop with `RUSTY-E100`. Rusty never contacts the npm registry
  itself and passes no extra flags: install scripts run only as your package manager's defaults allow
  (`npm` runs them; `pnpm` 10+ and `bun` block untrusted ones).
- **Debugging:** open the page in a browser and watch the console for `RUSTY-H007` (module missing, not
  bundled, or no `mount` export) and `RUSTY-H008` (`mount` threw). `curl` shows only the server HTML.
- A JS island and an `#[island]` are independent: use `#[island]` for Rust state and reactivity, a JS
  island for npm libraries.

## Conventions

- Start every route file with `use rusty::prelude::*;`.
- Keep pages thin: load data, then render. Put reusable markup in `#[component]`s under `src/`.
- Never use `raw()` with user input.
- After a change, add or update a test in `tests/` (see "Testing") and run `rusty test`; check the
  page with `curl` (or the browser) while `rusty dev` runs, and fix every compiler warning.

## Testing

`rusty::test` (the `test` feature, already in `[dev-dependencies]`) sends requests to the app in process:
no server, no port, microseconds per request, through the real routes, layouts, middleware and actions.
Write a test for every page, API route and action you add or change, then run `rusty test` (or
`rusty test --json`) and fix every failure before you finish.

```rust
// tests/app.rs
use rusty::test;
use {{crate_ident}}::app;

#[tokio::test]
async fn about_page() {
    let app = test::app(app());
    let res = app.get("/about").await;
    res.assert_status(200).assert_contains("About us");
    assert_eq!(res.select("main h1").text(), "About us");
    rusty::assert_snapshot!(res);
}
```

- Requests: `app.get(uri)`, `post`, `put`, `patch`, `delete`, `head`, `request(Method, uri)`, refined with
  `.json(&v)`, `.form(&[("k", "v")])`, `.body(..)`, `.header(k, v)`, `.cookie(k, v)` (this request only),
  `.follow_redirects()`, `.without_csrf()`, then `.await`ed. Streamed pages are collected in full.
- One `test::app(app())` is one visitor: its cookie jar keeps `Set-Cookie`s (sessions, logins) across
  requests (`app.cookie(name)`, `app.set_cookie`, `app.clear_cookies()`). Posts carry a valid CSRF token
  (the `_rusty_csrf` field for forms, `x-rusty-csrf` otherwise), so Server Actions work without loading the
  page first; `.without_csrf()` checks the `403`. `test::app` sets a test `RUSTY_SECRET` when none is set.
  Requests carry `Host: localhost`; `.host("shop.example")` on the client for production cookie names.
- Responses (`TestResponse`, derefs to `Response`): `assert_status`, `assert_header`, `assert_contains`,
  `assert_not_contains`, `assert_redirect` (chainable), `json::<T>()`, `text()`, `markdown()`,
  `redirects()`, and `select(css)`: `text()`, `texts()`, `attr(name)`, `attrs(name)`, `html()`, `len()`,
  `exists()`, `assert_count(n)`, `assert_text(s)`. Selectors: tag, `*`, `#id`, `.class`, `[attr]`,
  `[attr=v]` (`~=`, `^=`, `$=`, `*=`), `:first-child`, `:last-child`, ` `, `>`, `+`, `~`, `,`
  (`RUSTY-E143` for others). Failures are `RUSTY-E142` with the page's text, the closest match or an
  outline of the page.
- Snapshots: `rusty::assert_snapshot!(res)` (or `assert_snapshot!("name", value)`) compares normalized
  HTML (one tag per line; CSRF tokens, hashed assets, layout hashes and the build id masked) with
  `tests/snapshots/<file>__<test>.snap.html`. The first run writes it (under `CI` it fails instead);
  commit it. A difference fails with `RUSTY-E141` and a diff; when the change is intended, run
  `RUSTY_UPDATE_SNAPSHOTS=1 rusty test` and commit the updated files.
- Database (feature `db`): `let db = rusty::test::db();` at the start of a test gives it a fresh in-memory
  SQLite with `migrations/` applied; `rusty::db::db()` returns it on the test's thread while `db` lives,
  so tests never share rows. Keep `#[tokio::test]` (one thread per test).

## Error codes

`RUSTY-E0xx` and `RUSTY-E1xx` codes come from routing, the CLI and the runtime, `RUSTY-V0xx` from `view!`, `#[component]` and `#[island]`,
`RUSTY-H0xx` from islands in the browser console.
Codes are stable: a code never changes its meaning. Every diagnostic names the file and line, a hint and a docs
anchor into this file (`AGENTS.md#rusty-e005`):

```
[RUSTY-E070] app/page.rs:10:23: mismatched types (rustc E0308)
  hint: fix the Rust error at the file and line shown; `rustc --explain <code>` explains the rustc code
  docs: AGENTS.md#rusty-e070
```

With `--json` (`rusty build`, `rusty dev`, `rusty routes`, `rusty doctor`) the same diagnostic is
`{"code","message","file","line","column","rustc_code","hint","docs"}`. Any Rust compile error in your code is
`RUSTY-E070` (the rustc code is kept in `rustc_code`); `view!` errors keep their `RUSTY-V0xx` code.
The most common:

| Code | Meaning |
|---|---|
| `RUSTY-E002` | `page.rs` has no `pub fn page` |
| `RUSTY-E003` | `route.rs` exports no method handlers |
| `RUSTY-E004` | the function is not `pub` |
| `RUSTY-E005` | two files map to the same URL |
| `RUSTY-E006` | `page.rs` and `route.rs` in the same folder |
| `RUSTY-E008` | a folder name is not a valid URL segment |
| `RUSTY-E009` | wrong number of arguments |
| `RUSTY-E012` | the port is in use |
| `RUSTY-E032` | Tailwind could not be downloaded (set `RUSTY_TAILWIND_BIN` to use a local binary) |
| `RUSTY-E050` | a `<Suspense>` section failed; the nearest `error.rs` was rendered in its place |
| `RUSTY-E060` | `rusty capture` found no Chrome or Chromium (install one, or set `RUSTY_CHROME`) |
| `RUSTY-E063` | `robots.txt` does not allow capturing that page |
| `RUSTY-E070` | the app does not compile (any rustc error; see the file and line) |
| `RUSTY-E080` | a Workers build needs the app in `src/lib.rs` |
| `RUSTY-E081` | `worker-build` is not installed |
| `RUSTY-E082` | the wasm32 build failed (errors above) |
| `RUSTY-E083` | wrangler (or `npx`) not found |
| `RUSTY-E084` | `wrangler` failed (migrations or `wrangler dev`) |
| `RUSTY-E085` | `rusty preview` only previews `--target workers` |
| `RUSTY-E107` | `npm run build`: no complete Worker bundle in `deploy/` (run `rusty build --target workers`, commit it) |
| `RUSTY-E108` | `npm run build`: `deploy/` is older than the sources (rebuild and commit it) |
| `RUSTY-E109` | the Worker or a static file is over a hosting size limit |
| `RUSTY-E170`..`RUSTY-E174` | `rusty doctor --hosting fredrin`: wrangler config, migrations, the npm build, code or a cookie that breaks a hosting rule |
| `RUSTY-E175`, `RUSTY-E176` | `rusty::files`: a bad key; storage unavailable (no `FILES` bucket) |
| `RUSTY-E177` | `rusty::rate_limit`: the binding is not declared |
| `RUSTY-E086` | a database query failed (the message names the SQL) |
| `RUSTY-E087` | the database is unavailable (file cannot be opened, or no `DB` binding) |
| `RUSTY-E088` | a row does not match the type it was read into |
| `RUSTY-E089` | a migration failed; nothing from it was applied |
| `RUSTY-E090` | `REVALIDATE` or `DYNAMIC` in `page.rs` is not a `pub const` |
| `RUSTY-E093` | a cached page failed to re-render in the background; the stale copy is still served |
| `RUSTY-E094` | `rusty docker` found no `Dockerfile` |
| `RUSTY-E095` | `RUSTY_SECRET` is not set (signed cookies and sessions fail) |
| `RUSTY-E097` | the session store failed (missing `rusty_sessions` table, or a cookie session over ~3 KB) |
| `RUSTY-E098` | a cookie was not set: invalid name or attribute, or set inside `<Suspense>` |
| `RUSTY-E110` | `middleware.rs` outside `app/`'s root; `RUSTY-E112` an invalid `MATCHER` |
| `RUSTY-E113` | `Next::Rewrite` to something that is not a path on this site |
| `RUSTY-E114` | `set_response_header` with an invalid name or value, or a framework header |
| `RUSTY-E120` | `generate_static_params` is not `pub`, takes arguments, or sits in a static page or `route.rs` |
| `RUSTY-E121` | `rusty build --static`: a route cannot be a file (each one is listed with why) |
| `RUSTY-E122` | a `generate_static_params` param set does not fit the route, or the function failed |
| `RUSTY-E125` | `rusty build --static`: a page or API route writes the same file as another route or a `public/` file |
| `RUSTY-E130` | `href!` to a path no route matches (names the nearest route); `RUSTY-E131` a missing or unknown parameter |
| `RUSTY-E134` | `rusty doctor`: an `href="/…"` string that matches no route (a warning) |
| `RUSTY-E140` | a test failed (`rusty test`) |
| `RUSTY-E141` | a snapshot in `tests/snapshots/` does not match |
| `RUSTY-E142` | a `rusty::test` response assertion failed |
| `RUSTY-E152` | `t!` with an unknown key; `RUSTY-E153` a key missing from a locale; `RUSTY-E154` placeholder mismatch |
| `RUSTY-V002` | unquoted text in `view!` |
| `RUSTY-V005` | mismatched closing tag |
| `RUSTY-V014` | `<Suspense>` misuse: no children, or a prop other than `fallback` |
| `RUSTY-V015` | `on:event` without a `{handler}` |
| `RUSTY-V016` | an island takes `children` (islands also refuse generics V017 and `async` V018) |
| `RUSTY-E051` | the `wasm32-unknown-unknown` target is missing (islands are not interactive) |
| `RUSTY-E053` | wasm-bindgen could not be downloaded (set `RUSTY_WASM_BINDGEN_BIN`) |
| `RUSTY-E056` | `src/islands.rs` does not compile for the browser |
| `RUSTY-E100` | no package manager (npm, pnpm or bun) for `rusty add` or the `js/` packages |
| `RUSTY-E105` | a `js/` entry does not bundle (esbuild error at the file and line) |
| `RUSTY-V020` | `<JsIsland>` misuse: no `module`, or a prop other than `module`, `props`, `class` |
| `RUSTY-H007` | a JS island's module is missing, not bundled, or has no `mount` export (browser console) |
| `RUSTY-H001` | hydration mismatch (browser console): server and browser HTML differ |
| `RUSTY-H002` | an island's props could not be read back in the browser |
| `RUSTY-E179` | the `rusty` command is not the version of Rusty the app uses (the error has both fixes) |
| `RUSTY-E180` | `rusty` or `rusty-build` comes from crates.io, where it is someone else's project |
| `RUSTY-H009` | a component changed the order of its hooks (browser console; H010: a hook outside a render, H011: too many re-renders) |
| `RUSTY-V022` | a `for` loop in an island renders items without `key=` (browser console warning) |

Every code is listed in the [error index](#error-index) at the end of this file.

## Docker

Every project has a `Dockerfile` and `.dockerignore` for the native server. `rusty docker` prints the
commands for this project:

```sh
docker build -t {{name}} .
docker run --rm -p 3000:3000 {{name}}        # add -v {{name}}-data:/app/data when the app has a database
```

- Stages: `cargo-chef` caches dependencies in their own layer (rebuilt only when `Cargo.toml` or
  `Cargo.lock` change), the pinned Tailwind CLI (SHA-256 checked) builds minified CSS, and the runtime is
  `gcr.io/distroless/cc-debian12:nonroot`: no shell, user `nonroot`, files in `/app`.
- It listens on `0.0.0.0:$PORT` (default 3000): `docker run -e PORT=8080 -p 8080:8080 {{name}}`.
- `HEALTHCHECK` runs `/app/server --healthcheck`, which requests `GET /` on `127.0.0.1:$PORT` and exits 0
  for a 2xx/3xx answer (`RUSTY_HEALTHCHECK_PATH` to check another path).
- SQLite lives in `/app/data/db.sqlite` (`RUSTY_DB=data/db.sqlite`); mount a volume on `/app/data` to keep
  it. Migrations are applied when the container starts.
- When `Cargo.toml` depends on Rusty by `path` (created with `RUSTY_PATH`), the build needs that
  checkout: `rusty docker` adds `--build-context rusty-src=<checkout> --build-arg RUSTY_SRC=<checkout>`.
- `rusty docker --json` prints `{"image","build","run","rusty_src"}`.

- JS islands are bundled in the image: an `esbuild` stage (the pinned version, SHA-256 checked) and a
  `js` stage (`node:22-bookworm-slim`) that installs from the committed lockfile (`npm ci`) and bundles
  `js/` like `rusty build`, before the app is compiled.
- Islands are not compiled to WebAssembly in the image yet: pages render, and `#[island]` components
  stay static HTML there (as they do when the wasm32 toolchain is missing). Use `rusty build` + `rusty start`
  or Workers for interactive islands.

Docker runs the native server. For Cloudflare Workers (Fredrin hosting), use `rusty build --target workers`.

## Templates

`rusty new <name> --template <T>`. Every template has the same base: the root layout, `app/globals.css`
with the design tokens, `src/components.rs`, `public/` with the fonts, this file, and the `Dockerfile`.

| Template | What it adds |
|---|---|
| `minimal` (default) | a Hello World page at `/` (`app/page.rs`), `app/api/hello/route.rs`, an example island (`src/islands.rs`, `/counter`) and an example JS island (`js/chart.ts` with Chart.js from npm, `/chart`, `package.json` + `package-lock.json`) |
| `blog` | Markdown posts in `content/posts/*.md`, the index at `/`, posts at `/blog/[slug]` with per-post metadata |
| `api-sqlite` | `migrations/0001_init.sql`, CRUD routes in `app/api/items/`, a page at `/` listing the rows, `rusty::db` on |
| `i18n` | `rusty.toml` with `en` and `fr`, `messages/en.toml` + `messages/fr.toml`, `/` and `/about` in both languages (`/fr`, `/fr/about`) read with `t!`, a language switcher in the root layout |

**blog.** A post is `content/posts/<slug>.md`, served at `/blog/<slug>`. It starts with front matter:

```markdown
---
title: Hello, world
date: 2026-12-01
description: One sentence for the index, <meta name="description"> and link previews.
---

The body, in Markdown.
```

`build.rs` embeds every post at compile time (so the blog runs on Workers too); `rusty dev` rebuilds when
`content/` changes. `src/posts.rs` parses the front matter (`all()` newest first, `find(slug)`), and
`src/markdown.rs` renders headings, paragraphs, lists, quotes, fenced code, rules, `code`, **bold**,
*italic* and links, with Tailwind classes, escaping everything (HTML in a post shows as text).

**api-sqlite.** `src/items.rs` holds the queries; the routes stay thin:

| Method and path | Body | Answer |
|---|---|---|
| `GET /api/items` | | `200` `[{"id","title","done","created_at"}]`, newest first |
| `POST /api/items` | `{"title": "..."}` (or an HTML form) | `201` the new item (a form gets `303` to `/`) |
| `GET /api/items/:id` | | `200` the item, or `404` |
| `PUT /api/items/:id` | `{"title"?: "...", "done"?: true}` | `200` the updated item, or `404` |
| `DELETE /api/items/:id` | | `204`, or `404` |

A missing or empty `title` is `400`. To add a column, add `migrations/0002_<name>.sql` with
`ALTER TABLE items ADD COLUMN ...`, then update `Item` and `COLUMNS` in `src/items.rs`.

**i18n.** See "Internationalization (i18n)" above. The root layout's switcher links the current page in
the other language (`Href::from_encoded(req.path()).locale(other)`). To add a language, list it in
`rusty.toml` and copy `messages/en.toml` to `messages/<tag>.toml`.

## Environment

| Variable | Used by | Meaning |
|---|---|---|
| `PORT`, `HOST` | the app binary | listen address (default `127.0.0.1:3000`; use `HOST=0.0.0.0` in containers) |
| `RUSTY_ROOT` | the app binary | project root holding `public/` and `.rusty/` (default: the current directory) |
| `RUSTY_EXPOSE_ROUTES` | the app binary | `1` serves `/_rusty/routes.json` outside `rusty dev` |
| `RUSTY_CACHE` | the app binary | `off` turns the page and data cache off |
| `RUSTY_CACHE_MAX_ENTRIES`, `RUSTY_CACHE_MAX_BYTES` | the app binary | in-memory cache bounds (default 1000 entries, 64 MiB) |
| `RUSTY_CACHE_DISK` | the app binary, `rusty build` | also store cached pages and data in this directory (`rusty build` prerenders into it; `rusty start` sets it to `.rusty/cache` when unset) |
| `RUSTY_MIGRATE` | the app binary | `0` skips applying `migrations/` at start (apps using `rusty::db`) |
| `RUSTY_HEALTHCHECK_PATH` | `<app binary> --healthcheck` | the path the health check requests (default `/`) |
| `RUSTY_ESBUILD_BIN` | `rusty` | use this esbuild binary instead of downloading the pinned one (not checksum-verified) |
| `RUSTY_PACKAGE_MANAGER` | `rusty` | `npm`, `pnpm` or `bun`: the package manager for `rusty add` and `js/` installs (default: from the lockfile, else the first installed) |
| `RUSTY_CACHE_DIR` | `rusty` | where the Tailwind, esbuild and wasm-bindgen binaries are cached (default: the user cache directory) |
| `RUSTY_TAILWIND_BIN` | `rusty` | use this Tailwind binary instead of downloading one |
| `RUSTY_WASM_BINDGEN_BIN` | `rusty` | use this wasm-bindgen binary (same version as the `rusty` crate's) instead of downloading one |
| `RUSTY_WASM_OPT_BIN` | `rusty build` | the `wasm-opt` to run (default: `wasm-opt` on `PATH`, skipped if missing) |
| `RUSTY_SECRET` | the app (env natively, a Worker secret on Workers) | comma-separated secrets (32+ bytes each, newest first) for signed/encrypted cookies and sessions; `rusty dev` and `rusty preview` make a random one when unset |
| `RUSTY_MAX_BODY`, `RUSTY_MAX_FILE_SIZE` | the app | largest request body and uploaded file in bytes (`10m` works; default 10 MiB and 5 MiB) |
| `RUSTY_ALLOWED_ORIGINS` | the app | extra origins (comma-separated, `https://example.com`) whose form posts actions accept |
| `RUSTY_SESSION_STORE` | the app | `cookie` (default: encrypted cookie) or `db` (`rusty_sessions` table, feature `db`) |
| `RUSTY_SESSION_MAX_AGE`, `RUSTY_SESSION_IDLE` | the app | session lifetime and idle timeout in seconds (default 30 days and 7 days; idle `0` = off) |
| `RUSTY_DB` | the app binary, `rusty db migrate` | SQLite file, relative to the project root (default `.rusty/db.sqlite`) |
| `RUSTY_FILES` | the app | the folder `rusty::files` uses natively, relative to the project root (default `.rusty/files`) |
| `RUSTY_DEV_BUNDLE` | `rusty dev` | `0` stops rebuilding `deploy/` in the background |
| `RUSTY_WORKER_BUILD` | `rusty build --target workers` | the `worker-build` command (default: `worker-build` on PATH, else the pinned one, installed into the cache directory) |
| `RUSTY_WRANGLER` | `rusty preview` | the wrangler command (default: `wrangler` on PATH, else `npx wrangler@4.176.0`) |
| `RUSTY_IMAGE_SIZES` | the app, `rusty build` | the widths `<Image>` lists and `/_rusty/image` accepts (comma-separated; default 16,32,48,64,96,128,256,384,640,750,828,1080,1200,1920,2048,3840) |
| `RUSTY_IMAGE_REMOTE_PATTERNS` | the app | remote images the optimizer may fetch: `https://images.example.com/**, *.cdn.example.net` (none by default) |
| `RUSTY_IMAGE_MAX_BYTES`, `RUSTY_IMAGE_MAX_PIXELS` | the app | largest source image the optimizer reads (default 20 MiB and 40000000 pixels) |
| `RUSTY_IMAGE_CONCURRENCY` | the app | resizes running at once (default: the number of CPUs); more answer 503 |
| `RUSTY_IMAGE_RESIZING` | the app on Workers | `cloudflare`: resize through Cloudflare Image Resizing (else the original is served) |
| `RUSTY_SITE_URL` | the app | `https://example.com`: makes the `og:image` URLs of `opengraph_image.rs` absolute |
| `RUSTY_MOLD` | `rusty dev`, `rusty build` | `0` stops linking through `mold -run` when mold is installed |
| `RUSTY_CHROME` | `rusty capture` | the Chrome or Chromium binary to drive (default: found on `PATH`, in the usual install locations or in Playwright's cache) |

## Error index

#### RUSTY-E001

No app/ directory. Fix: create app/page.rs with `pub fn page() -> View`.

#### RUSTY-E002

Page.rs has no `pub fn page`. Fix: add `pub fn page() -> View` or `pub async fn page(req: &Request) -> View`.

#### RUSTY-E003

Route.rs exports no handlers. Fix: add `pub async fn GET(req: Request) -> Response` (or POST, PUT, PATCH, DELETE, HEAD, OPTIONS).

#### RUSTY-E004

The function is not public. Fix: write `pub fn` instead of `fn`.

#### RUSTY-E005

Two files map to the same URL. Fix: rename or remove one of the folders; `[a]` and `[b]` at the same level are the same route.

#### RUSTY-E006

Page.rs and route.rs in the same folder. Fix: a URL is either a page or an API route: move one of them into another folder.

#### RUSTY-E007

A catch-all folder is not last. Fix: `[...rest]` must be the last segment: move the folders below it elsewhere.

#### RUSTY-E008

Invalid folder name. Fix: use letters, digits, `-`, `.`, `[param]`, `[...rest]` or `(group)`; parameter names must be identifiers.

#### RUSTY-E009

Wrong number of arguments. Fix: use one of the signatures in AGENTS.md: `page()`, `page(req: &Request)`, `layout(children: View)`, `GET(req: Request)`.

#### RUSTY-E010

PORT is not a number. Fix: set PORT to a port number, e.g. `PORT=3000`.

#### RUSTY-E011

HOST is not an IP address. Fix: set HOST to an IP address, e.g. `HOST=0.0.0.0` in containers.

#### RUSTY-E012

The port is in use. Fix: stop the other server, or pass `--port 3001`.

#### RUSTY-E013

No free local port. Fix: free some local ports and run `rusty dev` again.

#### RUSTY-E014

The request body is too large. Fix: send less, or raise RUSTY_MAX_BODY (bytes, or e.g. `20m`; default 10 MiB); on Workers set it as a var.

#### RUSTY-E015

The form could not be read. Fix: post `application/x-www-form-urlencoded` or `multipart/form-data` (UTF-8 text, at most 1000 fields), and make the struct passed to `req.form()` match the fields; read numbers as `String` to validate them yourself.

#### RUSTY-E016

An uploaded file is too large. Fix: upload a smaller file, or raise RUSTY_MAX_FILE_SIZE (bytes, or e.g. `20m`; default 5 MiB) and RUSTY_MAX_BODY with it.

#### RUSTY-E017

A form post was refused as cross-site. Fix: post from a page of this site whose `<form method="post">` the app rendered (it carries `_rusty_csrf`), keep RUSTY_SECRET set and stable, set RUSTY_ALLOWED_ORIGINS behind a proxy that changes Host, or mark a webhook action `#[action(csrf = false)]`.

#### RUSTY-E018

No such Server Action. Fix: post to `?/<name>` of an `#[action]` fn in the page's page.rs, or add `pub async fn action(req: &Request) -> ActionResult` for plain posts.

#### RUSTY-E019

Invalid `#[action]` attribute. Fix: write `#[action]` or `#[action(csrf = false)]`.

#### RUSTY-E020

Not inside a Rusty project. Fix: run the command from a directory with Cargo.toml and app/, or create one with `rusty new my-app`.

#### RUSTY-E021

Cargo is not installed. Fix: install Rust from https://rustup.rs.

#### RUSTY-E022

Cargo built no binary. Fix: make sure src/main.rs exists and calls `rusty::run(app())`.

#### RUSTY-E023

The build failed. Fix: fix the errors listed with it; `rusty build --json` lists them as JSON.

#### RUSTY-E024

No release build. Fix: run `rusty build` before `rusty start`.

#### RUSTY-E025

The app binary could not run. Fix: rebuild with `rusty build`; check that the binary exists and is executable.

#### RUSTY-E026

The app exited during startup. Fix: read the panic or error in the terminal; often a bad PORT/HOST or a panic in main.

#### RUSTY-E027

The app did not start listening. Fix: make sure src/main.rs calls `rusty::run(app())` and does not block before it.

#### RUSTY-E028

A required project file is missing. Fix: restore it from a fresh `rusty new` project: Cargo.toml, build.rs, src/main.rs and app/ are required.

#### RUSTY-E030

No Tailwind binary for this platform. Fix: set RUSTY_TAILWIND_BIN to a tailwindcss v4 binary.

#### RUSTY-E031

No cache directory. Fix: set RUSTY_CACHE_DIR to a writable directory.

#### RUSTY-E032

Tailwind could not be downloaded. Fix: check the network, or set RUSTY_TAILWIND_BIN to a local tailwindcss binary.

#### RUSTY-E033

Tailwind failed its checksum. Fix: delete the cached binary and run `rusty dev` again; never skip the checksum.

#### RUSTY-E034

Tailwind could not run. Fix: check the binary in the cache (or RUSTY_TAILWIND_BIN) is executable.

#### RUSTY-E035

Tailwind failed on app/globals.css. Fix: fix the CSS error it reports in app/globals.css.

#### RUSTY-E040

Invalid project name. Fix: start with a letter, then letters, digits, `-` or `_`.

#### RUSTY-E041

Unknown template. Fix: use `--template minimal` (the default), `blog` or `api-sqlite`.

#### RUSTY-E042

The directory is not empty. Fix: choose a new name, or remove the directory.

#### RUSTY-E050

A <Suspense> section failed. Fix: the nearest error.rs was rendered in its place; read the message and the file in the log line.

#### RUSTY-E051

The wasm32-unknown-unknown target is missing. Fix: run `rustup target add wasm32-unknown-unknown`; until then islands render as static HTML.

#### RUSTY-E052

Cannot read the project's rusty dependency. Fix: make sure Cargo.toml depends on `rusty` and `cargo metadata` works in the project.

#### RUSTY-E053

Wasm-bindgen is not available. Fix: check the network (it downloads once from github.com), or set RUSTY_WASM_BINDGEN_BIN to a wasm-bindgen of the same version as the rusty crate's.

#### RUSTY-E054

Wasm-bindgen failed its checksum. Fix: delete the cached download and run again; never skip the checksum.

#### RUSTY-E055

Wasm-bindgen failed. Fix: read its output in the message; the CLI and the `wasm-bindgen` crate versions must match.

#### RUSTY-E056

Src/islands.rs does not compile for the browser. Fix: fix the error shown; islands may only use `rusty`, `std` and their own submodules.

#### RUSTY-E057

The island assets could not be written. Fix: check that .rusty/ in the project is writable.

#### RUSTY-E058

An island's props do not serialize to JSON. Fix: use prop types that serde serializes to JSON (maps need string keys).

#### RUSTY-E060

No Chrome or Chromium for `rusty capture`. Fix: install Chrome or Chromium, or set RUSTY_CHROME to its binary.

#### RUSTY-E061

The browser failed during `rusty capture`. Fix: read the browser output in the message; try again, or point RUSTY_CHROME at another Chrome or Chromium.

#### RUSTY-E062

Robots.txt could not be read. Fix: capturing is not allowed without it; pass --respect-robots=false only for a site you own or may crawl.

#### RUSTY-E063

Robots.txt does not allow capturing that page. Fix: capture a page you may crawl.

#### RUSTY-E064

Not a page URL. Fix: pass a full http(s) URL, e.g. `rusty capture https://example.com`.

#### RUSTY-E065

The page could not be captured. Fix: check the URL loads in a browser; slow pages must finish loading within 30 s.

#### RUSTY-E066

The capture could not be written. Fix: check that design/refs/ in the project is writable.

#### RUSTY-E070

The app does not compile. Fix: fix the Rust error at the file and line shown; `rustc --explain <code>` explains the rustc code.

#### RUSTY-E080

A Workers build needs the app in src/lib.rs. Fix: move `mod ...;` and `rusty::routes!();` into src/lib.rs, call `rusty::run(<crate>::app())` from src/main.rs, and add `[lib] crate-type = ["cdylib", "rlib"]` to Cargo.toml.

#### RUSTY-E081

Worker-build is not installed. Fix: run `cargo install worker-build --version 0.9.0 --locked` and `rustup target add wasm32-unknown-unknown`, or set RUSTY_WORKER_BUILD.

#### RUSTY-E082

The wasm32 build failed. Fix: read the compiler errors above; keep native-only crates (tokio, rusqlite, std::fs) out of code compiled for wasm32.

#### RUSTY-E083

Wrangler not found. Fix: install Node.js 22+ (rusty runs `npx wrangler`), or `npm i -g wrangler`, or set RUSTY_WRANGLER.

#### RUSTY-E084

Wrangler failed. Fix: read wrangler's output above; check wrangler.jsonc and the SQL in migrations/.

#### RUSTY-E085

`rusty preview` only previews Workers. Fix: use `rusty preview --target workers`; for native, run `rusty build` then `rusty start`.

#### RUSTY-E086

A database query failed. Fix: read the SQLite/D1 message and the SQL it names; check the table exists (run `rusty db migrate`).

#### RUSTY-E087

The database is unavailable. Fix: natively check RUSTY_DB and that .rusty/ is writable; on Workers bind D1 as `DB` under `d1_databases` in wrangler.jsonc.

#### RUSTY-E088

A row does not match the requested type. Fix: make the struct's fields match the selected columns (names and types), or read `rusty::serde_json::Value`.

#### RUSTY-E089

A migration failed. Fix: fix the SQL in the named file and run it again; nothing from it was applied, and it must not contain BEGIN/COMMIT.

#### RUSTY-E090

`REVALIDATE` or `DYNAMIC` is not a `pub const`. Fix: write `pub const REVALIDATE: Option<u64> = Some(60);` or `pub const DYNAMIC: rusty::cache::Dynamic = rusty::cache::Dynamic::ForceStatic;` in page.rs.

#### RUSTY-E091

The page cache could not store or read an entry. Fix: the response was still served; check that RUSTY_CACHE_DISK is a writable directory, or the Cache API / `RUSTY_CACHE` KV binding on Workers.

#### RUSTY-E092

A cached fetch failed. Fix: read the URL and status in the message; errors are never cached, so the next call tries again.

#### RUSTY-E093

A background revalidation failed. Fix: the stale copy is still served and the next request retries; fix the error in the page named in the log line.

#### RUSTY-E094

No Dockerfile in the project. Fix: copy Dockerfile and .dockerignore from a fresh `rusty new` project into the project root.

#### RUSTY-E095

`RUSTY_SECRET` is not set. Fix: set `RUSTY_SECRET` to a random string of at least 32 bytes (`openssl rand -base64 48`); on Workers `wrangler secret put RUSTY_SECRET`. Signed and encrypted cookies and sessions fail until it is set.

#### RUSTY-E096

`RUSTY_SECRET` is invalid. Fix: every comma-separated secret in `RUSTY_SECRET` must be at least 32 bytes; put the newest first.

#### RUSTY-E097

The session store failed. Fix: for `RUSTY_SESSION_STORE=db` run `rusty db add-sessions` then `rusty db migrate` and enable the `db` feature; keep cookie-store sessions under about 3 KB.

#### RUSTY-E098

A cookie could not be set. Fix: use a cookie name made of letters, digits and `-_.`, no `;` in Path/Domain, `Path=/` and no Domain for `__Host-` names, and set cookies and session values in the page body, not inside `<Suspense>`.

#### RUSTY-E099

An internal I/O error. Fix: check file permissions in the project; report it if it persists.

#### RUSTY-E100

No package manager (npm, pnpm or bun). Fix: install Node.js 22+ (it brings npm) from https://nodejs.org, or pnpm or bun; set RUSTY_PACKAGE_MANAGER to choose one.

#### RUSTY-E101

Installing npm packages failed. Fix: read the package manager's output in the message; after editing package.json by hand, run `rusty add` (or your package manager) to update the lockfile, and commit both.

#### RUSTY-E102

No esbuild binary for this platform. Fix: set RUSTY_ESBUILD_BIN to an esbuild binary.

#### RUSTY-E103

Esbuild could not be downloaded. Fix: check the network (it downloads once from registry.npmjs.org), or set RUSTY_ESBUILD_BIN to a local esbuild binary.

#### RUSTY-E104

Esbuild failed its checksum. Fix: delete the cached download and run again; never skip the checksum.

#### RUSTY-E105

A js/ entry does not bundle. Fix: fix the JavaScript or TypeScript error at the file and line shown; run `rusty add <package>` for a missing import.

#### RUSTY-E106

Invalid js/ entry. Fix: name entries js/<name>.{js,mjs,jsx,ts,tsx} with letters, digits, `-` or `_`, one file per name.

#### RUSTY-E107

No complete Worker bundle in deploy/ (from `npm run build`). Fix: run `rusty build --target workers` where Rust is installed and commit deploy/; `npm run build` only copies it (Fredrin hosting builds with JavaScript only).

#### RUSTY-E108

deploy/ was built from other sources (from `npm run build`: the sources changed since `rusty build --target workers`). Fix: run `rusty build --target workers` again and commit deploy/ with your changes; `RUSTY_ALLOW_STALE_BUNDLE=1` deploys the old bundle anyway.

#### RUSTY-E109

The Worker bundle is over a hosting limit. Fix: keep the compressed Worker under 10 MB (drop unused features and crates, move data to public/ or the database), every static file under 25 MB (split it, or store it with rusty::files) and the wasm memory under 128 MB.

#### RUSTY-E110

`middleware.rs` is not at the root of `app/`. Fix: move it to `app/middleware.rs` and limit it with `pub const MATCHER: &[&str] = &["/section", "/section/*rest"];`.

#### RUSTY-E111

`middleware.rs` has no `pub fn middleware`. Fix: add `pub fn middleware(req: &Request) -> Next` or `pub async fn middleware(req: &Request) -> Result<Next>`.

#### RUSTY-E112

Invalid `MATCHER` in `middleware.rs`. Fix: write `pub const MATCHER: &[&str] = &["/admin", "/admin/*rest"];` with string literals in the route syntax (`/path`, `:param`, `*rest` last).

#### RUSTY-E113

Invalid rewrite target. Fix: `Next::Rewrite` takes a path on this site starting with `/` (not `//host`, a full URL, a `#fragment` or `/_rusty/*`); use `Next::Redirect` for other sites.

#### RUSTY-E114

A response header could not be set. Fix: `set_response_header` takes a header-token name and a value without line breaks; use `set_cookie` for cookies, and leave `content-length`, `transfer-encoding` and `connection` to the framework.

#### RUSTY-E115

A hot patch does not match the running app. Fix: the app keeps the markup it was compiled with; save the file again (rusty dev rebuilds when a patch cannot apply) or restart `rusty dev`.
#### RUSTY-E120

Bad `generate_static_params`. Fix: write `pub fn generate_static_params() -> Vec<rusty::Params>` (or `pub async fn`) with no arguments, in the page.rs of a dynamic route (`[slug]`, `[...rest]`).

#### RUSTY-E121

A route cannot be static. Fix: `rusty build --static` writes files a plain file server can answer: give dynamic pages `generate_static_params()`, drop Server Actions, non-GET API routes, dynamic API routes and `DYNAMIC = ForceDynamic`, and keep pages and middleware from reading cookies, headers or the session (or deploy with `rusty build` instead).

#### RUSTY-E122

`generate_static_params` returned an unusable param set. Fix: every set must name each dynamic segment of the route, and nothing else, with a non-empty value; only a `[...rest]` value may contain `/`. Errors and panics in the function are reported here too.

#### RUSTY-E123

A page did not answer 200 while prerendering or exporting. Fix: render the URL with `rusty dev` to see why; a `generate_static_params()` entry for a missing item answers 404, middleware may redirect it.

#### RUSTY-E124

The static export could not write its output folder. Fix: pass an output folder of its own (`--out dist`), not the project root or a source folder, and check that it is writable.

#### RUSTY-E125

Two sources write the same file in the static export. Fix: a page, API route, `public/` file or framework file maps to a path another one already writes (`app/about/page.rs` and `public/about.html` both write `about.html`; with `--trailing-slash`, `about/index.html`): rename or remove one of them.
#### RUSTY-E130

href! links to no route. Fix: fix the path to match a folder in app/ (the error names the nearest route), or add the page; `rusty routes` lists them.

#### RUSTY-E131

href! is missing a parameter or has an unknown one. Fix: give a value for every `[param]` in the path (`href!("/blog/[slug]", slug = post.slug)`) and nothing else besides `query =` and `fragment =`.

#### RUSTY-E132

Invalid href! call. Fix: write `href!("/path")` or `href!("/blog/[slug]", slug = value)` with a string literal starting with `/`, in a crate whose build.rs calls `rusty_build::generate()`. `href!` does not work inside `src/islands.rs` (the browser build has no route table); pass links to islands as props.

#### RUSTY-E133

A page takes the params struct of another route. Fix: take the struct generated for this page's own route (`crate::routes::blog::SlugParams` for app/blog/[slug]/page.rs), or `req: &Request`.

#### RUSTY-E134

A link string matches no route (a `rusty doctor` warning). Fix: use `href!(..)` or `routes::..` for internal links, fix the path, or ignore it for links served elsewhere.

#### RUSTY-E140

A test failed. Fix: read the panic message and the file:line it names; run `rusty test <name>` to rerun only the tests whose name contains it.

#### RUSTY-E141

A snapshot does not match. Fix: if the new output is right, run `RUSTY_UPDATE_SNAPSHOTS=1 rusty test` and commit tests/snapshots/; otherwise fix the page.

#### RUSTY-E142

A response assertion failed. Fix: compare the expected and actual values in the message; `res.text()` prints the whole body.

#### RUSTY-E143

Invalid CSS selector. Fix: use tags, `#id`, `.class`, `[attr]`, `[attr=value]`, `:first-child`, `:last-child`, ` `, `>`, `+`, `~` and `,`; select a list and index it instead of `:nth-child`.

#### RUSTY-E150

Invalid `[i18n]` in rusty.toml. Fix: write `[i18n]` with `locales = ["en", "fr"]` (language tags), and optionally `default_locale` (one of them), `prefix_default = true|false` and `base_url = "https://example.com"`.

#### RUSTY-E151

A messages file is missing or invalid. Fix: give every locale a `messages/<locale>.toml` of strings and tables; placeholders are `{name}` (write `{{` for a brace) and a plural message is a table with `other` (plus `zero`, `one`, `two`, `few`, `many`).

#### RUSTY-E152

`t!` names no message. Fix: use a key that exists in `messages/<locale>.toml`, dotted through its tables (`home.title` for `[home] title = "…"`); the error names the nearest key.

#### RUSTY-E153

A message is missing from a locale. Fix: add the key to every `messages/<locale>.toml` file the error lists.

#### RUSTY-E154

`t!` arguments do not match the message's placeholders. Fix: pass one `name = value` for every `{name}` the message uses in any locale, and nothing else (`count` is also allowed for plural messages).

#### RUSTY-E155

A plural message without `count`. Fix: write `t!("cart.items", count = n)`: the number picks the `one`/`other`/... form by the locale's plural rules.

#### RUSTY-E156

An app/ folder is named like a locale. Fix: rename the folder: `/fr/…` URLs serve every page in French, so `app/fr/` would never be reached.

#### RUSTY-E157

Invalid `t!` call or locale. Fix: write `t!("key")` with a string literal key in a crate with `[i18n]` in rusty.toml, and give `href!(.., locale = "fr")` a locale listed there (page links only). `t!` inside `src/islands.rs` reads the same files (rusty.toml is found from the islands crate's folder upward).

#### RUSTY-E160

A bad or refused image request. Fix: request `/_rusty/image?url=/file.jpg&w=640&q=75` with a file in public/, a width from RUSTY_IMAGE_SIZES and a quality from 1 to 100; allow remote hosts with RUSTY_IMAGE_REMOTE_PATTERNS=https://images.example.com/**.

#### RUSTY-E161

An image could not be fetched, decoded or encoded. Fix: use a JPEG, PNG, WebP or GIF file; for a remote image, check that its URL answers 200 without a redirect.

#### RUSTY-E162

An image is too large to resize. Fix: use a smaller file, or raise RUSTY_IMAGE_MAX_BYTES (default 20 MiB) or RUSTY_IMAGE_MAX_PIXELS (default 40000000).

#### RUSTY-E163

Too many images are being resized at once. Fix: retry; run `rusty build` so images are resized ahead of time, or raise RUSTY_IMAGE_CONCURRENCY.

#### RUSTY-E164

Opengraph_image.rs could not be rendered. Fix: return SVG markup from `image()`: `view! { <svg viewBox="0 0 1200 630"><rect width="1200" height="630" fill="#111"/><text x="60" y="320" font-size="72" fill="#fff">"Title"</text></svg> }`.

#### RUSTY-E165

Opengraph_image.rs needs the `og` feature. Fix: add "og" to the features of the rusty dependency in Cargo.toml (AGENTS.md, "Optional features").

#### RUSTY-E166

Opengraph_image.rs has no `pub fn image`. Fix: add `pub fn image(req: &Request) -> View` (or `pub async fn`) returning SVG markup, and optionally `pub const SIZE: (u32, u32) = (1200, 630);`.

#### RUSTY-E167

Opengraph_image.rs is in a catch-all folder. Fix: move it to the folder above the `[...name]` folder.

#### RUSTY-E168

The image variants could not be generated. Fix: fix or remove the file named in the error (a JPEG, PNG, WebP or GIF in public/); the app still serves it through /_rusty/image.

#### RUSTY-E170

The wrangler config does not deploy on Fredrin hosting. Fix: compare it with the wrangler.jsonc of a new `rusty new` app: `main` dist/worker/index.js, `assets.directory` dist/assets, no `build.command`, D1 bound as DB without `database_id`, one R2 bucket bound as FILES, `ratelimits` with a period of 10 or 60.

#### RUSTY-E171

A migration does not run on Fredrin hosting. Fix: name migrations/ files 0001_name.sql with a unique number each, keep a file under 10 MB and one SQL statement under 100 KB.

#### RUSTY-E172

The JavaScript-only hosting build is missing. Fix: set "build": "node scripts/hosting-build.mjs" under "scripts" in package.json, copy scripts/hosting-build.mjs from a new `rusty new` app, and commit both with deploy/ and wrangler.jsonc.

#### RUSTY-E173

Code that cannot run on Workers. Fix: use rusty::db instead of DATABASE_URL or a Postgres driver, rusty::files instead of std::fs, and no threads or background tasks; put native-only code behind #[cfg(not(target_arch = "wasm32"))].

#### RUSTY-E174

A session or auth cookie without the `__Host-` prefix. Fix: name it `__Host-...` and keep Path=/ and no Domain (or use rusty::session): apps on a shared domain could plant it otherwise.

#### RUSTY-E175

Invalid file key. Fix: use `/`-separated names you choose (`photos/42.png`): at most 512 bytes, no empty segment, none starting with a dot, no backslash or colon, not under `_rusty/`.

#### RUSTY-E176

File storage is unavailable. Fix: on Workers bind an R2 bucket as FILES under `r2_buckets` in wrangler.jsonc; natively check that RUSTY_FILES (default .rusty/files) is writable.

#### RUSTY-E177

A rate limiter is unavailable. Fix: declare it under `ratelimits` in wrangler.jsonc: { "name": "RATE_LIMITER", "namespace_id": "1001", "simple": { "limit": 20, "period": 60 } }.

#### RUSTY-E178

A template's prebuilt Worker bundle is out of date. Fix: in a Rusty checkout run `cargo run -p rusty-cli -- template-bundles` and commit crates/rusty-cli/bundles/ (needed after a template, dependency or version change); in a project, run `rusty build --target workers`.

#### RUSTY-E179

The `rusty` command and the app use different versions of Rusty. They must be exactly the same version (and, for a `-dev` version from git, the same commit): another command could leave out JavaScript, islands or images without saying so. Fix: install the `rusty` command of the app's version, or point `rusty` (also under [dev-dependencies]) and `rusty-build` in Cargo.toml at the command's version; the error has both lines. See "Which Rusty this app uses".

#### RUSTY-E180

`rusty` or `rusty-build` comes from crates.io. Fix: Rusty is not on crates.io (`rusty` there is someone else's project): use the git dependency the error prints.

#### RUSTY-E181

This `rusty` does not know which commit it was built from, so `rusty new` cannot name it in Cargo.toml. Fix: set RUSTY_PATH=/path/to/rusty (a checkout) before `rusty new`, or install a release or a git revision: `cargo install --locked --git https://github.com/jaequery/rusty --tag v<version> rusty-cli`.

#### RUSTY-E500

A page or handler failed at runtime. Fix: read the message and the file in the log line; return `Err(Error::new(status, ..))` for expected failures.

#### RUSTY-V001

Closing tag without an opening tag. Fix: remove the stray `</tag>` or add the opening tag.

#### RUSTY-V002

Unquoted text in view!. Fix: quote text (`<p>"Hello"</p>`) and put expressions in braces (`{value}`).

#### RUSTY-V003

Malformed doctype. Fix: write exactly `<!DOCTYPE html>`.

#### RUSTY-V004

Unclosed element, fragment or component. Fix: add the closing tag, or write `<tag />`.

#### RUSTY-V005

Mismatched closing tag. Fix: close the innermost open tag first.

#### RUSTY-V006

Invalid component prop name. Fix: props must be Rust identifiers like `title`.

#### RUSTY-V007

Expected an attribute. Fix: write `name="value"`, a bare `name`, `>` or `/>`.

#### RUSTY-V008

Invalid attribute value. Fix: use a "string", a literal, a name, or {expression}.

#### RUSTY-V009

Unsupported literal in an attribute. Fix: use a string, number or bool, or an {expression}.

#### RUSTY-V010

#[component] takes no arguments. Fix: write `#[component]` on its own.

#### RUSTY-V011

Async component. Fix: components are synchronous: load data in the page and pass it as a prop.

#### RUSTY-V012

A component cannot take self. Fix: write a free function: `#[component] pub fn Card(title: String) -> View`.

#### RUSTY-V013

Invalid component prop pattern. Fix: props must be plain names, like `title: String`.

#### RUSTY-V014

<Suspense> misuse. Fix: write `<Suspense fallback={view! { .. }}>children</Suspense>`: `fallback` is the only prop and children are required.

#### RUSTY-V015

`on:event` without a handler. Fix: write `on:click={move |ev| ...}` with the handler in braces.

#### RUSTY-V016

An island takes `children`. Fix: pass data as props, or wrap the island in a #[component] that takes children.

#### RUSTY-V017

A generic island. Fix: islands are looked up by name in the browser: use concrete prop types.

#### RUSTY-V018

An async island. Fix: islands are synchronous: load data in the page and pass it as a prop.

#### RUSTY-V019

#[island] takes no arguments. Fix: write `#[island]` on its own.

#### RUSTY-V020

<JsIsland> misuse. Fix: write `<JsIsland module="chart" props={data} class="..">fallback</JsIsland>`: `module` is required.

#### RUSTY-V021

Invalid #[action]. Fix: put `#[action]` (or `#[action(csrf = false)]`) on a `pub async fn name(req: &Request) -> ActionResult` in page.rs.

#### RUSTY-V022

A list in an island has no keys. Fix: give each item a stable key: `for item in items.iter() { <li key={item.id}>..</li> }` (a browser console warning).

#### RUSTY-V023

`key` without a value. Fix: write `key={item.id}`: a value that identifies the item among its siblings.

#### RUSTY-V030

<Image> misuse. Fix: write `<Image src="/hero.jpg" alt="What it shows" width=1200 height=600 sizes="100vw" />`: `src` and `alt` are required (`alt=""` only for decorative images).

#### RUSTY-H001

Hydration mismatch. Fix: render the same HTML on the server and in the browser: no randomness, clocks or browser-only state while rendering (read those in use_effect and keep them in state).

#### RUSTY-H002

An island's props could not be read in the browser. Fix: use prop types whose JSON round-trips (Serialize and Deserialize agree).

#### RUSTY-H003

The islands WASM or an island export is missing. Fix: check the islands build finished and the island is defined in src/islands.rs.

#### RUSTY-H004

A signal was used after its island was disposed. Fix: keep signals inside the island that created them.

#### RUSTY-H005

An island panicked. Fix: read the panic message in the console and fix the island code.

#### RUSTY-H006

A signal was written while it is being read. Fix: read the value first (`let v = s.get();`), then `set` it, instead of writing inside `with`/`update`.

#### RUSTY-H007

A JS island module is missing or has no mount export. Fix: check js/<module>.{js,ts} exists, exports `mount(el, props)`, and the bundle built (`rusty dev` shows errors).

#### RUSTY-H008

A JS island's mount() or unmount() threw. Fix: read the error in the console and fix the module in js/.

#### RUSTY-H009

A component changed the order of its hooks. Fix: call hooks (use_state, use_effect, signal, ...) at the top of the component, the same ones in the same order on every render: never inside `if`, loops or closures.

#### RUSTY-H010

A hook was called outside a component render. Fix: call hooks in the body of an #[island] or of a #[component] rendered inside one, not in event handlers, effects or server-only pages.

#### RUSTY-H011

Too many re-renders. Fix: set state in event handlers, not unconditionally while rendering; give use_effect dependencies that stop changing.
