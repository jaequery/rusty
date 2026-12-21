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

Docs

# Everything in one place.

Written for people and for coding agents. Every page here is also served as Markdown (request it with `Accept: text/markdown`), and [/llms.txt](/llms.txt) lists them all.

Start

[Getting started

Install the rusty CLI, create an app, run it and make your first page.](/docs/getting-started)

Core

[Routing

File-based routing: pages, layouts, dynamic and catch-all segments, groups, API routes, typed links checked at compile time (href!), 404 and error pages.](/docs/routing)
[view! and components

The view! macro: quoted text, expressions, attributes, control flow, escaping and #[component].](/docs/view)
[Data loading

Async pages and layouts, reading the request, errors with ?, and API handlers.](/docs/data-loading)
[Metadata

Titles, descriptions, canonical URLs and Open Graph and Twitter tags merged through the layout chain.](/docs/metadata)
[Streaming

Streaming SSR with <Suspense>: the shell first, slow sections later, correct without JavaScript.](/docs/streaming)
[Caching

ISR-style page caching with REVALIDATE, on-demand revalidation and a data cache, native and on Workers.](/docs/caching)
[Cookies and sessions

Cookies with secure defaults, signed and encrypted cookies, sessions in a cookie or the database, and Argon2id password hashing.](/docs/cookies-and-sessions)
[Middleware

app/middleware.rs runs before routes: auth gates, redirects, rewrites and response headers, with a MATCHER.](/docs/middleware)
[Internationalization

Locales in rusty.toml: every page under /{locale}/, locale detection, compile-time checked t! messages with plurals, and hreflang.](/docs/i18n)
[Forms and Server Actions

Server Actions in page.rs: form and multipart parsing, uploads, field errors, 303 redirects, cross-site protection and no-reload submits.](/docs/forms)
[Navigation

Client navigation by default: links swap pages in place, shared layouts and islands keep their state, prefetch on hover.](/docs/navigation)
[Islands

Interactive components compiled to WebAssembly and hydrated in the browser.](/docs/islands)
[JS islands and npm

Browser npm packages with rusty add, bundled by a pinned esbuild and mounted with <JsIsland>.](/docs/js-islands)

Build

[Images

<Image> with srcset, lazy loading and blurred previews, the /_rusty/image optimizer (AVIF, WebP), copies at build time and Open Graph images from view!.](/docs/images)
[Styling with Tailwind

Tailwind v4 through the pinned standalone CLI: tokens, fonts, the desk: breakpoint and matching a site's look.](/docs/styling)
[Database

rusty::db: one async API over SQLite natively and Cloudflare D1 on Workers, with plain SQL migrations.](/docs/database)
[Testing

rusty::test: in-process requests with a cookie jar and CSRF, assertions, CSS selectors, snapshots, a fresh database per test, and rusty test.](/docs/testing)
[Static generation

generate_static_params, prerendering at build time and rusty build --static: the whole app as plain files for any static host.](/docs/static-export)
[Deploying

Ship to Fredrin hosting on Cloudflare Workers, or run the native server in Docker.](/docs/deploying)

Agents

[Agent tooling

AGENTS.md, /llms.txt, /_rusty/routes.json, Markdown responses, rusty doctor --json and coded diagnostics.](/docs/agent-tooling)
[Error index

Every RUSTY-* error code with what it means and how to fix it.](/docs/error-index)

Project

[Benchmarks

Rusty vs Next.js on the same five pages: requests per second, latency, memory, CPU, cold start and bytes shipped, with the method.](/docs/benchmarks)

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
