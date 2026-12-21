[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

Templates

# Start from a working app.

Every template is a complete Rusty project with its own AGENTS.md, Tailwind v4 set up and a Workers-ready `src/lib.rs`. Pick one with `--template`.

template ● available

## minimal

The default. One page, one layout, the global CSS, an example API route and island, plus the C2 welcome page that draws your real route table.

$ rusty new my-app

- · app/layout.rs
- · app/page.rs
- · app/globals.css
- · app/api/hello/route.rs
- · src/welcome.rs
- · src/components.rs
- · Dockerfile
- · AGENTS.md

File routing Tailwind v4 API route Workers-ready

template ● available

## blog

Markdown posts, an index page and [slug] routes, with per-post metadata and Open Graph tags.

$ rusty new my-blog --template blog

- · app/page.rs
- · app/blog/[slug]/page.rs
- · content/posts/*.md
- · src/posts.rs
- · src/markdown.rs

[slug] routes Markdown Metadata

template ● available

## api-sqlite

Route handlers plus a page backed by SQLite through rusty::db: SQLite natively, D1 on Workers, with migrations.

$ rusty new my-api --template api-sqlite

- · app/api/items/route.rs
- · app/api/items/[id]/route.rs
- · app/page.rs
- · src/items.rs
- · migrations/0001_init.sql

rusty::db Migrations D1

template ● available

## i18n

English at / and French at /fr: locales in rusty.toml, messages read with a compile-time checked t!, hreflang tags and a language switcher.

$ rusty new my-site --template i18n

- · rusty.toml
- · messages/en.toml
- · messages/fr.toml
- · app/layout.rs
- · app/page.rs
- · app/about/page.rs

Locales t! messages hreflang

Every template also ships the starter components in `src/components.rs`, styled by the `@theme` tokens, and a multi-stage Dockerfile. See [Getting started](/docs/getting-started).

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
