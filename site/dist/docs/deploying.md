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

# Deploying

A Rusty app runs in two places from the same code: **Cloudflare Workers** (what Fredrin hosting runs) and a **native server** (tokio and hyper) for `rusty start` and containers. An app that needs no server at request time can also be exported as **static files** for any host.

## Cloudflare Workers

`rusty build --target workers` compiles `src/lib.rs` to WebAssembly with `worker-build` (workers-rs), copies `public/`, the compiled CSS and `AGENTS.md` into `.rusty/workers/assets/`, writes the deploy bundle `deploy/` (the Worker in `worker/`, the static files in `assets/`, and `rusty-bundle.json`), copies it to `dist/`, and writes `wrangler.jsonc` once (then it is yours to edit): `main` is `dist/worker/index.js`, `assets.directory` is `dist/assets`, there is no build command, and the D1 database is bound as `DB`.

One-time setup:

```sh
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.9.0 --locked
# rusty preview runs `npx wrangler@4.176.0` (Node.js 22+) unless wrangler is installed
```

Build and preview locally:

```sh
rusty build --target workers           # deploy/ (commit it) and dist/: the Worker + its static files
rusty preview --target workers         # local D1 migrations, then wrangler dev on :8787 (run again after edits)
```

On Workers:

- `src/lib.rs` must include `rusty::routes!();` exactly once (`RUSTY-E080` otherwise): the Worker gets the app from it.
- Only code that compiles to `wasm32-unknown-unknown` runs: no threads, no files, no tokio, no native SQLite (use `rusty::db`). Gate native-only code with `#[cfg(not(target_arch = "wasm32"))]`.
- Other bindings (KV, R2, secrets) are available through `rusty::workers::env()` in wasm32-only code.
- A panic aborts the WebAssembly instance (the request fails) instead of rendering `error.rs`. Return `Err` instead.
- Keep the compressed Worker under 10 MB.

## Fredrin hosting

Fredrin hosting runs apps on Cloudflare Workers with D1 bound as `env.DB`, applies `migrations/` in name order before a deploy goes live, and binds the real database at deploy: never hard-code a `database_id`.

Its builder runs JavaScript only (no cargo, no wasm32 target), so a Rusty app is compiled ahead of time and the compiled Worker is committed. The host runs `npm run build`, which every `rusty new` project defines as `node scripts/hosting-build.mjs` (plain Node, no dependencies): it checks the committed `deploy/` and copies it to `dist/`, which `wrangler.jsonc` serves.

```sh
rusty build --target workers           # where Rust is installed: writes deploy/
git add deploy && git commit -m "..."  # commit the bundle with the change it was built from
git push                               # the host runs `npm run build`, then deploys dist/
```

`npm run build` fails instead of deploying something wrong:

- `RUSTY-E107`: no `deploy/rusty-bundle.json`, or a file it lists is missing. Run `rusty build --target workers` and commit `deploy/`.
- `RUSTY-E108`: `deploy/` was built from other sources. The bundle records a hash of `Cargo.toml`, `Cargo.lock`, `build.rs`, `rusty.toml`, `app/`, `src/`, `public/`, `js/`, `messages/` and `content/` (dotfiles skipped, CRLF read as LF), and the script hashes the checkout the same way. Rebuild and commit; `RUSTY_ALLOW_STALE_BUNDLE=1` deploys the old bundle on purpose.

Check a deploy locally without Rust: `npm run build && npx wrangler deploy --dry-run`. In CI, `node scripts/hosting-build.mjs --check` fails a pull request whose bundle is out of date.

A `wrangler.jsonc` written by an older `rusty` (`main` in `.rusty/workers/`, `build.command` = `rusty build --target workers`) needs the Rust toolchain on the builder. `rusty` never rewrites it; `rusty build --target workers` prints what to change: `main` to `dist/worker/index.js`, `assets.directory` to `dist/assets`, remove `build`, and add `"build": "node scripts/hosting-build.mjs"` to `package.json` (copy the script from a new `rusty new` app).

Cookies on a shared hosting domain must use the `__Host-` prefix with `Secure`, `Path=/` and no `Domain`.

## Native server and Docker

```sh
rusty build                    # minified CSS + cargo build --release, then prerenders cached pages
rusty start --port 3000        # runs the release build from the project root
```

`rusty build` prerenders every cached page into `.rusty/cache`, which `rusty start` serves from (see [Static generation](/docs/static-export)).

The binary reads `PORT` and `HOST` (default `127.0.0.1:3000`; use `HOST=0.0.0.0` in a container) and `RUSTY_ROOT` (the directory holding `public/` and `.rusty/`).

Every project from `rusty new` has a multi-stage `Dockerfile` and `.dockerignore`. `rusty docker` prints the commands:

```sh
rusty docker                                  # prints these, with --build-context for a local Rusty checkout
docker build -t my-app .
docker run --rm -p 3000:3000 my-app           # -v my-app-data:/app/data keeps a rusty::db database
```

The image caches dependencies with cargo-chef, builds the CSS with the same pinned Tailwind as `rusty build` (checksum-verified), and runs on `gcr.io/distroless/cc-debian12:nonroot` as a non-root user. Its `HEALTHCHECK` runs `/app/server --healthcheck`, and apps using `rusty::db` apply `migrations/` when the container starts. Islands are not compiled to WebAssembly in the image yet; they render as static HTML there.

## Static files

`rusty build --static` writes every page (and every param set from `generate_static_params`), its Markdown twin, `404.html`, `public/` and the built assets to `dist/`. Upload that folder to any static host: Cloudflare Workers static assets, Netlify, S3, GitHub Pages (with `--trailing-slash`). Routes that need a server (Server Actions, non-`GET` API routes, pages that read cookies) make it fail with `RUSTY-E121`, listed one by one. See [Static generation](/docs/static-export).

[← Previous

Static generation](/docs/static-export)
[Next →

Agent tooling](/docs/agent-tooling)

On this page

- [Cloudflare Workers](#cloudflare-workers)
- [Fredrin hosting](#fredrin-hosting)
- [Native server and Docker](#native-server-and-docker)
- [Static files](#static-files)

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
