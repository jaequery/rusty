[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

Changelog

Newest first. Error codes are stable across releases: a code never changes its meaning.

# Changelog

## Unreleased: v0.2

The first version of Rusty, built in the open.

### Framework

- **Pages, layouts and file routing.** `app/**/page.rs`, nested `layout.rs`, `[slug]` and `[...rest]` segments, `(group)` folders, `not_found.rs` and `error.rs` in any folder. The build checks every signature and reports stable `RUSTY-E0xx` codes.
- **`view!` and `#[component]`.** JSX-like markup compiled to Rust, escaped by default, with `raw()` as the one escape hatch. Macro errors point at your tokens with `RUSTY-V0xx` codes.
- **Forms and Server Actions.** `page.rs` exports `action` and `#[action]` fns that answer `POST`s to the page: `req.form::<T>()` and `req.multipart()` (uploads, size limits), field errors re-rendered with `422`, `303` redirects, cross-site posts refused by a signed per-visitor token plus `Origin`/`Sec-Fetch-Site` checks, and no-reload submits with JavaScript on.
- **Typed links.** A generated `routes` module (`routes::blog::slug(&post.slug)`) and `href!("/blog/[slug]", slug = s)` check every internal link against `app/` at compile time (`RUSTY-E130`/`E131` with the nearest route), percent-encode values, and give pages a typed params struct (`page(params: SlugParams)`); `rusty doctor` warns about string links that match no route. See [Routing](/docs/routing#typed-links).
- **Internationalization.** `[i18n]` in `rusty.toml` serves every page under `/{locale}/…`, detects the locale (path, `rusty-locale` cookie, `Accept-Language`), checks `t!("home.title", name = user)` against every `messages/{locale}.toml` at compile time (unknown keys, missing locales, placeholders, plural forms), keeps the locale in typed links and adds `<html lang>`, `hreflang` and `og:locale`; the page cache keeps one copy per locale. See [Internationalization](/docs/i18n).
- **API routes.** `app/api/**/route.rs` exports `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD` and `OPTIONS`; anything `IntoResponse` can be returned.
- **Metadata.** `metadata()` in pages and layouts, merged through the layout chain: titles and templates, descriptions, canonical URLs, Open Graph and Twitter cards, icons.
- **Streaming SSR.** `<Suspense>` sends the shell first and each section when it is ready, in order without JavaScript and out of order with it. Bots and Markdown requests get the whole page.
- **Cloudflare Workers.** `rusty build --target workers` compiles the same app to WebAssembly with workers-rs; `rusty preview --target workers` runs it under `wrangler dev` with a local D1 database.
- **Fredrin hosting out of the box.** A new app comes with a prebuilt Worker and a pre-commit hook that keeps it in sync, so it deploys on its first push. `rusty doctor --hosting fredrin` checks every hosting rule, `rusty::files` stores uploads (R2 on Workers), `rusty::rate_limit` checks Workers rate limits, and builds over a size limit fail with `RUSTY-E109`. See [Deploying](/docs/deploying#fredrin-hosting).
- **Caching (ISR).** `pub const REVALIDATE` in `page.rs` serves a stored copy and refreshes it in the background (`x-rusty-cache: HIT|MISS|STALE|BYPASS`), natively and on Workers; `revalidate_path`/`revalidate_tag` and a data cache. See [Caching](/docs/caching).
- **Cookies and sessions.** `req.cookie`/`req.set_cookie` with secure defaults from pages and handlers, signed and encrypted cookies keyed by `RUSTY_SECRET` (with rotation), `rusty::session` in an encrypted cookie or the `rusty_sessions` table (SQLite natively, D1 on Workers), and Argon2id password hashing. See [Cookies and sessions](/docs/cookies-and-sessions).
- **Middleware.** `app/middleware.rs` runs before routes for the paths in its `MATCHER`: continue (adding headers or cookies), redirect, rewrite or respond, before the page cache, natively and on Workers. See [Middleware](/docs/middleware).
- **Client navigation.** Same-site links and GET forms swap the page in place, SPA-style, with prefetch on hover, shared layouts and their islands kept, `<head>` synced and back/forward restored. Off with `data-rusty-reload` or `App::spa(false)`. See [Navigation](/docs/navigation).
- **JS islands and npm packages.** `rusty add <pkg>` installs browser packages with npm, pnpm or bun; every `js/<name>.ts` is bundled by a pinned, checksum-verified esbuild and mounted with `<JsIsland module="name" props={..}>` when it scrolls into view. Pages without one get no JS island code. See [JS islands](/docs/js-islands).
- **Islands, React-style.** `#[island]` components render on the server and hydrate from WebAssembly; inside them, components re-render when their state changes, with `use_state`, `use_effect`, `use_memo`, `use_ref`, `use_reducer`, batched updates, keyed lists (`key=`) and a DOM patch that keeps focus and the caret. See [Islands](/docs/islands).
- **Static generation.** A dynamic `page.rs` lists its params with `generate_static_params()`; `rusty build` prerenders cached pages so first requests are `HIT`s, and `rusty build --static` writes the whole app (pages, Markdown twins, `404.html`, assets) as plain files for any static host, refusing routes that need a server with a list of them. See [Static generation](/docs/static-export).
- **Images.** `<Image src alt width height sizes priority>` renders responsive, lazy images with a blurred preview and no layout shift. `/_rusty/image` resizes `public/` files (and allowlisted remote ones) to a fixed set of widths as AVIF, WebP or JPEG from `Accept`, with byte, pixel and concurrency limits. `rusty build` writes the copies ahead of time, so static exports and Workers serve plain files. An `opengraph_image.rs` draws a route's link preview from `view!` SVG as a PNG, and the pages below it get `og:image`. See [Images](/docs/images). New apps leave the features `og` and `images` off, so they do not compile them.
- **`rusty::db`.** One async SQL API over SQLite natively and D1 on Workers, with `rusty db migrate` and plain SQL migrations recorded in `d1_migrations`.

### Tooling

- **`rusty new`, `rusty dev`, `rusty build`, `rusty start`.** Live reload, an in-browser error overlay and a C2 welcome page drawn from the real route table.
- **A faster dev loop.** Markup-only `view!` edits (text, classes, static elements) are hot-patched into the running app with no `cargo build`. Every reload prints its timing (classify, build or patch, restart, first byte; `timing` in `--json`). New projects get a lean dev profile, `rusty dev` links through `mold -run` when mold is installed, and `rusty doctor` reports all three. See [Benchmarks](/docs/benchmarks#dev-loop).
- **Lighter builds.** New apps leave the image features off, so their first build took 79 s instead of 361 s and their Worker is a quarter of the size on the [benchmark machine](/docs/benchmarks#build-cost). Code edits skip islands and bundles they do not touch, unchanged builds compile nothing, and `rusty preview` makes a quick build of its own.
- **One version for the app and the command.** `rusty new` pins Rusty by git tag (or commit, for a `-dev` version), and `rusty build`, `rusty dev` and `rusty preview` refuse an app of another version (`RUSTY-E179`) instead of building it without its JavaScript or images. See [Getting started](/docs/getting-started#install-the-cli).
- **A prebuilt command.** Each release has `rusty` for Linux x64 as one static file with its SHA-256, published only after it built two new apps from a clean clone. The docs cover [installing it](/docs/getting-started#install-the-cli), [building on a host with Rust](/docs/deploying#building-on-a-host-with-rust) and [upgrading an app](/docs/deploying#upgrading-an-app).
- **Tailwind v4.** The official standalone CLI, pinned and checksum-verified, run by `rusty dev` and `rusty build`.
- **Agent tooling.** `AGENTS.md` in every project, `/llms.txt`, `/_rusty/routes.json`, Markdown responses for `Accept: text/markdown`, `rusty routes --json`, `rusty doctor --json` and NDJSON diagnostics from `rusty dev --json`.
- **`rusty capture <url>`.** Saves a site's look (screenshots, layout outline, design tokens, a Tailwind `@theme`) as a reference to rebuild its style, without copying its content.

### This site

- Rusty's own site, built with Rusty: the home page, these docs (Markdown in `site/content/`), the templates gallery and this changelog.

### In progress for v1

- The `blog` and `api-sqlite` starter templates, polished starter components and a Docker image. See [Templates](/templates).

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
