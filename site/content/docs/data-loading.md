# Data loading

Pages and layouts can be `async`. Load what the page needs, then render: there is no separate loader API, and no client-side fetching to wire up.

## Async pages

```rust
use rusty::prelude::*;

pub async fn page(req: &Request) -> Result<View> {
    let slug = req.param("slug").unwrap_or_default();
    let post = load_post(slug).await?.ok_or_else(Error::not_found)?;
    Ok(view! {
        <article>
            <h1>{&post.title}</h1>
            <p>{&post.body}</p>
        </article>
    })
}
```

- `?` works on anything that converts into `rusty::Error`. Any `std::error::Error` converts with status 500.
- `Err(Error::not_found())` renders the 404 page; `Error::new(403, "message")` sets another status.
- An `Err` renders the nearest `error.rs` (see [Routing](/docs/routing#not-found-and-errors)).

Layouts can be async too (`pub async fn layout(req: &Request, children: View) -> View`), for data every page under them shares, such as the signed-in user.

## The request

`Request` gives you:

| Method | Returns |
|---|---|
| `method()`, `path()` | the HTTP method and the path |
| `param(name)` | a `[param]` or `[...rest]` segment |
| `query_param(name)` | a query string value |
| `header(name)` | a request header |
| `body()`, `text()`, `json::<T>()` | the body (API routes) |
| `manifest()` | the route table, the same data as `/_rusty/routes.json` |

## Where code goes

Keep pages thin: load data, then render. Put data access and reusable markup in `src/` modules declared in `src/lib.rs`, and import them with `use crate::module::Item;`.

## Slow data

If one part of a page is slow, do not make the whole page wait: wrap it in `<Suspense>` and the rest is sent at once. See [Streaming](/docs/streaming).

## Databases

`rusty::db` is one async SQL API over SQLite natively and Cloudflare D1 on Workers. See [Database](/docs/database).
