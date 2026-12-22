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

## Install

**Linux x64: download it.** Every [release](https://github.com/jaequery/rusty/releases) from v0.2.0 on has the
`rusty` command as one static file, `rusty-linux-x64`, that runs on any distribution, and its SHA-256 in
`rusty-linux-x64.sha256`:

```sh
version=v0.2.0
curl -fLO "https://github.com/jaequery/rusty/releases/download/$version/rusty-linux-x64"
curl -fLO "https://github.com/jaequery/rusty/releases/download/$version/rusty-linux-x64.sha256"
sha256sum -c rusty-linux-x64.sha256 && install -D -m 755 rusty-linux-x64 ~/.local/bin/rusty
export PATH="$HOME/.local/bin:$PATH"                   # also in your shell's profile
rusty --version
```

**Anywhere else: compile it.** On macOS, Windows and arm64 this is the only way (about five minutes):

```sh
cargo install --locked --git https://github.com/jaequery/rusty --tag v0.2.0 rusty-cli
```

In a checkout of this repository, `cargo install --locked --path crates/rusty-cli` installs that revision.
Both put `rusty` in `~/.cargo/bin`. If you have it there and in `~/.local/bin`, `PATH` decides which one runs:
remove the compiled one with `cargo uninstall rusty-cli`.

## Quick start

Requires stable Rust ([rustup.rs](https://rustup.rs)) and the `rusty` command ([Install](#install)); for
islands also the WASM target: `rustup target add wasm32-unknown-unknown`.

```sh
rusty new my-app
cd my-app
rusty dev                                 # http://localhost:3000
```

A new app comes with the Worker that Fredrin hosting deploys (`deploy/`) prebuilt, so its first push goes
live. The first build compiles dependencies (one to two minutes on 4 CPUs; `next dev` starts in about 10 seconds).
After that, a markup edit shows in well under a second and a code edit in one to two, measured in
[`bench/`](bench/README.md). `/` is a Hello World page: edit `app/page.rs` to make it yours. Add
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

## Deploy

An app runs on Cloudflare Workers, as a [native server or container](site/content/docs/deploying.md#native-server-and-docker),
or as [static files](site/content/docs/static-export.md). For Workers there are two ways to build, with the same
command. Which one applies depends only on whether the host has Rust:

| | The host has no Rust | The host compiles the app |
|---|---|---|
| Example | Fredrin hosting | your own CI or build server |
| You commit | the sources and `deploy/`, the Worker built from them | the sources |
| The host runs | `npm run build`: checks `deploy/` and copies it to `dist/` | `rusty build --target workers`: compiles, then writes `deploy/` and `dist/` |

**Without Rust on the host**, a new app deploys on its first push. After a change, `rusty build --target workers`
refreshes `deploy/`; the pre-commit hook of the project runs it for you.

**A host that compiles** needs Rust and a C linker (`gcc`), the wasm32 target, `worker-build` 0.9.0 and Node.js 22+,
and the `rusty` command of exactly the app's version. On Linux x64, in a clone of the app:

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

An app made by a `-dev` command names a `rev`, which has no download: use `cargo install --locked --git
https://github.com/jaequery/rusty --rev <commit> rusty-cli`.

Fredrin hosting also prepares what the Worker uses. On your own Cloudflare account that is up to you: give wrangler
credentials (`CLOUDFLARE_API_TOKEN`), create the D1 database and R2 bucket that `wrangler.jsonc` binds and add the
`database_id`, run `npx wrangler@4.176.0 d1 migrations apply DB --remote` before each deploy that has new
`migrations/`, and set `RUSTY_SECRET` once with `npx wrangler@4.176.0 secret put RUSTY_SECRET` if the app has forms or
sessions.

Keep committing `deploy/` in such a project too: its pre-commit hook and workflow expect it, and the build on the
host just overwrites it.

**Keep the `Dockerfile` until a deploy without it has worked.** It builds the native server, not the Worker, and a
host may be using it today. Delete it only after the app is live from one of the two ways above.

## Upgrade an existing app

The app names its version of Rusty in `Cargo.toml` and `Cargo.lock`; the command must be the same version. Commit
first, so that `git diff` shows what each step changed.

1. **Point `Cargo.toml` at the release.** Replace what `rusty` (also under `[dev-dependencies]`) and `rusty-build`
   have now (`path = "..."`, a crates.io `version = "..."` or bare `"0.1.0"`, a `git` without `tag`, or an older
   `tag`) and keep the `features`:

   ```toml
   [dependencies]
   rusty = { git = "https://github.com/jaequery/rusty", tag = "v0.2.0", features = ["workers", "og"] }

   [build-dependencies]
   rusty-build = { git = "https://github.com/jaequery/rusty", tag = "v0.2.0" }

   [dev-dependencies]
   rusty = { git = "https://github.com/jaequery/rusty", tag = "v0.2.0", features = ["test"] }
   ```

   `rusty` on crates.io is someone else's project.
2. **[Install](#install) the `rusty` command of that version.** `rusty --version` prints it.
3. **Update the lockfile:** `cargo update --workspace`.
4. **Refresh the template files** (below), if the app was made by an older version.
5. **Rebuild and check:** `rusty build --target workers`, `rusty test`, then `rusty doctor`.
6. **Commit** everything together (`git add -A`): `Cargo.toml`, `Cargo.lock`, `deploy/` and the template files.

If the versions still differ, `rusty build`, `rusty dev` and `rusty preview` stop with `RUSTY-E179` and print both
fixes (`RUSTY-E180` for the crates.io package).

### Apps made with 0.1.0

`rusty` never rewrites the files `rusty new` wrote, so an app from 0.1.0 still has that version's build script,
hook and guide, or none. Copy the current ones from a new app with the same name and template:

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

- `package.json`: `"build": "node scripts/hosting-build.mjs"` under `scripts`. No `package.json` yet: copy it and
  `package-lock.json`.
- `wrangler.jsonc`: `main` is `dist/worker/index.js`, `assets.directory` is `dist/assets`, and there is no `build`
  section. `rusty build --target workers` writes the file when it is missing, else
  names what is left to change.
- `.gitignore`: ignores `/dist`, and does not ignore `deploy/`.
- `Dockerfile` and `.dockerignore`: they pin the Tailwind and esbuild versions of the `rusty` that wrote them.

`rusty doctor --hosting fredrin` checks the result.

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
