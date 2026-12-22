# Rusty

A Next.js-style web framework written in Rust and built for AI coding agents.

- **Pages are Rust functions** returning JSX-like `view!` markup, rendered on the server. They may be `async`.
- **File-based routing:** `app/blog/[slug]/page.rs` serves `/blog/:slug`. Nested `layout.rs` files wrap
  their children. `app/api/**/route.rs` exports `GET`/`POST`/... handlers.
- **Islands:** mark a component `#[island]` and it hydrates in the browser from WebAssembly, with
  signals and `on:click` handlers. Pages without islands ship zero JavaScript.
- **Tailwind v4** through the official standalone CLI, pinned, checksum-verified and managed for you.
- **Agent-first:** every project ships an `AGENTS.md` with the conventions and stable error codes, and
  serves `/llms.txt`, `/_rusty/routes.json` (in dev) and any page as Markdown (`Accept: text/markdown`).
- **Caching like ISR:** `pub const REVALIDATE: Option<u64> = Some(60);` in `page.rs` serves a stored
  copy and refreshes it in the background (`x-rusty-cache: HIT|MISS|STALE|BYPASS`);
  `rusty::cache::revalidate_path`/`revalidate_tag` purge on demand; `rusty::cache::cached` caches data.
- **Runs natively or on Cloudflare Workers:** `rusty build --target workers` compiles the same app to
  WebAssembly (workers-rs). `rusty::db` is one async SQL API over SQLite natively and D1 on Workers.

## Quick start

Requires stable Rust ([rustup.rs](https://rustup.rs)) and, for islands, the WASM target:
`rustup target add wasm32-unknown-unknown`.

```sh
cargo install --path crates/rusty-cli     # installs the `rusty` binary
rusty new my-app
cd my-app
rusty dev                                 # http://localhost:3000
```

A new app comes with the Worker that Fredrin hosting deploys (`deploy/`) prebuilt, so its first push goes
live. The first build compiles dependencies (about a minute). After that, saving a file rebuilds in about a
second and reloads the browser. `/` is a Hello World page: edit `app/page.rs` to make it yours. Add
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
| `rusty new <name> [--template minimal\|blog\|api-sqlite\|i18n]` | create a project: a Hello World page (default), a Markdown blog, a CRUD API over SQLite/D1, or an English + French site |
| `rusty dev [--port 3000] [--json]` | dev server with live reload and an error overlay; `--json` prints NDJSON events |
| `rusty build [--json]` | minified CSS, island WASM and a release binary; `--json` reports coded diagnostics |
| `rusty start [--port 3000]` | run the release binary |
| `rusty test [--json]` | `cargo test` with failures as coded diagnostics; tests use `rusty::test` (in-process requests, CSS selectors, snapshots, a fresh database per test) |
| `rusty routes [--json]` | the route table (`--json` = `/_rusty/routes.json`) |
| `rusty doctor [--json]` | read-only health check; exit 0 or 1 |
| `rusty capture <url> [--json]` | save a site's look (screenshots, layout outline, design tokens, Tailwind `@theme`) to `design/refs/<domain>/`; needs Chrome or Chromium |
| `rusty build --target workers` | a Cloudflare Worker (wasm32) in `deploy/` (commit it; `npm run build` deploys it without Rust), plus `wrangler.jsonc` |
| `rusty preview --target workers [--port 8787]` | the Worker under `wrangler dev`, with a local D1 database |
| `rusty db migrate` | apply `migrations/*.sql` to the native SQLite database (the app also applies them on start) |
| `rusty docker [--json]` | print the `docker build` / `docker run` commands for the project's multi-stage `Dockerfile` |

A new project gets Rusty from this repository, at the version of the `rusty` command that created it: the tag
of a release, or the commit of a `-dev` version (`rusty --version` prints it; the commit must be on GitHub).
Rusty is not on crates.io. Set `RUSTY_PATH=/path/to/checkout` before `rusty new` to depend on a local checkout
(when you work on Rusty itself), or `RUSTY_GIT=<url>` for a fork. The command and the app must be exactly the
same version: otherwise `rusty build`, `rusty dev` and `rusty preview` stop with `RUSTY-E179` and both fixes.

## Repository

| Crate | |
|---|---|
| `crates/rusty` | runtime: views, routing, requests and responses, islands and signals, the native server (`native`), the browser runtime (`hydrate`), the Workers adapter (`workers`), `rusty::db` (`db`) and the test kit `rusty::test` (`test`) |
| `crates/rusty-macros` | `view!`, `#[component]` and `#[island]` |
| `crates/rusty-build` | build-time route codegen from `app/` |
| `crates/rusty-cli` | the `rusty` binary and the embedded templates (`minimal` base, `blog`, `api-sqlite` and `i18n` overlays) |
| `site` | Rusty's own site and docs, built with Rusty (`cd site && ../target/debug/rusty dev`) |

See [`AGENTS.md`](AGENTS.md) to work on Rusty itself. Run `cargo fmt --all`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` before sending a change.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you,
as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
