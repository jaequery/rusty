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

Docs · Start

# Getting started

Rusty is a Next.js-style web framework written in Rust. Pages are Rust functions that return `view!` markup, rendered to HTML on the server. Routes come from the files in `app/`. You install two things: the `rusty` crate (added for you by `rusty new`) and the `rusty` CLI.

## Requirements

- Stable Rust from [rustup.rs](https://rustup.rs).
- Nothing else for the native server. Tailwind v4 is downloaded, checksum-verified and cached by the CLI on first use.
- For Cloudflare Workers and Fredrin hosting: `rusty` installs the `wasm32-unknown-unknown` target and `worker-build` when they are missing; `npm run build` and previews need Node.js 22+ (see [Deploying](/docs/deploying)).

## Install the CLI

**Linux x64: download it.** Every [release](https://github.com/jaequery/rusty/releases) from v0.2.0 on has the `rusty` command as one static file, `rusty-linux-x64`, that runs on any distribution, and its SHA-256 in `rusty-linux-x64.sha256`:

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

In a checkout of this repository, `cargo install --locked --path crates/rusty-cli` installs that revision. Both put `rusty` in `~/.cargo/bin`. If you have it there and in `~/.local/bin`, `PATH` decides which one runs: remove the compiled one with `cargo uninstall rusty-cli`.

A new project gets Rusty from `https://github.com/jaequery/rusty`, at the version of the `rusty` command that created it: the tag of a release (`tag = "v0.2.0"`), or the commit of a `-dev` version (`rusty --version` prints it; the commit must be on GitHub). Rusty is not on crates.io, where `rusty` is someone else's project. Set one of these before `rusty new` to choose another source:

- `RUSTY_PATH=/path/to/checkout`: a local checkout, by path. Use it when you work on Rusty itself; the project then builds only on machines with that checkout.
- `RUSTY_GIT=<url>`: a fork, at the same tag or commit.

The command and the app must be exactly the same version. `rusty build`, `rusty dev` and `rusty preview` compare them before building and stop with `RUSTY-E179` when they differ; the error prints both fixes (install the matching command, or move the app). To move an app, see [Upgrading an app](/docs/deploying#upgrading-an-app).

## Create and run an app

```sh
rusty new my-app
cd my-app
rusty dev                                 # http://localhost:3000
```

A new app comes with its Cloudflare Worker prebuilt in `deploy/`, so its first push deploys on [Fredrin hosting](/docs/deploying#fredrin-hosting).

The first build compiles dependencies (one to two minutes on 4 CPUs, see [Benchmarks](/docs/benchmarks#build-cost)). After that, saving a file reloads the browser. An edit that only changes `view!` markup (text, classes, static elements) is hot-patched into the running app in a few milliseconds, with no build. Any other edit rebuilds in one to three seconds. `rusty dev` prints how long each step took:

```
rusty dev: Edited app/page.rs → hot-patched 1 template in 61 ms (classify 55 · patch 3 · first byte 2 ms)
rusty dev: Edited app/page.rs → reloaded in 1830 ms (classify 52 · build 1700 · restart 40 · first byte 4 ms)
```

Markup edits inside `src/islands.rs` always rebuild, because islands are also compiled to WebAssembly. `rusty doctor` checks the settings that keep rebuilds fast: the dev profile `rusty new` writes, the linker (`rusty dev` links through `mold -run` when mold is installed) and Cranelift (nightly only, so never used). `/` is a plain Hello World page: edit `app/page.rs` and save to make it yours.

## Your first page

Create `app/blog/[slug]/page.rs`:

```rust
use rusty::prelude::*;

pub async fn page(req: &Request) -> View {
    let slug = req.param("slug").unwrap_or_default();
    view! { <h1 class="text-4xl">{slug}</h1> }
}
```

`rusty dev` prints `Added app/blog/[slug]/page.rs → reloaded`, and `/blog/hello` renders `<h1>hello</h1>`. Check it from a terminal the way an agent would:

```sh
curl -s localhost:3000/blog/hello
curl -s localhost:3000/blog/hello -H 'Accept: text/markdown'
```

## What is in a project

```
app/                      routes (one folder per URL segment)
  layout.rs               root layout: <html>, <head>, <body>; wraps every page
  page.rs                 GET /
  globals.css             Tailwind v4 input (@import "tailwindcss" + @theme tokens)
  api/hello/route.rs      GET /api/hello (JSON)
src/lib.rs                the app: declares modules and includes the route table
src/main.rs               native entry point (`rusty::run(<crate>::app())`)
public/                   static files served at / (public/favicon.svg → /favicon.svg)
build.rs                  generates the route table from app/ on every build
AGENTS.md                 the contract for coding agents: conventions, commands, error index
```

Shared code (components, data access) goes in `src/` modules declared in `src/lib.rs`, imported from pages with `use crate::module::Item;`.

## Commands

| Command | What it does |
| --- | --- |
| `rusty new <name> [--template minimal\|blog\|api-sqlite]` | create a project, with a prebuilt Worker |
| `rusty doctor --hosting fredrin` | check the rules of Fredrin hosting |
| `rusty dev [--port 3000] [--json]` | dev server with live reload, hot-patched `view!` markup and an error overlay |
| `rusty build [--json]` | minified CSS plus a release binary |
| `rusty docker [--json]` | print the `docker build` / `docker run` commands for the project's Dockerfile |
| `rusty start [--port 3000]` | run the release build |
| `rusty routes [--json]` | the route table |
| `rusty doctor [--json]` | read-only health check; exit 0 or 1 |
| `rusty --version` | the command's version and commit |
| `rusty capture <url>` | save a site's look as a design reference |
| `rusty build --target workers` | a Cloudflare Worker in `deploy/` (commit it; `npm run build` deploys it without Rust), plus `wrangler.jsonc` |
| `rusty preview --target workers` | the Worker under `wrangler dev`, with a local D1 database |
| `rusty db migrate` | apply `migrations/*.sql` to the native SQLite database |

Next: [Routing](/docs/routing).

[Next →

Routing](/docs/routing)

On this page

- [Requirements](#requirements)
- [Install the CLI](#install-the-cli)
- [Create and run an app](#create-and-run-an-app)
- [Your first page](#your-first-page)
- [What is in a project](#what-is-in-a-project)
- [Commands](#commands)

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
