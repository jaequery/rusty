[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

[Docs index](/docs)

Start

- [Getting started](/docs/getting-started)

Core

- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)
- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)
- [Navigation](/docs/navigation)
- [Islands](/docs/islands)
- [JS islands and npm](/docs/js-islands)

Build

- [Images](/docs/images)
- [Styling with Tailwind](/docs/styling)
- [Database](/docs/database)
- [Testing](/docs/testing)
- [Static generation](/docs/static-export)
- [Deploying](/docs/deploying)

Agents

- [Agent tooling](/docs/agent-tooling)
- [Error index](/docs/error-index)

Project

- [Benchmarks](/docs/benchmarks)

Docs · Core

# Routing

Routes come from files. `rusty_build::generate()` (called from `build.rs`) scans `app/`, checks every signature with `syn` and writes the route table, so a typo in a route file is a build error with a stable code, not a 404 at runtime.

## Files and URLs

| File | URL |
| --- | --- |
| `app/page.rs` | `/` |
| `app/about/page.rs` | `/about` |
| `app/blog/[slug]/page.rs` | `/blog/:slug`. Read it with `req.param("slug")` or take `routes::blog::SlugParams`. |
| `app/docs/[...rest]/page.rs` | `/docs/*rest`: one or more segments, joined with `/`. |
| `app/(marketing)/pricing/page.rs` | `/pricing`. `(group)` folders are not part of the URL. |
| `app/_lib/...` | not routed (folders starting with `_` are private) |
| `app/**/layout.rs` | wraps every page in that folder and below, outermost first |
| `app/api/**/route.rs` | API handlers: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS` |
| `app/not_found.rs` | the 404 page (inside the root layout) |
| `app/**/error.rs` | shown when a page at or below that folder fails |
| `app/middleware.rs` | runs before route matching (root only; see [Middleware](/docs/middleware)) |

- Static segments win over `[param]`, which wins over `[...rest]`. A trailing slash is ignored.
- A folder has either a `page.rs` or a `route.rs`, never both (`RUSTY-E006`).
- Files in `public/` are served before routes.
- Other `.rs` files inside `app/` are not compiled: put shared code in `src/`.

## Pages

```rust
// page.rs: one of
pub fn page() -> View
pub fn page(req: &Request) -> View
pub async fn page(req: &Request) -> Result<View>     // `?` works; Err renders error.rs
pub fn page(params: routes::blog::SlugParams) -> View   // the route's params struct (see "Typed links")
pub fn page(req: &Request, params: routes::blog::SlugParams) -> View
```

Return `Err(Error::not_found())` to render the 404 page, or `Error::new(status, "message")` for another status.

## Layouts

```rust
// layout.rs: one of
pub fn layout(children: View) -> View
pub async fn layout(req: &Request, children: View) -> View
```

Layouts nest from the outside in: `app/layout.rs` wraps `app/docs/layout.rs`, which wraps `app/docs/[slug]/page.rs`. Only the root layout renders `<html>`, `<head>` and `<body>`. This site works exactly that way: the docs sidebar is `app/docs/layout.rs`.

## API routes

```rust
// app/api/notes/route.rs
use rusty::prelude::*;

pub async fn GET(req: Request) -> Response {
    Response::json(&json!({ "ok": true, "id": req.param("id") }))
}

pub async fn POST(req: Request) -> Result<Json<rusty::serde_json::Value>> {
    let body: rusty::serde_json::Value = req.json()?;   // 400 if the body is not JSON
    Ok(Json(body))
}
```

Handlers return anything that implements `IntoResponse`: `Response`, `Json(value)`, `View` (HTML), `String` (text), `(status, body)`, `()` (204), or `Result<T>` (errors become JSON `{"error":{"status":..,"message":..}}`). A method that is not exported answers `405` with an `Allow` header.

## Not found and errors

```rust
// not_found.rs
pub fn page() -> View                                // or page(req: &Request)

// error.rs
pub fn page(err: &Error) -> View                     // or page(req: &Request, err: &Error)
```

`error.rs` may sit in any folder. The nearest one to the failing page wins and renders inside the layouts at or above its folder. Panics are caught and rendered the same way (natively; on Workers a panic aborts the request, so return `Err` instead).

## Typed links

The same scan generates a `routes` module (at `crate::routes`) with one function per page and API route, and `href!` checks a path against the same table while your code compiles. Move or delete a page and every link to it stops compiling, with the nearest route as a suggestion: no broken internal link ships.

```rust
use crate::routes;

routes::home()                                   // "/"
routes::about()                                  // "/about" (route groups are left out)
routes::blog::slug(&post.slug)                   // "/blog/hello%20world": values are percent-encoded
routes::docs::rest(&["guide", "intro"])          // "/docs/guide/intro": `[...rest]` takes a list
routes::api::items::id(42)                       // API routes too
routes::blog::slug("x").query("page", 2).fragment("top")   // "/blog/x?page=2#top"

href!("/about")
href!("/blog/[slug]", slug = post.slug)          // a value for each `[param]`
href!("/docs/[...rest]", rest = &parts)
href!("/search", query = [("q", term)], fragment = "results")
href!("/blog/hello#comments")                    // concrete paths are checked too
```

An item is named after the route: the static segments become modules, the last segment the function (`home` for `/`, `-` becomes `_`). Both return a `rusty::Href`: put it in an attribute (`<a href={routes::about()}>`), print it, or turn it into a `String` for redirects (`Next::Redirect(routes::login().into())`, `ActionResult::redirect(routes::home())`).

```text
error: [RUSTY-E130] no route matches `/blgo/[slug]`; did you mean `/blog/[slug]`?
 --> app/page.rs:8:28
  |
8 |         <a href={href!("/blgo/[slug]", slug = post.slug)}>"Read"</a>
  |                        ^^^^^^^^^^^^^^
```

A missing or unknown parameter is `RUSTY-E131`, anything else `href!` cannot read `RUSTY-E132`.

Every dynamic route also gets a params struct with its decoded values: `routes::blog::SlugParams { slug: String }`, `routes::docs::RestParams { rest: Vec<String> }`. A page or its `metadata` can take it instead of calling `req.param("slug")`:

```rust
use crate::routes::blog::SlugParams;

pub async fn page(params: SlugParams) -> Result<View> {
    let post = load(&params.slug).await.ok_or_else(Error::not_found)?;
    Ok(view! { <h1>{post.title}</h1> <a href={params.href()}>"Permalink"</a> })
}
```

Taking the struct of another route fails the build with `RUSTY-E133`. For links still written as strings, `rusty doctor` warns (`RUSTY-E134`) about every `href="/…"` in `view!` that matches no route, public file or framework file.

## Checking the table

```sh
rusty routes            # a table of every page, API route and layout
rusty routes --json     # the same as /_rusty/routes.json
```

Build-time routing errors have codes: `RUSTY-E002` (no `pub fn page`), `RUSTY-E005` (two files map to one URL), `RUSTY-E008` (invalid folder name), `RUSTY-E009` (wrong arguments), and from typed links `RUSTY-E130` to `RUSTY-E133`. See the [error index](/docs/error-index).

[← Previous

Getting started](/docs/getting-started)
[Next →

view! and components](/docs/view)

On this page

- [Files and URLs](#files-and-urls)
- [Pages](#pages)
- [Layouts](#layouts)
- [API routes](#api-routes)
- [Not found and errors](#not-found-and-errors)
- [Typed links](#typed-links)
- [Checking the table](#checking-the-table)

Agents: request this page with Accept: text/markdown.

[rusty](/)

A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app.

Docs

- [Getting started](/docs/getting-started)
- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)

Build and ship

- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)

For agents

- [/llms.txt](/llms.txt) every doc, as an index
- [/docs/agent-tooling](/docs/agent-tooling) AGENTS.md, routes.json, doctor
- [/docs/error-index](/docs/error-index) every RUSTY-* code

MIT or Apache-2.0 Rendered on the server · client navigation in 4 KB of JS
