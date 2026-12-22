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

# Caching

Rusty renders on the server on every request by default. A page can opt into caching in the style of Next.js incremental static regeneration (ISR): it is rendered once, served from the cache, and refreshed in the background once it goes stale. It works the same on the native server and on Cloudflare Workers.

## Cache a page

Export `REVALIDATE` from `page.rs`:

```rust
// app/blog/[slug]/page.rs
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);   // fresh for 60 seconds

pub async fn page(req: &Request) -> Result<View> {
    // ...
}
```

| Setting | Effect |
| --- | --- |
| `REVALIDATE: Option<u64> = Some(n)` | stored for `n` seconds, then stale-while-revalidate |
| `REVALIDATE = None` or `Some(0)` (the default) | not cached |
| `DYNAMIC = Dynamic::ForceDynamic` | never cached, whatever `REVALIDATE` says |
| `DYNAMIC = Dynamic::ForceStatic` | cached until revalidated on demand (or for `REVALIDATE` seconds if set) |

Both must be `pub const` (`RUSTY-E090`). `Dynamic` is `rusty::cache::Dynamic`.

## What the response says

Every cached page answers with an `x-rusty-cache` header:

| Value | Meaning |
| --- | --- |
| `MISS` | no stored copy: rendered now and stored |
| `HIT` | served from the cache, inside the window |
| `STALE` | past the window: the old copy is served while the page re-renders in the background (once); the next request gets the new copy |
| `BYPASS` | rendered and not stored |

```sh
curl -s -D - http://localhost:3000/blog/hello -o /dev/null | grep x-rusty-cache
```

- The key is the path, the query string and the variant: HTML, or Markdown for `Accept: text/markdown`.
- A cached page is rendered fully (`<Suspense>` sections resolved) and sent in one piece, not streamed.

## What is never cached

`BYPASS`, every time:

- requests with an `Authorization` header (the cache is not even read);
- renders that read any request header (`req.header("cookie")`, `req.headers()`, ...), because the output may differ per visitor;
- renders that read data cached with `Some(0)`;
- responses that are not `200`, that set a cookie, or where a `<Suspense>` section failed.

Only `GET` and `HEAD` use the cache. Error and 404 pages are never cached. Read personal headers unconditionally, or use `ForceDynamic`: a page that reads a cookie only sometimes can be stored from a render that did not.

## Revalidate on demand

From a route handler, after a write. The next request renders afresh (`MISS`):

```rust
// app/api/posts/route.rs
use rusty::prelude::*;

pub async fn POST(req: Request) -> Result<Response> {
    // ... save the post ...
    rusty::cache::revalidate_path("/blog/hello").await;   // every query, HTML and Markdown
    rusty::cache::revalidate_tag("posts").await;          // every page and value tagged "posts"
    Ok(Response::new(204))
}
```

## Cache data

`cached(key, revalidate, tags, future)` stores any serde value. Errors are returned and not stored. A page is tagged with the tags of the data it reads, and its window shrinks to that data's:

```rust
let posts: Vec<Post> = rusty::cache::cached("posts:all", Some(300), &["posts"], async {
    db()?.query("SELECT id, title FROM posts", params![]).await
}).await?;
```

With the `fetch` feature (`rusty = { ..., features = ["fetch"] }`), `rusty::cache::fetch(url, revalidate, tags)` is a cached `GET` with `.text()` and `.json::<T>()`. A failure or a non-2xx status is `RUSTY-E092` and is not cached.

## Where it is stored

- **Native:** memory, least recently used out first (`RUSTY_CACHE_MAX_ENTRIES`, default 1000; `RUSTY_CACHE_MAX_BYTES`, default 64 MiB). Set `RUSTY_CACHE_DISK=.rusty/cache` to also keep it on disk, in a folder per build. The disk store is not size-bounded. `rusty dev` restarts the app on every change, which empties the memory.
- **Cloudflare Workers:** the isolate's memory plus a named cache of the Cache API (never `caches.default`, which Fredrin hosting turns off). A stale page is refreshed inside `waitUntil`. Stored pages belong to one build, so a deploy starts empty. Revalidation times go to the R2 bucket bound as `FILES` (a new app has it), shared by every location; to KV when you bind a namespace as `RUSTY_CACHE` in `wrangler.jsonc`; with neither, to the Cache API, per location. Where the Cache API is unavailable, each isolate caches in memory only.
- `RUSTY_CACHE=off` turns all caching off.

## Fill it at build time

`rusty build` prerenders every cached page into `.rusty/cache`, and `rusty start` serves from it, so the first request is a `HIT`. Dynamic pages list their params with `generate_static_params()`. See [Static generation](/docs/static-export), which also covers `rusty build --static` for hosting the app as plain files.

[← Previous

Streaming](/docs/streaming)
[Next →

Cookies and sessions](/docs/cookies-and-sessions)

On this page

- [Cache a page](#cache-a-page)
- [What the response says](#what-the-response-says)
- [What is never cached](#what-is-never-cached)
- [Revalidate on demand](#revalidate-on-demand)
- [Cache data](#cache-data)
- [Where it is stored](#where-it-is-stored)
- [Fill it at build time](#fill-it-at-build-time)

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
