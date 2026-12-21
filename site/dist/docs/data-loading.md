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
| --- | --- |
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

[← Previous

view! and components](/docs/view)
[Next →

Metadata](/docs/metadata)

On this page

- [Async pages](#async-pages)
- [The request](#the-request)
- [Where code goes](#where-code-goes)
- [Slow data](#slow-data)
- [Databases](#databases)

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
