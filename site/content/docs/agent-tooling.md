# Agent tooling

Rusty is built for AI coding agents first. Every app explains itself in files and endpoints an agent can read, and every error says where it happened and how to fix it.

## Entry points

| Entry point | What it gives an agent |
|---|---|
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
