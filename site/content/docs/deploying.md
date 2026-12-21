# Deploying

A Rusty app runs in two places from the same code: **Cloudflare Workers** (what Fredrin hosting runs) and a **native server** (tokio and hyper) for `rusty start` and containers. An app that needs no server at request time can also be exported as **static files** for any host.

## Cloudflare Workers

`rusty build --target workers` compiles `src/lib.rs` to WebAssembly with `worker-build` (workers-rs), copies `public/`, the compiled CSS and `AGENTS.md` into `.rusty/workers/assets/`, and writes `wrangler.jsonc` once (then it is yours to edit) with the D1 database bound as `DB`.

One-time setup:

```sh
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.9.0 --locked
# rusty preview runs `npx wrangler@4.176.0` (Node.js 22+) unless wrangler is installed
```

Build and preview locally:

```sh
rusty build --target workers           # .rusty/workers/build/index.js + index_bg.wasm
rusty preview --target workers         # local D1 migrations, then wrangler dev on :8787
```

On Workers:

- `src/lib.rs` must include `rusty::routes!();` exactly once (`RUSTY-E080` otherwise): the Worker gets the app from it.
- Only code that compiles to `wasm32-unknown-unknown` runs: no threads, no files, no tokio, no native SQLite (use `rusty::db`). Gate native-only code with `#[cfg(not(target_arch = "wasm32"))]`.
- Other bindings (KV, R2, secrets) are available through `rusty::workers::env()` in wasm32-only code.
- A panic aborts the WebAssembly instance (the request fails) instead of rendering `error.rs`. Return `Err` instead.
- Keep the compressed Worker under 10 MB.

## Fredrin hosting

Fredrin hosting runs apps on Cloudflare Workers with D1 bound as `env.DB`, applies `migrations/` in name order before a deploy goes live, and binds the real database at deploy: never hard-code a `database_id`.

A deploy is started from the Hosting app. The `wrangler.jsonc` that `rusty build --target workers` writes is the standard shape it expects: `main` is `.rusty/workers/build/index.js`, `build.command` is `rusty build --target workers`, `assets.directory` is `.rusty/workers/assets`, and `d1_databases` binds `DB` with `migrations_dir: "migrations"`. The builder needs stable Rust with the `wasm32-unknown-unknown` target, `worker-build` 0.9.0 and the `rusty` CLI to run that build command.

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
