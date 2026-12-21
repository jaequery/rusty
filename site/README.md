# Rusty's site

Rusty's public site, built with Rusty: the home page, the docs (Markdown in `content/`), the templates
gallery and the changelog. See [AGENTS.md](AGENTS.md) for how it is put together.

```sh
cargo build -p rusty-cli            # from the repo root, once
cd site && ../target/debug/rusty dev
```

## Deploying (Fredrin hosting)

Fredrin hosts this repository as `rust-next` on Cloudflare Workers. Its builder runs JavaScript pipelines
only (it cannot run cargo), so the site is exported to static files ahead of time and the export is
committed:

```sh
scripts/export-site.sh           # from the repo root: rusty build --static → site/dist/ (commit it)
npm run build                    # what the host runs: copies site/dist/ to dist/
npx wrangler dev                 # serves dist/ like the host does, on http://127.0.0.1:8787
```

`scripts/export-site.sh` runs `rusty build --static --out dist` here: every page (each doc from
`generate_static_params` in `app/docs/[slug]/page.rs`) with its Markdown twin (`docs/routing.md`),
`/llms.txt`, `404.html`, `public/`, the CSS, `/_rusty/nav.js` and `AGENTS.md`. The root `package.json` and
`wrangler.jsonc` serve only `dist/` (no Worker script), so none of the repository's source is served.
**Re-run `scripts/export-site.sh` and commit `site/dist/` whenever the site, its docs or the framework's
error index change**, or the hosted site goes stale.

A static host cannot negotiate content, so `Accept: text/markdown` answers HTML there; agents read the
Markdown twins instead (`/docs/routing.md`). The full Rusty runtime still serves Markdown under `rusty dev`
and the Worker build below.

### As a Rusty Worker

The site also builds and runs as a Cloudflare Worker with the full runtime:

```sh
cd site
../target/debug/rusty build --target workers      # .rusty/workers/build/index.js + index_bg.wasm (~860 KiB), assets
../target/debug/rusty preview --target workers    # wrangler dev on http://127.0.0.1:8787
```

`site/wrangler.jsonc` is the standard shape `rusty build --target workers` writes. Hosting it this way
needs a builder with stable Rust, the `wasm32-unknown-unknown` target, `worker-build` 0.9.0 and the
`rusty` CLI, which Fredrin hosting does not provide today.
