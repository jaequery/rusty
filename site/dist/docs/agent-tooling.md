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

Docs · Agents

# Agent tooling

Rusty is built for AI coding agents first. Every app explains itself in files and endpoints an agent can read, and every error says where it happened and how to fix it.

## Entry points

| Entry point | What it gives an agent |
| --- | --- |
| `AGENTS.md` (also served at `/AGENTS.md`) | the contract: commands, file layout, routing rules, signatures, `view!` syntax, conventions and the error index |
| `/llms.txt` | an index of the docs, every page and every API route, in the [llms.txt](https://llmstxt.org) format |
| `/_rusty/routes.json` | the route table: under `rusty dev`, or in production with `RUSTY_EXPOSE_ROUTES=1` |
| `Accept: text/markdown` | any page converted to Markdown (headings, links, lists, tables, code) |
| `rusty routes --json` | the same table as `/_rusty/routes.json`, without a server |
| `rusty doctor --json` | a read-only health check: toolchain, Rusty's version, Tailwind binary and checksum, layout, route conflicts, `cargo check`; exit 0 or 1 |
| `rusty dev --json`, `rusty build --json` | NDJSON events with coded diagnostics |

## The route table

`kind` is `page`, `route` (API) or `layout`; `layouts` is the chain that wraps the entry, outermost first. `middleware` is `null`, or `{"file": "app/middleware.rs", "matcher": [..] or null, "async": bool}`:

```json
{
  "app": "my-app",
  "routes": [
    { "path": "/", "kind": "layout", "methods": [], "params": [], "file": "app/layout.rs", "layouts": [], "async": false },
    { "path": "/", "kind": "page", "methods": ["GET", "HEAD"], "params": [], "file": "app/page.rs", "layouts": ["app/layout.rs"], "async": false },
    { "path": "/api/hello", "kind": "route", "methods": ["GET"], "params": [], "file": "app/api/hello/route.rs", "layouts": [], "async": true }
  ],
  "not_found": null,
  "error": null,
  "middleware": null
}
```

## llms.txt

`/llms.txt` is generated from `app/` at build time. To add to it, create `app/llms.txt`: its contents are appended (use `## Section` headings and `- [name](url): notes` lists). This site does exactly that to list every doc. A file at `public/llms.txt` replaces the whole index.

## Markdown responses

Request any page with `Accept: text/markdown` and Rusty converts its HTML to Markdown: headings, paragraphs, links, lists, tables and code blocks, without scripts and styles. Pages send `Vary: Accept`, and Markdown requests are always rendered in full (never streamed).

```sh
curl -s https://<this site>/docs/routing -H 'Accept: text/markdown'
```

## Coded diagnostics

Every error starts with a stable code: `RUSTY-E0xx` for routing, the CLI and the runtime, `RUSTY-V0xx` for `view!`. A code never changes its meaning. Each diagnostic names the file and line, a hint and a docs anchor:

```
[RUSTY-E070] app/page.rs:10:23: mismatched types (rustc E0308)
  hint: fix the Rust error at the file and line shown; `rustc --explain <code>` explains the rustc code
  docs: AGENTS.md#rusty-e070
```

With `--json` the same diagnostic is `{"code","message","file","line","column","rustc_code","hint","docs"}`. Any Rust compile error in your code is `RUSTY-E070` (the rustc code is kept in `rustc_code`). See the [error index](/docs/error-index).

## The loop for an agent

1. Read `AGENTS.md`.
2. Run `rusty doctor --json` and fix every `fail`.
3. Start `rusty dev --json` in the background and watch for `build` events.
4. Change a file, wait for `{"event":"build","ok":true}` (`"kind":"hot"` when only `view!` markup changed and no build ran, `"rebuild"` otherwise; `timing` holds each step in ms), then check the route with `curl` (add `-H 'Accept: text/markdown'` to read it as text).

[← Previous

Deploying](/docs/deploying)
[Next →

Error index](/docs/error-index)

On this page

- [Entry points](#entry-points)
- [The route table](#the-route-table)
- [llms.txt](#llms-txt)
- [Markdown responses](#markdown-responses)
- [Coded diagnostics](#coded-diagnostics)
- [The loop for an agent](#the-loop-for-an-agent)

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
