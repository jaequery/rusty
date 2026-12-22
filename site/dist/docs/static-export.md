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

Docs · Build

# Static generation

Rusty renders on request by default. Two build-time features take pages out of the request path: **prerendering** fills the page cache before the first visitor arrives, and the **static export** writes the whole app as plain files that any file server or CDN can host, with no Rust running at all.

## List a dynamic page's params

A dynamic `page.rs` (`[slug]`, `[...rest]`) can list the params it is built for, like Next.js `generateStaticParams`:

```rust
// app/blog/[slug]/page.rs
use rusty::prelude::*;

pub fn generate_static_params() -> Vec<Params> {
    crate::posts::all()
        .into_iter()
        .map(|post| Params::from([("slug", post.slug)]))
        .collect()
}

pub fn page(req: &Request) -> Result<View> {
    let post = crate::posts::find(req.param("slug").unwrap_or_default()).ok_or_else(Error::not_found)?;
    Ok(view! { <h1>{&post.title}</h1> })
}
```

- It may be `async` and may return `Result<Vec<Params>>` (read the list from a database, say). It takes no arguments and must be `pub`; the build checks it (`RUSTY-E120`).
- Each `Params` names every dynamic segment of the route and nothing else. A catch-all value holds the whole rest of the path: `Params::from([("rest", "guides/intro")])`. A set that does not fit is `RUSTY-E122`.
- Listing params makes the page static: it is cached until revalidated (`x-rusty-cache: HIT`), as with `DYNAMIC = ForceStatic`, unless `page.rs` sets `REVALIDATE` or `DYNAMIC` itself. A slug that is not listed still renders on request, and is cached after it.
- `rusty routes --json` and `/_rusty/routes.json` mark the page with `"static_params": true`.

## Prerender at build time

`rusty build` ends by running the release binary with `--prerender`. Every page the [page cache](/docs/caching) may store is rendered once per URL, as HTML and as Markdown, into `.rusty/cache`:

- pages with `REVALIDATE = Some(n)` or `DYNAMIC = ForceStatic`, and
- every param set of pages with `generate_static_params`.

`rusty start` serves from that folder (it sets `RUSTY_CACHE_DISK=.rusty/cache` unless you set it), so the first request is already a `HIT`. The build prints how many pages it stored and lists the ones left to render per request, with the reason: `DYNAMIC = ForceDynamic`, no cache setting, or a render that read cookies, request headers or the session. A page that fails to render is a warning (`RUSTY-E123`); the build still succeeds. `rusty build --json` reports the same lists under `prerender`.

## Export static files

```sh
rusty build --static                     # dist/
rusty build --static --out public-site --trailing-slash --host example.com
```

`rusty build --static` builds as usual, then replaces the output folder with:

| File | From |
| --- | --- |
| `index.html`, `docs/intro.html` | every page, and every param set of dynamic pages |
| `docs/intro/index.html` | the same with `--trailing-slash`, for servers that only map folders to `index.html` |
| `index.md`, `docs/intro.md` | the Markdown twin of each page, for agents |
| `api/feed.json` | the body of a `GET`-only API route, at its path |
| `404.html` | `not_found.rs` (or the built-in 404 page) |
| `llms.txt`, `AGENTS.md` | the agent files |
| `_rusty/nav.js`, `_rusty/globals.css`, `_rusty/islands/*`, `_rusty/js/*` | client navigation, the CSS, islands and JS bundles |
| everything in `public/` | copied as is |

Pages render with `Host: <--host>` (default `localhost`), so canonical and Open Graph URLs built from `req.header("host")` point at the real site. Islands, JS islands and client navigation keep working: their assets are part of the export.

Cloudflare Workers static assets, Netlify and Vercel serve `docs/intro.html` at `/docs/intro`. Plain file servers (`python3 -m http.server`, nginx without `try_files`, S3 website hosting) want `--trailing-slash`. Rusty's own site is built this way: `cd site && rusty build --static --out dist`.

### What cannot be static

A file server cannot run code, so the export refuses, and writes nothing, when a route needs a server. It fails with `RUSTY-E121` and lists every such route with the reason:

- a dynamic page without `generate_static_params`, or a dynamic API route,
- an API route answering anything but `GET`,
- a page with Server Actions (their `POST`s need a server),
- `DYNAMIC = ForceDynamic`,
- a page, layout or `app/middleware.rs` that reads cookies, request headers other than `Host`, or the session, or sets a cookie: its answer depends on the visitor.

A page that does not answer `200` (a listed slug with no post, a middleware redirect) is `RUSTY-E123`. When a page or API route writes a file that something else writes too (`app/about/page.rs` and `public/about.html` both make `about.html`; with `--trailing-slash`, `about/index.html`), the export reports `RUSTY-E125` with the file and both sources instead of letting one silently replace the other. Headers that middleware adds with `set_response_header` are not part of the files. To keep any of these, deploy the app as a server instead: see [Deploying](/docs/deploying).

[← Previous

Testing](/docs/testing)
[Next →

Deploying](/docs/deploying)

On this page

- [List a dynamic page's params](#list-a-dynamic-page-s-params)
- [Prerender at build time](#prerender-at-build-time)
- [Export static files](#export-static-files)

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
