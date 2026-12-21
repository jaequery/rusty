# Routing

Routes come from files. `rusty_build::generate()` (called from `build.rs`) scans `app/`, checks every signature with `syn` and writes the route table, so a typo in a route file is a build error with a stable code, not a 404 at runtime.

## Files and URLs

| File | URL |
|---|---|
| `app/page.rs` | `/` |
| `app/about/page.rs` | `/about` |
| `app/blog/[slug]/page.rs` | `/blog/:slug`. Read it with `req.param("slug")`. |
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

## Checking the table

```sh
rusty routes            # a table of every page, API route and layout
rusty routes --json     # the same as /_rusty/routes.json
```

Build-time routing errors have codes: `RUSTY-E002` (no `pub fn page`), `RUSTY-E005` (two files map to one URL), `RUSTY-E008` (invalid folder name), `RUSTY-E009` (wrong arguments). See the [error index](/docs/error-index).
