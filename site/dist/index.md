[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

A web framework for Rust · built for agents

# Files in. Routes out. Rust all the way.

Rusty is a Next.js-style framework where pages are Rust functions that return `view!` markup, rendered on the server. Drop a file in `app/` and the route is live.

Native server or Cloudflare Workers. Tailwind v4 built in. Every page readable by agents.

[Get started](/docs/getting-started) [Read the docs](/docs)

$ rusty new my-app && cd my-app && rusty dev

site/ · this website

- ▶ app/
- · layout.rs
- · not_found.rs
- · page.rs
- · changelog/page.rs
- ▶ docs/
- · layout.rs
- · page.rs
- · [slug]/page.rs
- · templates/page.rs

Live routes

- [/](/) 200
- [/changelog](/changelog) 200
- [/docs](/docs) 200
- [/docs/:slug](/docs/routing) 200
- [/templates](/templates) 200

This site is a Rusty app

The tree and routes above are read from its own route table, live.

5 pages · 2 layouts · rendered on the server

How it works

## Next.js ideas. Rust guarantees.

[01 · Pages are functions

A page is a Rust function, sync or async, that returns view! markup. Text is quoted, expressions are escaped, components are plain functions.

```
// app/blog/[slug]/page.rs
pub async fn page(req: &Request) -> Result<View> {
    let post = load(req.param("slug")).await?;
    Ok(view! { <h1>{post.title}</h1> })
}
```

Read →](/docs/view)
[02 · Folders are URLs

page.rs, layout.rs, [slug], [...rest], (groups), route.rs for APIs, not_found.rs and error.rs. The build checks every signature.

```
app/
  layout.rs           wraps everything
  blog/[slug]/page.rs → /blog/:slug
  api/notes/route.rs  → GET, POST
  not_found.rs        → 404
```

Read →](/docs/routing)
[03 · Streams by default

Wrap a slow section in <Suspense>. The shell goes out at once, sections follow as their data lands, and it still works with JavaScript off.

```
<Suspense fallback={view! { <p>"Loading…"</p> }}>
    <Stats stats={load_stats().await?} />
</Suspense>
```

Read →](/docs/streaming)
[04 · Runs where you ship

The same app runs on a tokio server for rusty dev and Docker, or compiles to WebAssembly for Cloudflare Workers, with D1 as rusty::db.

```
$ rusty build --target workers
rusty: built .rusty/workers/build/index.js
rusty: wrote wrangler.jsonc (D1 bound as DB)
```

Read →](/docs/deploying)

Built for agents

## Agents read it. Agents drive it.

Every Rusty app ships its own AGENTS.md, a route table and an llms.txt index. Errors carry stable `RUSTY-E0xx` codes with the file, the line and a fix. Ask this page for Markdown and you get Markdown.

[Agent tooling](/docs/agent-tooling)

### For agents · machine-readable

|  |  |
| --- | --- |
| /AGENTS.md | conventions, file layout, commands, error index |
| /llms.txt | index of every page and doc |
| /_rusty/routes.json | live route table, methods, params |
| rusty doctor --json | build + health check, exit code 0/1 |
| rusty dev --json | NDJSON build events with coded diagnostics |
| Accept: text/markdown | any page served as markdown |

Start in a minute

## Add a file. Watch the route appear.

[Get started](/docs/getting-started) [Browse templates](/templates)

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
