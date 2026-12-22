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

`rusty build --target workers` compiles `src/lib.rs` to WebAssembly with `worker-build` (workers-rs), copies `public/`, the compiled CSS and `AGENTS.md` into `.rusty/workers/assets/`, writes the deploy bundle `deploy/` (the Worker in `worker/`, the static files in `assets/`, and `rusty-bundle.json`), copies it to `dist/`, and writes `wrangler.jsonc` once (then it is yours to edit): `main` is `dist/worker/index.js`, `assets.directory` is `dist/assets`, there is no build command, the D1 database is bound as `DB` and an R2 bucket as `FILES`.

The first build installs the wasm32 target and the pinned `worker-build` if they are missing. `rusty preview` runs `npx wrangler@4.176.0` (Node.js 22+) unless wrangler is installed.

Build and preview locally:

```sh
rusty build --target workers           # deploy/ (commit it) and dist/: the Worker + its static files
rusty preview --target workers         # local D1 migrations, then wrangler dev on :8787 (a quick, unoptimized build; run again after edits)
```

On Workers:

- `src/lib.rs` must include `rusty::routes!();` exactly once (`RUSTY-E080` otherwise): the Worker gets the app from it.
- Only code that compiles to `wasm32-unknown-unknown` runs: no threads, no files, no tokio, no native SQLite (use `rusty::db`). Gate native-only code with `#[cfg(not(target_arch = "wasm32"))]`.
- Uploads and other files go through `rusty::files` (R2; a local folder natively). Other bindings (KV, secrets) are available through `rusty::workers::env()` in wasm32-only code.
- A panic aborts the WebAssembly instance (the request fails) instead of rendering `error.rs`. Return `Err` instead.
- The compressed Worker must stay under 10 MB and every static file under 25 MB (`RUSTY-E109`), with 128 MB of memory per request.

## Fredrin hosting

Three steps, from nothing to live:

1.
   **Create the app.** `rusty new` takes a second: it also writes `wrangler.jsonc`, a prebuilt Worker in `deploy/`, and starts a git repository.
```sh
rusty new my-app && cd my-app
```
2.
   **Push it** to the repository of your Fredrin project.
```sh
git add -A && git commit -m "First commit"
git remote add origin <your repository> && git push -u origin HEAD
```
3.
   **It is live.** The host runs `npm run build`, applies `migrations/` in name order, binds D1 as `DB` and R2 as `FILES`, and deploys.

If the app has forms, sessions or signed cookies, also set the secret `RUSTY_SECRET` on the host (`openssl rand -base64 48`): without it they are refused, while pages and API routes work.

### Later changes

The first change you commit compiles the Worker, which takes a few minutes once; later ones are quick. The host has no Rust, so the compiled Worker is committed with the sources it was built from. One command refreshes it:

```sh
rusty build --target workers    # then commit deploy/ with your change
```

You rarely type it. The pre-commit hook of a new project runs it when a commit changes the sources, `rusty dev` does it after 30 seconds without an edit, `rusty build` after the native build, and `.github/workflows/deploy-bundle.yml` on a push that skipped the hook. In a clone, turn the hook on with `git config core.hooksPath .githooks`.

`npm run build` (`scripts/hosting-build.mjs`, plain Node) fails instead of deploying something wrong:

- `RUSTY-E107`: no `deploy/rusty-bundle.json`, or a file it lists is missing.
- `RUSTY-E108`: `deploy/` was built from other sources or another npm lockfile. The bundle records a hash of `Cargo.toml`, `Cargo.lock`, `build.rs`, `rusty.toml`, `app/`, `src/`, `public/`, `js/`, `messages/` and `content/` (dotfiles skipped, CRLF read as LF), and the script hashes the checkout the same way. `RUSTY_ALLOW_STALE_BUNDLE=1` deploys the old bundle on purpose.
- `RUSTY-E109`: the Worker or a static file is over a size limit.

### Check the rules

```sh
rusty doctor --hosting fredrin                    # bundle, sizes, wrangler.jsonc, migrations, cookies
npm run build && npx wrangler deploy --dry-run    # what the host does, without deploying
```

What a new app already follows:

| Rule | In Rusty |
| --- | --- |
| Session and CSRF cookies are `__Host-` | `__Host-rusty-session`, `__Host-rusty-csrf` |
| D1 bound as `DB`, no `database_id` or `DATABASE_URL` | `rusty::db`, `migrations/0001_name.sql` |
| Files in R2, never on disk | `rusty::files`, bound as `FILES` |
| No `caches.default` | the page cache uses a named cache, and R2 for revalidation times |
| No native image libraries | `<Image>` copies are made at build time |
| Rate limits | `rusty::rate_limit::per_visitor(req, "RATE_LIMITER")` with a `ratelimits` binding |

A `wrangler.jsonc` written by an older `rusty` (`main` in `.rusty/workers/`, `build.command` = `rusty build --target workers`) needs the Rust toolchain on the builder. `rusty` never rewrites it; `rusty build --target workers` prints what to change: `main` to `dist/worker/index.js`, `assets.directory` to `dist/assets`, remove `build`, and add `"build": "node scripts/hosting-build.mjs"` to `package.json` (copy the script from a new `rusty new` app).

Name your own login cookies `__Host-…` too (`Secure`, `Path=/`, no `Domain`): apps share the hosting domain.

## Building on a host with Rust

There are two ways to build for Workers, with the same command. Which one applies depends only on whether the host has Rust:

|  | The host has no Rust | The host compiles the app |
| --- | --- | --- |
| Example | [Fredrin hosting](#fredrin-hosting) | your own CI or build server |
| You commit | the sources and `deploy/`, the Worker built from them | the sources |
| The host runs | `npm run build`: checks `deploy/` and copies it to `dist/` | `rusty build --target workers`: compiles, then writes `deploy/` and `dist/` |

A host that compiles needs Rust and a C linker (`gcc`), the wasm32 target, `worker-build` 0.9.0 and Node.js 22+, and the `rusty` command of exactly the app's version. On Linux x64, in a clone of the app:

```sh
# Once per machine (or in its image)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
. "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.9.0 --locked

# The `rusty` command of the version Cargo.toml names (a `tag`; for a `rev`, compile it: see below)
version=$(sed -n 's/^rusty-build = .*tag = "\([^"]*\)".*/\1/p' Cargo.toml)
curl -fLO --output-dir /tmp "https://github.com/jaequery/rusty/releases/download/$version/rusty-linux-x64"
curl -fLO --output-dir /tmp "https://github.com/jaequery/rusty/releases/download/$version/rusty-linux-x64.sha256"
(cd /tmp && sha256sum -c rusty-linux-x64.sha256) \
  && install -D -m 755 /tmp/rusty-linux-x64 ~/.local/bin/rusty
export PATH="$HOME/.local/bin:$PATH"

rusty build --target workers              # dist/: the Worker and its static files
npx wrangler@4.176.0 deploy               # reads wrangler.jsonc
```

`rusty` also installs the target and `worker-build` itself when they are missing; installing them once per machine keeps that out of every build. On another platform, [compile the command](/docs/getting-started#install-the-cli) instead of downloading it.

An app made by a `-dev` command names a `rev`, which has no download: use `cargo install --locked --git https://github.com/jaequery/rusty --rev <commit> rusty-cli`.

Fredrin hosting also prepares what the Worker uses. On your own Cloudflare account that is up to you: give wrangler credentials (`CLOUDFLARE_API_TOKEN`), create the D1 database and R2 bucket that `wrangler.jsonc` binds and add the `database_id`, run `npx wrangler@4.176.0 d1 migrations apply DB --remote` before each deploy that has new `migrations/`, and set `RUSTY_SECRET` once with `npx wrangler@4.176.0 secret put RUSTY_SECRET` if the app has forms or sessions.

Keep committing `deploy/` in such a project too: its pre-commit hook and workflow expect it, and the build on the host just overwrites it.

**Keep the `Dockerfile` until a deploy without it has worked.** It builds the native server, not the Worker, and a host may be using it today. Delete it only after the app is live from one of the two ways above.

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

## Upgrading an app

The app names its version of Rusty in `Cargo.toml` and `Cargo.lock`; the command must be the same version. Commit first, so that `git diff` shows what each step changed.

1.
   **Point `Cargo.toml` at the release.** Replace what `rusty` (also under `[dev-dependencies]`) and `rusty-build` have now (`path = "..."`, a crates.io `version = "..."` or bare `"0.1.0"`, a `git` without `tag`, or an older `tag`) and keep the `features`:
```toml
[dependencies]
rusty = { git = "https://github.com/jaequery/rusty", tag = "v0.2.0", features = ["workers", "og"] }

[build-dependencies]
rusty-build = { git = "https://github.com/jaequery/rusty", tag = "v0.2.0" }

[dev-dependencies]
rusty = { git = "https://github.com/jaequery/rusty", tag = "v0.2.0", features = ["test"] }
```
   `rusty` on crates.io is someone else's project.
2.
   **[Install](/docs/getting-started#install-the-cli) the `rusty` command of that version.** `rusty --version` prints it.
3.
   **Update the lockfile:** `cargo update --workspace`.
4.
   **Refresh the template files** (below), if the app was made by an older version.
5.
   **Rebuild and check:** `rusty build --target workers`, `rusty test`, then `rusty doctor`.
6.
   **Commit** everything together (`git add -A`): `Cargo.toml`, `Cargo.lock`, `deploy/` and the template files.

If the versions still differ, `rusty build`, `rusty dev` and `rusty preview` stop with `RUSTY-E179` and print both fixes (`RUSTY-E180` for the crates.io package).

### Apps made with 0.1.0

`rusty` never rewrites the files `rusty new` wrote, so an app from 0.1.0 still has that version's build script, hook and guide, or none. Copy the current ones from a new app with the same name and template:

```sh
fresh=$(mktemp -d)
(cd "$fresh" && rusty new my-app --template minimal)   # your app's name and template
mkdir -p scripts .githooks .github/workflows
cp "$fresh/my-app/scripts/hosting-build.mjs" scripts/
cp "$fresh/my-app/.githooks/pre-commit" .githooks/
cp "$fresh/my-app/.github/workflows/deploy-bundle.yml" .github/workflows/
cp "$fresh/my-app/AGENTS.md" "$fresh/my-app/FREDRIN.md" .
git config core.hooksPath .githooks
```

Then compare these with the new app's and change them by hand, because yours may hold your own edits:

- `package.json`: `"build": "node scripts/hosting-build.mjs"` under `scripts`. No `package.json` yet: copy it and `package-lock.json`.
- `wrangler.jsonc`: `main` is `dist/worker/index.js`, `assets.directory` is `dist/assets`, and there is no `build` section. `rusty build --target workers` writes the file when it is missing, else names what is left to change.
- `.gitignore`: ignores `/dist`, and does not ignore `deploy/`.
- `Dockerfile` and `.dockerignore`: they pin the Tailwind and esbuild versions of the `rusty` that wrote them.

`rusty doctor --hosting fredrin` checks the result.

[← Previous

Static generation](/docs/static-export)
[Next →

Agent tooling](/docs/agent-tooling)

On this page

- [Cloudflare Workers](#cloudflare-workers)
- [Fredrin hosting](#fredrin-hosting)
- [Building on a host with Rust](#building-on-a-host-with-rust)
- [Native server and Docker](#native-server-and-docker)
- [Static files](#static-files)
- [Upgrading an app](#upgrading-an-app)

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
