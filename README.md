# Rusty

A Next.js-style web framework written in Rust and built for AI coding agents.

- **Pages are Rust functions** returning JSX-like `view!` markup, rendered on the server. They may be `async`.
- **File-based routing:** `app/blog/[slug]/page.rs` serves `/blog/:slug`. Nested `layout.rs` files wrap
  their children. `app/api/**/route.rs` exports `GET`/`POST`/... handlers.
- **Tailwind v4** through the official standalone CLI, pinned, checksum-verified and managed for you.
- **Agent-first:** every project ships an `AGENTS.md` with the conventions and stable error codes, and
  serves `/llms.txt`, `/_rusty/routes.json` (in dev) and any page as Markdown (`Accept: text/markdown`).

## Quick start

Requires stable Rust ([rustup.rs](https://rustup.rs)).

```sh
cargo install --path crates/rusty-cli     # installs the `rusty` binary
rusty new my-app
cd my-app
rusty dev                                 # http://localhost:3000
```

The first build compiles dependencies (about a minute). After that, saving a file rebuilds in about a
second and reloads the browser. The welcome page lists your real files and routes. Add
`app/blog/[slug]/page.rs` and `/blog/hello` starts working:

```rust
use rusty::prelude::*;

pub async fn page(req: &Request) -> View {
    let slug = req.param("slug").unwrap_or_default();
    view! { <h1 class="text-4xl">{slug}</h1> }
}
```

| Command | |
|---|---|
| `rusty new <name> [--template minimal]` | create a project |
| `rusty dev [--port 3000] [--json]` | dev server with live reload and an error overlay; `--json` prints NDJSON events |
| `rusty build [--json]` | minified CSS plus a release binary; `--json` reports coded diagnostics |
| `rusty start [--port 3000]` | run the release binary |
| `rusty routes [--json]` | the route table (`--json` = `/_rusty/routes.json`) |
| `rusty doctor [--json]` | read-only health check; exit 0 or 1 |
| `rusty capture <url> [--json]` | save a site's look (screenshots, layout outline, design tokens, Tailwind `@theme`) to `design/refs/<domain>/`; needs Chrome or Chromium |

Projects created from a checkout depend on it by path. Set `RUSTY_PATH=/path/to/checkout` or
`RUSTY_GIT=<url>` before `rusty new` to choose another source.

## Repository

| Crate | |
|---|---|
| `crates/rusty` | runtime: views, routing, requests and responses, plus the native server (`native` feature) |
| `crates/rusty-macros` | `view!` and `#[component]` |
| `crates/rusty-build` | build-time route codegen from `app/` |
| `crates/rusty-cli` | the `rusty` binary and the embedded `minimal` template |

See [`AGENTS.md`](AGENTS.md) to work on Rusty itself. Run `cargo fmt --all`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` before sending a change.
