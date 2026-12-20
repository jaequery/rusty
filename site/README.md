# Rusty's site

Rusty's public site, built with Rusty: the home page, the docs (Markdown in `content/`), the templates
gallery and the changelog. See [AGENTS.md](AGENTS.md) for how it is put together.

```sh
cargo build -p rusty-cli            # from the repo root, once
cd site && ../target/debug/rusty dev
```

## Deploying (Fredrin hosting, Cloudflare Workers)

The site builds and runs as a Cloudflare Worker:

```sh
cd site
../target/debug/rusty build --target workers      # .rusty/workers/build/index.js + index_bg.wasm (~860 KiB), assets
../target/debug/rusty preview --target workers    # wrangler dev on http://127.0.0.1:8787
```

Under `rusty preview` every page, `/llms.txt`, Markdown responses, Open Graph images, fonts and the CSS
answer 200, the same as under `rusty dev`. `wrangler.jsonc` (committed) is the standard shape
`rusty build --target workers` writes: `main` `.rusty/workers/build/index.js`, `build.command`
`rusty build --target workers`, `assets.directory` `.rusty/workers/assets`, and D1 bound as `DB` (unused
by the site; Fredrin binds it at deploy).

### Status: not live yet (blocked on a person's step)

The site is not on Fredrin hosting yet, for these exact reasons (checked 2026-12-20):

1. **The hosted app does not exist and cannot be created by a ticket Worker.** `GET
   /api/v1/projects/rust-next/hosting` returns `hosted: false`, `app: null`, `deploys: []`. The Fredrin API
   exposes no route to create the hosted app, start a deploy or run a dry build (only read, domains,
   variables, S3 settings and logs). Creating hosting and deploying are taps in the Hosting app.
2. **The builder's support for this project shape is unconfirmed.** Fredrin hosting documents JavaScript
   pipelines only (Next.js via OpenNext, SvelteKit, Astro, Nuxt, React Router). This site needs a builder
   that, from the `site/` directory, runs `rusty build --target workers`, which requires stable Rust with
   the `wasm32-unknown-unknown` target, `worker-build` 0.9.0 (`cargo install worker-build --version 0.9.0
   --locked`) and the `rusty` CLI (`cargo install --path crates/rusty-cli`). The Workers spike (RUST-0G0ZCP)
   reached the same conclusion for any Rusty app.
3. **The app lives in a subdirectory.** `wrangler.jsonc` is in `site/`, not at the repository root, so the
   hosted app must be pointed at `site/` as its root directory.

To finish: in the Hosting app, create the app for this project with `site/` as its root and deploy. If the
builder cannot run Rust, the fallback is a build that ships the prebuilt `site/.rusty/workers/` output,
which is a decision for the hosting side.
