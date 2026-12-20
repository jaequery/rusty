# AGENTS.md: {{name}}

This is a Rusty app: a Next.js-style web framework written in Rust. Pages are
Rust functions that return HTML built with the `view!` macro and rendered on the server. Routes come from
files in `app/`. This file is the contract for coding agents; follow it exactly.

## Commands

| Command | What it does |
|---|---|
| `rusty dev` | Dev server on http://localhost:3000 (`--port N` to change). Watches `app/`, `src/`, `public/` and CSS, rebuilds and reloads the browser. Compile errors appear in the terminal and in the browser. |
| `rusty build` | Minified CSS plus `cargo build --release`. |
| `rusty start` | Runs the release build (`--port N`). Run it from the project root. |
| `rusty capture <url>` | Saves a site's look as a design reference in `design/refs/<domain>/` (see "To match a site's look"). `--json` for machine output. |
| `cargo check` | The fastest way to type-check without running anything. |
| `curl -s localhost:3000/<path>` | Check a route while `rusty dev` runs. |

The first build compiles dependencies (about a minute); later rebuilds take about a second.

## File layout

```
app/                      routes (one folder per URL segment)
  layout.rs               root layout: <html>, <head>, <body>; wraps every page
  page.rs                 GET /
  globals.css             Tailwind v4 input (@import "tailwindcss" + @theme tokens)
  api/hello/route.rs      GET /api/hello (JSON)
src/main.rs               entry point; rarely edited
src/welcome.rs            components for the welcome page (delete when you replace it)
public/                   static files served at / (public/favicon.svg → /favicon.svg)
build.rs                  generates the route table from app/ on every build
.rusty/                   generated (compiled CSS, build records); git-ignored
```

Put shared code (components, data access, helpers) in `src/` modules declared in `src/main.rs` and import
them from pages with `use crate::module::Item;`. Other `.rs` files inside `app/` are **not** compiled.

## Routing rules

| File | URL |
|---|---|
| `app/page.rs` | `/` |
| `app/about/page.rs` | `/about` |
| `app/blog/[slug]/page.rs` | `/blog/:slug`. Read it with `req.param("slug")`. |
| `app/docs/[...rest]/page.rs` | `/docs/*rest`: one or more segments, joined with `/`. |
| `app/(marketing)/pricing/page.rs` | `/pricing`. `(group)` folders are not part of the URL. |
| `app/_lib/...` | not routed (folders starting with `_` are private) |
| `app/**/layout.rs` | wraps every page in that folder and below, outermost first |
| `app/api/**/route.rs` | API handlers: `GET`, `POST`, `PUT`, `PATCH`, `DELETE` (and `HEAD`, `OPTIONS`) |
| `app/not_found.rs` | the 404 page (inside the root layout) |
| `app/**/error.rs` | shown when a page at or below that folder fails (inside the layouts at or above it), and in place of a failed `<Suspense>` section (without layouts). The nearest one wins. |

- Static segments win over `[param]`, which wins over `[...rest]`. A trailing slash is ignored.
- A folder has either a `page.rs` or a `route.rs`, never both.
- Files in `public/` are served before routes.

## Function signatures

Each file exports one public function. It may be `async`. The build checks the signatures and fails with a
`RUSTY-Exxx` code naming the file and line.

```rust
// page.rs: one of
pub fn page() -> View
pub fn page(req: &Request) -> View
pub async fn page(req: &Request) -> Result<View>     // `?` works; Err renders error.rs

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

// page.rs and layout.rs may also export (sync or async, with or without `req`):
pub fn metadata() -> Metadata
pub async fn metadata(req: &Request) -> Result<Metadata>
```

Return `Err(Error::not_found())` from a page to render the 404 page. Use `Error::new(status, "message")`
for other statuses. Any `std::error::Error` converts with `?` (status 500).

Route handlers return anything that implements `IntoResponse`: `Response`, `Json(value)`, `View` (HTML),
`String` (text), `(status, body)`, `()` (204), or `Result<T>` (errors become JSON
`{"error":{"status":..,"message":..}}`).

`Request` gives `method()`, `path()`, `param(name)`, `query_param(name)`, `header(name)`, `body()`,
`text()`, `json::<T>()` and `manifest()` (the route table). `Response` has `html`, `text`, `json`,
`redirect`, `new(status)`, `.status(n)` and `.header(k, v)`.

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
            <li>{&post.title}</li>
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
  so the page is correct without JavaScript. Bots, `HEAD` and `Accept: text/markdown` get the whole page at
  once. The response header `x-rusty-render` says which happened (`streamed-in-order`,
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

## Conventions

- Start every route file with `use rusty::prelude::*;`.
- Keep pages thin: load data, then render. Put reusable markup in `#[component]`s under `src/`.
- Never use `raw()` with user input.
- After a change, check it with `curl` (or the browser) while `rusty dev` runs, and fix every
  compiler warning.

## Error codes

`RUSTY-E0xx` codes come from routing and the CLI, `RUSTY-V0xx` from `view!`. Each message names the
file and line. Common ones:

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
| `RUSTY-V002` | unquoted text in `view!` |
| `RUSTY-V005` | mismatched closing tag |
| `RUSTY-V014` | `<Suspense>` misuse: no children, or a prop other than `fallback` |

## Templates

`rusty new <name> --template minimal` (the default) creates this project: one page, one layout, the
global CSS and an example API route.

## Environment

| Variable | Used by | Meaning |
|---|---|---|
| `PORT`, `HOST` | the app binary | listen address (default `127.0.0.1:3000`; use `HOST=0.0.0.0` in containers) |
| `RUSTY_ROOT` | the app binary | project root holding `public/` and `.rusty/` (default: the current directory) |
| `RUSTY_CACHE_DIR` | `rusty` | where the Tailwind binary is cached (default: the user cache directory) |
| `RUSTY_TAILWIND_BIN` | `rusty` | use this Tailwind binary instead of downloading one |
| `RUSTY_CHROME` | `rusty capture` | the Chrome or Chromium binary to drive (default: found on `PATH`, in the usual install locations or in Playwright's cache) |
