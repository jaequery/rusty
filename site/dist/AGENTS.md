# AGENTS.md: Rusty's site

This is Rusty's own public site (home, docs, templates gallery, changelog), built with Rusty and served by
it. It is a member of the Rusty workspace (`rusty-site`) and depends on the framework by path, so it always
runs the framework in this checkout. The conventions for any Rusty app (routing, `view!`, metadata,
streaming, `rusty::db`, error codes) are in the docs it serves: `content/docs/*.md`, or `/docs` while it
runs.

## Commands

Build the CLI once from the repo root (`cargo build -p rusty-cli`), then, in `site/`:

| Command | What it does |
|---|---|
| `../target/debug/rusty dev` | the site on http://localhost:3000 with live reload |
| `../target/debug/rusty routes` | its route table |
| `../target/debug/rusty build --target workers` | the Cloudflare Worker in `.rusty/workers/`, plus `wrangler.jsonc` |
| `../target/debug/rusty preview --target workers` | the Worker under `wrangler dev` on :8787 |
| `../scripts/export-site.sh` | the static export in `dist/` that Fredrin hosting serves; commit it after any change |

## Layout

```
app/layout.rs              <html>, header, footer, default metadata
app/page.rs                /           marketing page (src/home.rs); its diagram is this site's own route table
app/docs/layout.rs         /docs/**    docs sidebar
app/docs/page.rs           /docs       docs index
app/docs/[slug]/page.rs    /docs/:slug one doc from content/docs/<slug>.md
app/templates/page.rs      /templates  templates gallery (src/content.rs, TEMPLATES)
app/changelog/page.rs      /changelog  content/changelog.md
app/not_found.rs           404
app/llms.txt               appended to the generated /llms.txt: one line per doc
content/docs/*.md          the docs, embedded with include_str! and rendered with pulldown-cmark
content/changelog.md       the changelog
src/content.rs             DOCS (slug, section, title, description), TEMPLATES, Markdown → HTML
src/seo.rs                 per-page title, description, canonical, Open Graph and Twitter tags
public/og/*.jpg            static Open Graph images (1200×630)
examples/export.rs         static export: renders every page through app() into dist/ (run by scripts/export-site.sh)
dist/                      the committed export, copied to the repo root's dist/ by `npm run build` and served
build.rs                   route table, plus the error table for /docs/error-index from rusty_build::errors
```

## Adding a doc

1. Write `content/docs/<slug>.md`, starting with `# Title`. `##` headings get ids and appear under "On this
   page".
2. Add a `doc!(...)` line to `DOCS` in `src/content.rs` (its place in the list is its place in the sidebar).
3. Add a line to `app/llms.txt`.

`rusty dev` watches `app/`, `src/` and `public/`, not `content/`: after editing a Markdown file, save any
file under `src/` (or restart) to rebuild. Docs for features still being built say so at the top; update
them when the feature lands.

## Rules

- Markdown goes through `raw()` only because it is our own committed content. Never render request data with
  `raw()`.
- No client JavaScript. Every page works with scripts off.
- Every page exports `metadata()` built with `crate::seo::page_metadata` so it has Open Graph tags.
- The site must keep compiling for `wasm32-unknown-unknown`: no tokio, no files, no threads in `src/`.
