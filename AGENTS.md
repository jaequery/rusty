# AGENTS.md: working on Rusty

Rusty is a Next.js-style web framework written in Rust and built primarily for AI coding agents. Pages are
Rust functions returning `view!` markup, rendered on the server. Routes come from files in `app/`. Users
install the `rusty` crate plus the `rusty` CLI.

This file covers working **on the framework**. The conventions for apps built **with** Rusty are in
`crates/rusty-cli/templates/minimal/AGENTS.md`, which `rusty new` copies into every project. When you
change framework behaviour, update that file too.

## Layout

```
crates/
  rusty/            runtime: View, escaping, Request/Response, App router, Manifest, error pages
    src/markdown.rs HTML → Markdown for `Accept: text/markdown`
    src/hot.rs      dev-only template table for hot-patched `view!` markup, `POST /_rusty/dev/templates`
    src/native.rs   tokio + hyper server behind the `native` feature (default on; non-wasm32 only)
    src/workers.rs  Cloudflare Workers adapter behind the `workers` feature (wasm32 only)
    src/reactive.rs signals, memos, effects (thread-local arena, owners)
    src/island.rs   island rendering, markers, loader script, `TestIsland`; browser runtime (`hydrate`)
    src/fiber.rs    React-style components in islands: fibers, hooks, batched re-renders, effects
    src/reconcile.rs  morphs the live DOM to a fresh render (keyed lists, form properties); `Dom` trait
    src/js.rs       JS islands: `JsIsland` (`<rusty-js>`), `JsModule`, the JS loader, `Scripts` (which loaders a page gets)
    src/nav.rs      client navigation: layout boundary markers, script injection, `/_rusty/nav.js`
    src/nav.js      the client navigation runtime (plain JS, served comment-stripped)
    src/db.rs       `rusty::db` behind the `db` feature: rusqlite natively, D1 (`env.DB`) on wasm32
    src/href.rs     `Href` (typed links: encoding, AttrValue/IntoView, `.locale()`), `FromRequest` (page args)
    src/i18n.rs     `I18n` (locales from rusty.toml), prefix split/localize, detection (path → `rusty-locale`
                    cookie → Accept-Language → default), the current-locale scope, plural rules, hreflang tags
    src/form.rs     forms: urlencoded/multipart parsing, body/file limits, `ActionResult`, `ActionData`,
                    `FieldErrors`, view helpers (`value`, `invalid`, `field_error`)
    src/csrf.rs     Server Action CSRF: Origin/Sec-Fetch-Site checks, signed `__Host-rusty-csrf` token,
                    token injection into same-origin POST forms of every HTML response
    src/files.rs    `rusty::files::{put,get,delete}`: R2 (`FILES`) on Workers, `.rusty/files` natively; key rules
    src/rate_limit.rs `rusty::rate_limit::{allow,per_visitor}` over Workers `ratelimits` bindings (native: allowed)
    src/config.rs   `config_var` (env natively, Worker vars/secrets) and size values
    src/cookie.rs   `Cookie` builder (secure defaults, validation), `Cookie` header parsing
    src/secret.rs   `RUSTY_SECRET` → `Keys`: HMAC-SHA256 signing, XChaCha20-Poly1305 encryption, rotation
    src/session.rs  `rusty::session`: `Session`, cookie store, `SessionStore` trait, `DbStore` (`rusty_sessions`)
    src/auth.rs     `rusty::auth::{hash_password, verify_password}` (Argon2id) behind the `auth` feature
    src/middleware.rs `Next`, `IntoNext`, `Middleware` (MATCHER), rewrite target checks
    src/test/       `rusty::test` behind the `test` feature (native only): `TestApp` client (cookie jar, CSRF via
                    `csrf::test_token`, redirects), `TestResponse` assertions, html.rs (tree + CSS selectors on the
                    markdown tokenizer), snapshot.rs (`assert_snapshot!`, masking, diff); `test::db()` uses
                    `db::testing` (a per-thread in-memory SQLite that `rusty::db::db()` returns)
    src/cache/      `rusty::cache`: page cache (ISR), revalidate_path/tag, `cached`, `fetch` (feature);
                    memory.rs (LRU), disk.rs (native), edge.rs (Workers: `caches.open("rusty")`,
                    never `caches.default`; tag times in KV, else R2 `FILES`, else the Cache API)
    src/export.rs   `rusty::export` (not wasm32): `prerender` into the page cache, `render`/`export` static files
    src/image/      `rusty::image`: `<Image>` (mod.rs: srcset/sizes, blur, `<picture>` of build copies, the
                    `ImageInfo` table), serve.rs (`/_rusty/image` checks, remote allowlist, cache; Workers:
                    Cloudflare Image Resizing or 307 to the original; OG response + `og_metadata`),
                    codec.rs (feature `images`, native: decode/resize/AVIF/WebP/JPEG/PNG, `probe`, `variants`),
                    og.rs (feature `og`: SVG → PNG with resvg + bundled Inter in crates/rusty/fonts/)
  rusty-macros/     proc macros: view! (lowering in rusty-build/src/view.rs), #[component] (src/component.rs),
                    #[island] (src/island.rs), href! (src/href.rs: reads the route table, RUSTY-E130..E132,
                    `locale =`), t! (src/t.rs: reads rusty.toml + messages/*.toml through rusty-build, RUSTY-E151..E157)
  rusty-build/      build.rs codegen: scans app/, checks signatures with syn, writes rusty_routes.rs
    src/view.rs     the view! parser and lowering (shared by the macro and `rusty dev`), template keys,
                    `diff` (which edits are literal-only)
    src/errors.rs   the error index: every RUSTY-* code with its title and hint
    src/typed.rs    typed routes: the generated `routes` module, `rusty_routes.txt`, RUSTY-E133, the link lint
    src/i18n.rs     `[i18n]` in rusty.toml (RUSTY-E150), messages/<locale>.toml catalogs (E151), app/<locale>/ (E156);
                    shared with rusty-macros (`find_config` walks up, or `RUSTY_I18N_ROOT`)
  rusty-cli/        the `rusty` binary: new, dev (proxy + live reload + overlay), build [--target workers|--static],
                    start, preview (wrangler dev), db migrate|add-sessions, routes, doctor, capture, docker, add, remove,
                    test
    src/hot.rs      `rusty dev` hot patches: source snapshots per build, `plan` (patches or why it rebuilds)
    src/speed.rs    build speed: dev profile check, `mold -run`, Cranelift detection (`rusty doctor`)
    src/release.rs  which Rusty this is (version, baked-in commit), the dependency lines of new apps (`Source`: git tag,
                    git commit or `RUSTY_PATH`), and `check`: the app's resolved version against the CLI's (E179..E181)
    src/diag.rs     coded diagnostics (rustc JSON, build-script errors, CLI errors) for people and --json
    src/capture/    `rusty capture`: CDP client (browser.rs), robots.txt (robots.rs), in-page extract.js
    src/workers.rs  `rusty build --target workers` and `rusty preview`; src/db.rs: `rusty db migrate`
    src/hosting.rs  `rusty doctor --hosting fredrin` (bundle, size, wrangler.jsonc, migrations, runtime, cookies) and
                    `check_size` (`RUSTY-E109`, also run by every Worker build; limits mirrored in hosting-build.mjs)
    src/test.rs     `rusty test [--json]`: `cargo test --no-run` (coded build errors), then `cargo test`; parses
                    libtest output into diagnostics (`RUSTY-E140`, or the code the panic starts with)
    src/docker.rs   `rusty docker [--json]`: prints docker build/run for the generated Dockerfile
    src/esbuild.rs  the pinned esbuild (npm registry tarball, SHA-256 per platform, per-user cache)
    src/js.rs       bundles js/ entries into .rusty/js/ (+ manifest.json), parses esbuild errors (E105)
    src/images.rs   `.rusty/images/`: sizes + blurred previews (dev, manifest.dev.json) and AVIF/WebP/JPEG
                    copies (builds, manifest.json) of public/ images; `RUSTY_IMAGES` for rusty-build (E158)
    src/npm.rs      `rusty add` / `rusty remove`, lockfile-frozen installs; npm, pnpm or bun (E100, E101)
    templates/minimal/   the base starter project (every template starts from it), embedded by build.rs:
                         Hello World page, src/components.rs (starter components), Dockerfile, .dockerignore,
                         the JS island demo (js/chart.ts, /chart, package.json + package-lock.json),
                         githooks/pre-commit and github/workflows/deploy-bundle.yml (written as `.githooks/`,
                         `.github/`), FREDRIN.md, scripts/hosting-build.mjs (`npm run build`: deploy/ → dist/; the other templates
                         overlay their own package.json + package-lock.json without dependencies)
    templates/blog/      overlay: content/posts/*.md, src/posts.rs, src/markdown.rs, /blog/[slug]
    templates/api-sqlite/  overlay: migrations/0001_init.sql, src/items.rs, app/api/items/ CRUD
    templates/i18n/      overlay: rusty.toml (en, fr), messages/*.toml, app/ pages using t!, a language switcher
fixtures/app/       a small Rusty app exercising routing, layouts and handlers (tests/app.rs)
scripts/check-templates.sh   CI: `rusty new` every template, build, `rusty test --json` (its tests/app.rs), serve,
                             GET / = 200 plus per-template checks (i18n: `/` English, `/fr` French, the switcher
                             links, cookie/Accept-Language)
.github/workflows/release.yml   on a tag `v<version>`: the static musl `rusty` + SHA-256, run on Debian 12 and Ubuntu
                             22.04, smoke-tested, then published; without a tag (by hand, or a PR that changes the
                             version or the release files) a dry run. scripts/release-check-tag.sh: the tag is the workspace version;
                             scripts/release-smoke.sh: new, commit, clone, Worker build in a clean container
scripts/export-site.sh       `rusty build --static` of site/ into site/dist/ (committed): what Fredrin hosting serves
bench/              Rusty vs Next.js on the same five pages (bench/rusty: own [workspace]; bench/next: pinned
                    Next.js); bench/run.sh → bench/results/latest.{json,md}, shown on /docs/benchmarks;
                    bench/devloop.mjs (edit → served) and bench/build.mjs (cold and warm builds, memory, disk).
                    Manual only (`bench` workflow is workflow_dispatch); see bench/README.md
package.json, wrangler.jsonc Fredrin hosting for this repo: `npm run build` copies site/dist/ to dist/, served as
                             Workers static assets (the hosting builder runs JS pipelines only, no Rust)
site/               Rusty's own site (home, docs from site/content/*.md, templates, changelog), built with
                    Rusty; a workspace member. When framework behaviour changes, update its docs too.
.claude/skills/verify-app/   how to launch and drive a real Rusty app (also .agents/skills/verify-app/)
```

## How it fits together

1. A user's `build.rs` calls `rusty_build::generate()`. It scans `app/`, reads every `page.rs`,
   `layout.rs`, `route.rs`, `not_found.rs`, `error.rs` and the root `middleware.rs` with `syn` (sync or async, argument count) and
   writes `$OUT_DIR/rusty_routes.rs`: `#[path]` modules for each file, a static `MANIFEST`, and one
   adapter fn per page (layouts applied) or method. A page is a `rusty::Page`: the renderer, plus a
   `metaN` fn merging every `metadata()` in its layout chain, plus its nearest `error.rs`
   (`error_pageK` wrapped in that folder's layouts, `error_sectionK` bare). `error.rs` may sit in any folder.
   `app/middleware.rs` (root only, `RUSTY-E110` elsewhere; `RUSTY-E111` without `pub fn middleware`) becomes
   a `middleware` adapter (`&mut Request -> BoxFuture<Result<Next>>`, via `IntoNext`) passed to
   `App::with_middleware(Middleware::new(..).with_matcher(m::MATCHER))`; `MATCHER` must be a `pub const`
   list of string literals in the route syntax, checked at build time (`RUSTY-E112`).
   It also bakes in the `/llms.txt` index (`rusty_build::llms_txt`, plus `app/llms.txt`) and the route
   table (`rusty_build::routes_json`), so `rusty routes --json` and `/_rusty/routes.json` are identical.
   Typed routes (`crates/rusty-build/src/typed.rs`): the same file ends with `pub mod routes` (one link fn
   per page/API route, `home` for `/`, statics as modules, `[param]` → `impl Display`, `[...rest]` →
   `impl IntoIterator`; a `XParams` struct per dynamic route implementing `rusty::FromRequest`), and
   `generate` writes `$OUT_DIR/rusty_routes.txt` (`page|route <pattern>` per line). The `href!` proc macro
   reads that table while the app compiles (through cargo's `OUT_DIR`, or `RUSTY_ROUTES_TABLE` for crates
   without the build script, e.g. trybuild tests) and reports `RUSTY-E130` (no route, nearest suggested),
   `RUSTY-E131` (missing/unknown param) and `RUSTY-E132`. Page and page-`metadata` arguments are built with
   `rusty::FromRequest::from_request(req)?` (`&Request` or the route's params struct; another route's struct
   is `RUSTY-E133` at build time). `rusty doctor` runs `rusty_build::lint_links` (`RUSTY-E134`, a warning).
2. `rusty::routes!()` includes that file. `app()` returns a `rusty::App`.
3. `App::handle(Request) -> Response` serves the framework files (`/llms.txt`, `/_rusty/*`), then runs the
   middleware when it `applies` (never for `/_rusty/*`; else no matcher or a matching pattern), then
   matches routes. Middleware runs once per request before the page cache: `Redirect`/`Respond` return
   early; `Rewrite` validates the target (`RUSTY-E113`) and changes `req.path`/query before matching (it
   does not run again, so no loops); `Err` → `error.rs`/`not_found.rs`; panic → 500. Headers from
   `Request::set_response_header` (in `RequestState.headers`; checked, `RUSTY-E114`; `vary` merged) and cookies are added by `apply_head` to
   every outcome and are never part of a stored cache entry; a session loaded or cookie set by middleware
   still makes `render_cacheable` refuse to store (BYPASS). `App::handle` (static > `:param` > `*catch_all`), renders pages
   and layouts, calls API handlers, and renders `not_found.rs` / `error.rs`. It catches panics. It is
   runtime-agnostic: no tokio, no hyper, so the Workers adapter gets everything below for free. It injects
   the merged `Metadata` before `</head>` (`crates/rusty/src/metadata.rs`). It also serves `/llms.txt`,
   `/_rusty/routes.json` (only when `RUSTY_DEV=1` or `RUSTY_EXPOSE_ROUTES=1`) and converts page HTML to
   Markdown when `Accept` prefers `text/markdown` (`crates/rusty/src/markdown.rs`; pages always send
   `Vary: Accept`).
   `App::handle_stream(Request) -> StreamResponse` is the streaming variant (`crates/rusty/src/stream.rs`):
   - `<Suspense>`/`suspense()` registers a `'static` future in a request-scoped registry. A thread-local
     is set by the `Scoped` wrapper on every poll. A marker is left in the shell.
   - The shell is sent first and `</body></html>` is held back.
   - Sections run concurrently. Without the `rusty-js=1` cookie they are placed in order (correct with JS
     off; the inline script sets the cookie). With the cookie they go out of order as `<template>` plus a
     `$rs(n)` swap script.
   - Bots, `HEAD` and `Accept: text/markdown` are buffered (`wants_buffered`). `App::handle` always
     buffers.
   - A failed section renders the nearest bare `error.rs` (`RUSTY-E050`).
   - `BodyStream` is a plain `futures` `Stream<Item = Vec<u8>>`, so the Workers adapter can feed it into
     a `ReadableStream`.

   Page cache (`crates/rusty/src/cache/`): a `page.rs` with `pub const REVALIDATE: Option<u64>` and/or
   `pub const DYNAMIC: rusty::cache::Dynamic` (found by `rusty-build`, `RUSTY-E090` if not `pub const`)
   gets `Page::with_cache(Policy)`. `App::respond` then calls `cached_page`:
   - Key: `page:{html|md}:{path}?{query}`. Fresh → `x-rusty-cache: HIT`; past the window → `STALE` plus
     one background `refresh` (`cache::Refresh` de-duplicates) run by the `Background` hook the adapter
     puts on the `Request` (`tokio::spawn` natively, `ctx.wait_until` on Workers, inline under
     `App::handle`); absent → buffered `render_cacheable`, stored, `MISS`.
   - `BYPASS` (not stored): an `Authorization` header (cache not even read), a render that read a request
     header (`Request::header`/`headers` set `RenderNotes::uncacheable` in the render's `Registry`; framework
     code uses `header_untracked`) or `cached(.., Some(0), ..)` data, a failed `<Suspense>` section, non-200
     or `Set-Cookie`.
   - Invalidation is by tag timestamps (µs): an entry is dropped when one of its tags was revalidated at or
     after the render started. Every page entry carries `path:<path>` (what `revalidate_path` bumps) plus
     the tags of `cache::cached` data it read (also noted in the `Registry`).
   - Stores: in-memory LRU (`RUSTY_CACHE_MAX_ENTRIES`/`_BYTES`) in front of a backend: disk under
     `RUSTY_CACHE_DISK` natively, the Cache API (+ `RUSTY_CACHE` KV for tag times when bound) on Workers.
     `RUSTY_CACHE=off` disables it. Backend tag times are re-read at most every 2 s. On Workers, entry keys
     include `RUSTY_BUILD_ID` (a source hash `rusty build --target workers` passes to the compiler).
4. `rusty::run(app())` (feature `native`) serves it with hyper, plus `public/`, `/AGENTS.md` and
   `/_rusty/globals.css`. Streamed pages go out with chunked transfer encoding.
5. `rusty dev` builds with `cargo build --message-format=json`, runs the app on a private port and
   proxies `--port` to it. It injects the reload script into HTML chunk by chunk (streams stay streamed), streams `reload`/`css` events on
   `/_rusty/dev/events`, and serves an error overlay while the build is broken. It passes
   `RUSTY_DEV*` environment variables so pages can show what changed (`rusty::dev_status()`).
   Compiler errors become coded diagnostics (`RUSTY-E070` + file:line, `RUSTY-V0xx` from `view!`,
   routing codes from the build script); `--json` prints them as NDJSON events.
   An edit of server code only (`Change.hot`) reuses the JS bundles and islands of the last build
   (`Status.assets`) unless a source in the islands' cargo dep-info is newer (`islands::unchanged_since`).
   Every cargo call gets `RUSTY_INPUTS` (which of `public/`, `rusty.toml`, `messages/` exist): `rusty-build` then
   does not watch missing files, which cargo would take for changed ones, compiling the app every time.
   Hot patches (`crates/rusty-cli/src/hot.rs`, `crates/rusty/src/hot.rs`):
   - In debug builds `view!` emits its static strings as an array read through
     `__private::template(key, hash, &[..])`. The key is the canonical file plus the line and 0-based
     column where the invocation ends (`Span::call_site().end()`, the same position `proc_macro2` gives
     the CLI). Release builds get the plain code under `cfg(not(debug_assertions))`.
   - Before each cargo build `rusty dev` snapshots `app/**.rs` and `src/**.rs` (not islands). An edit
     batch made only of such files goes through `rusty_build::view::diff`. Tokens outside `view!` must
     be identical, and each changed call must lower to the same code (statics as indices). The result
     is posted with `RUSTY_DEV_TOKEN` and the CLI version.
   - The app applies a patch only to defaults with the named hash (else `RUSTY-E115`, logged once).
     It then bumps an epoch that drops older page-cache entries and updates `dev_status()`.
   - Every other change rebuilds, and the reason is printed (`hot_skipped`). Each reload reports
     `timing` (classify/build/patch/restart/first byte).
6. `rusty doctor [--json]` (read-only: toolchain, Tailwind checksum, layout, `rusty_build::scan` for
   conflicts, `cargo check`) and `rusty routes [--json]` reuse the same scan and diagnostics.
7. Islands: `#[island]` components live in the app's `src/islands.rs`. The same source is compiled
   twice. Inside an island, components behave like React components (`crates/rusty/src/fiber.rs`):
   - Every island root and every `#[component]` rendered inside one is a *fiber*: hook slots by call
     order (`use_state`, `use_effect`, `use_memo`, `use_ref`, `use_reducer`; `signal`/`memo`/`effect`
     are hooks while a fiber renders), child fibers matched by component type + `key` or position, the
     render's `on:` handlers, and a reactive subscriber (signals read while rendering re-render it).
   - Setters mark the fiber dirty and schedule one flush (a microtask in the browser): dirty fibers
     re-render parents first, each result goes to the root's `Host`, then queued effects run (children
     first). A `#[component]` whose props all clone keeps a re-render thunk (per-prop autoref probe in
     the macro); otherwise its nearest ancestor re-renders. Hook order changes log `RUSTY-H009`, hooks
     outside a render panic `RUSTY-H010`, render loops stop at `RUSTY-H011`.
   - Markers (internal, the same on both sides): `data-rh="N.M"` on elements with `on:` handlers (fiber
     N, element M), `<!--rc:N-->…<!--/rc:N-->` around child components, `data-rk` for `key=` (nothing
     outside islands). `view!` warns once in the browser console (`RUSTY-V022`) for unkeyed `for` lists.
   In the server binary, `render_island` serializes the props into `<rusty-island data-island
   data-props>` and renders once through the same fibers with no host (no effects, handlers dropped).
   For the browser, `crates/rusty-cli/src/islands.rs` writes a hidden cdylib in
   `.rusty/islands-crate/` (`#[path]` to `src/islands.rs`, `rusty` with `default-features = false,
   features = ["hydrate"]`). It builds that for `wasm32-unknown-unknown`, runs wasm-bindgen
   (`--target web`) and `wasm-opt` (release, when installed), and writes hashed files plus
   `manifest.json` to `.rusty/islands/`. It passes their names to `rusty-build` in `RUSTY_ISLANDS`, and
   the generated `app()` calls `App::with_islands`. `App` injects the loader only into pages that render
   a `<rusty-island>` (streamed pages: right before the held-back `</body>`, see `stream::drive`). The loader imports the glue on the first visible island and calls the
   `__rusty_island_<Name>` export (from `__island_export!`). `hydrate_island` renders the island, compares
   it with the server DOM (`RUSTY-H001` and a patch on a mismatch; otherwise the server nodes are kept),
   and installs one delegated listener per event type on the `<rusty-island>`, which finds the handler
   through the target's `data-rh`. Re-renders are parsed into a `<template>` and morphed into the live
   DOM by `crates/rusty/src/reconcile.rs` (keyed moves, attribute/text patches, controlled-input
   properties, `<rusty-js>` left alone), with focus and selection restored. Without `hydrate` (server,
   and Workers, which is also wasm32), handlers are dropped and effects never run.
8. Tailwind v4: `crates/rusty-cli/src/tailwind.rs` pins one standalone CLI version with SHA-256 checksums
   per platform. It downloads into the per-user cache, then runs `--watch` (dev) or `--minify` (build).
9. Cloudflare Workers: `rusty build --target workers` (`crates/rusty-cli/src/workers.rs`) runs
   `worker-build` on the app's library (`src/lib.rs`, `crate-type = ["cdylib", "rlib"]`). On wasm32 the
   generated routes file defines `#[no_mangle] __rusty_workers_app()`, and `rusty::workers` exports the
   Worker's `fetch`, which converts `worker::Request` ↔ `Request` and answers with the same
   `App::handle_stream` (a streamed page becomes a `ReadableStream` body). Static files, including the island assets (`_rusty/islands/`), are copied to
   `.rusty/workers/assets/` and served by Workers Static Assets. `wrangler.jsonc` is written once, by `rusty new` (D1 bound as `DB`, `migrations_dir: "migrations"`, R2 as `FILES`).
   `rusty preview --target workers` makes a quick build of its own (`workers::build_preview`: dev profile,
   no wasm-opt, dev islands, in `.rusty/preview/`), applies migrations to the local D1 and runs
   `wrangler dev <that build> --assets <its assets>`; `deploy/` and `dist/` only ever hold release builds. With an
   older config (`config_hint`) it makes the release build instead. `rusty build --target workers --preview`
   makes the quick build only. The app crate reads `RUSTY_BUILD_ID` (in the generated `__rusty_workers_app`)
   and hands it to `rusty`: reading it in `rusty` would recompile the framework on every edit.
   Deploy bundle (Fredrin hosting builds with JavaScript only): the build also writes `deploy/` (`worker/`:
   worker-build's JS + wasm minus its `.gitignore`/`package.json`; `assets/`; `rusty-bundle.json`: format,
   CLI version, `source` = `workers::source_hash`, the compiled-in `build_id`, every file) and copies it to
   `dist/` (left alone when `dist/` holds anything else, e.g. a static export). New configs point `main` at
   `dist/worker/index.js` and `assets.directory` at `dist/assets`, with no `build.command`; an older config
   (Rust `build.command` or `.rusty/workers` paths) is never rewritten, a hint is printed, and `preview`
   keeps its one-shot prebuilt marker for it. The template's `npm run build` is `scripts/hosting-build.mjs`
   (plain Node): `RUSTY-E107` missing/incomplete bundle, `RUSTY-E108` source hash mismatch
   (`RUSTY_ALLOW_STALE_BUNDLE=1`, `--check`). Its hashes must stay byte-for-byte the same as `source_hash`/`npm_hash`.
   A new project gets a prebuilt one: `crates/rusty-cli/bundles/<template>/` (`src/bundles.rs`: `deploy/`,
   `Cargo.lock.tmpl`, `template.json`), embedded in the CLI. `rusty new` compiles nothing: it copies the bundle, renames
   the app in the lockfile the way cargo would, and records the project's own source hash. So **a template must
   not put `{{name}}` in anything the Worker is compiled from** (`app/`, `src/` except `main.rs`, `messages/`).
   **After changing a template's sources, the crates' `Cargo.toml` or the version, run `cargo run -p rusty-cli --
   template-bundles [template]` and commit `bundles/`**; CI runs it with `--check` (`RUSTY-E178`). A change in the
   framework's sources alone only prints a note there: rebuild them before a release.
   Keeping it in sync: `rusty new` runs `git init` plus `core.hooksPath .githooks` when it is not inside a repository. `workers::build_in` installs a missing wasm32
   target and worker-build, takes `.rusty/bundle.lock` (an SQLite lock), and hashes the sources *before* compiling,
   so an edit meanwhile reads as stale. `workers::refresh` (after `rusty build`) and `start_bundle` (`rusty dev`, 30 s
   idle) rebuild a stale one. The hook checks the index (`git checkout-index`), not the working tree.
10. `rusty::db` (feature `db`): one async API (`query`, `query_one`, `execute`, `execute_batch`,
   `params!`). Rows go through `serde_json` objects so both backends deserialize the same way.
   `rusty db migrate` applies `migrations/*.sql` natively and records them in `d1_migrations`, the
   table wrangler and Fredrin hosting use on D1.
11. Templates (`crates/rusty-cli/src/new.rs`): `TEMPLATE_LIST` names each template, the base files it
   drops and its `rusty` features. No template turns on `og` or `images` (they compile resvg, rav1e, libwebp,
   aws-lc) or has a file that needs them; "Optional features" in the template AGENTS.md is the documented step, and
   `scripts/check-templates.sh` checks both states. Rusty itself is a git dependency (`release::Source`): `tag = "v<version>"`, or
   `rev = "<commit>"` for a `-dev` CLI (`RUSTY-E181` when its commit is unknown); a checkout by path only with
   `RUSTY_PATH`, so **set `RUSTY_PATH=$PWD` whenever you run `rusty new` to test this checkout**. `templates/minimal/` is written first, then the template's overlay
   directory on top (same path replaces). Placeholders: `{{name}}`, `{{crate_ident}}`, `{{rusty_dep}}`,
   `{{rusty_build_dep}}`, `{{template}}`, `{{tailwind_version}}` and the Tailwind Linux checksums (the
   Dockerfile pins the same Tailwind as `tailwind.rs`), `{{esbuild_version}}` and the esbuild Linux
   checksums (same for `esbuild.rs`). A new directory under `templates/` must be added
   to `TEMPLATE_LIST`, or `rusty new` cannot reach it.
12. Docker: the template `Dockerfile` is cargo-chef → esbuild → js → builder → css (pinned Tailwind) → distroless
   `cc-debian12:nonroot`. `rusty::run` handles `--healthcheck` (GET / on 127.0.0.1:$PORT, exit 0/1) for
   the `HEALTHCHECK`, and with feature `db` applies pending `migrations/*.sql` before listening
   (`rusty::db::migrate`, same `d1_migrations` table; `RUSTY_MIGRATE=0` skips). Path dependencies on a
   checkout are passed as the `rusty-src` build context (`rusty docker` prints it; `.dockerignore` at
   the repo root keeps `target/` out). The image does not build islands yet (they render as static HTML).
13. Cookies and sessions (`crates/rusty/src/{cookie,secret,session,auth}.rs`): every `Request` carries a
   shared `RequestState` (cookie jar + loaded session); `App::respond` replaces it with a fresh one, and
   `apply_cookies` (after the page shell or handler, before the head is sent) saves the session
   (`session::commit`) and appends one `Set-Cookie` per cookie (`Response::set_cookie` appends; the
   hyper and Workers adapters keep repeated headers). After that the state is `sent`: cookies or session
   changes from a streamed `<Suspense>` section are dropped with `RUSTY-E098`. `Request::cookie(s)`,
   `set_cookie` and `session` mark the render uncacheable, and `render_cacheable` also refuses to store a
   render with a non-empty jar or a loaded session. Feature `sessions` (default) brings the crypto
   (`hmac`, `sha2`, `chacha20poly1305`, `getrandom` with `wasm_js` on wasm32); `RUSTY_SECRET` is read from
   the env natively and from Worker secrets/vars on Workers (`secret::config_var`). `rusty::run` checks it
   at start (malformed = fatal `RUSTY-E096`, missing = logged `RUSTY-E095`, every use fails closed).
   `rusty dev` passes a per-run random secret, `rusty preview` a random `--var` unless `.dev.vars` has one.
   The `db` session store keeps SHA-256(ID) as the key; its schema is `session::SCHEMA_SQL`, duplicated in
   `rusty-cli/src/db.rs` for `rusty db add-sessions` (a test checks they match).
14. `rusty capture <url>` (`crates/rusty-cli/src/capture/`) checks `robots.txt`, then launches Chrome or
   Chromium headless with a throwaway profile and drives it over CDP with a sync WebSocket. It finds the
   browser through `RUSTY_CHROME`, then `PATH`, then the usual install locations, then Playwright's cache.
   `extract.js` runs in the page at 1440 px and 390 px and returns only lengths, sizes, roles and
   computed styles, never text or asset URLs. `mod.rs` turns that into `design/refs/<domain>/`:
   `desktop.png`, `mobile.png`, `layout.md`, `tokens.json`, `theme.css` (Tailwind v4 `@theme`) and
   `README.md`. Codes: E060 no browser, E061 browser/CDP failure, E062 robots.txt unreachable, E063
   disallowed by robots.txt, E064 bad URL, E065 page failed to load, E066 cannot write the pack.
14. Client navigation (`crates/rusty/src/nav.rs` + `nav.js`, on by default, `App::spa(false)` off):
   - The generated layout chain calls `__private::layout_open(file, children)` before each `layout()` and
     `layout_close(file, view)` after it (pages, error pages, `not_found`). That wraps the children in
     `<!--rusty-layout:<file>-->…<!--/rusty-layout:<file>-->` and then stamps both markers with a hash of
     the layout's own markup (its output minus the children region).
   - `App` adds `<script type="module" src="/_rusty/nav.js?v=<fnv of nav.js>" data-rusty-nav>` before
     `</body>` of every HTML page (`nav::Scripts`, shared with the islands loader; streamed pages get it
     right before the held-back `</body>`), and serves `/_rusty/nav.js` itself, so every adapter has it.
   - The client fetches with `x-rusty-nav: 1`; `wants_buffered` makes those buffered. It walks both
     documents' start markers outermost first, keeps the longest equal prefix and swaps the nodes between
     the deepest shared pair (no shared marker: the whole `<body>`). Islands in removed nodes are disposed
     through `el.__rustyDispose()` (set by `hydrate_island`); new ones hydrate through
     `window.__rustyIslands.scan()` from the loader, which it inserts if the page had none.
   - Prefetched pages (30 s) are dropped by a successful action (`post()`: a redirect or a 2xx, not a `422`),
     and `navigate()` loads again a page that was still in flight at that moment.

15. JS islands and npm (`crates/rusty-cli/src/{esbuild,js,npm}.rs`, `crates/rusty/src/js.rs`): `rusty add`
   runs npm, pnpm or bun (the lockfile's, else the first installed) on `package.json` + the lockfile. Every
   `js/<name>.{js,mjs,jsx,ts,tsx}` (not `_*`) is an entry. Before a bundle, `npm::install` runs the
   frozen install when `node_modules/.rusty-lock.sha256` does not match the lockfile + `package.json`.
   The pinned esbuild bundles ESM with splitting into `.rusty/js/`: dev keeps entry names unhashed (a JS
   edit re-bundles and reloads without restarting the app; a changed entry set rebuilds), release hashes
   everything. `manifest.json` (`entries` {name: {js, css}}, `files`, `url_prefix`, `profile`, `esbuild`)
   plus `manifest.<profile>.json`; files in neither profile's manifest are pruned. Entries reach
   `rusty-build` in `RUSTY_JS` (`name=file.js[,file.css]`, fallback: the manifest) and the generated
   `app()` calls `App::with_js_modules`. `view!` special-cases `<JsIsland module props class>` (V020).
   `Scripts` adds the JS loader (`data-rusty-js`) only to pages containing `<rusty-js `; streamed pages
   get it at the end like the islands loader. Client navigation (`nav.js`) calls
   `window.rustyJs.unmount` on removed nodes and `mount` (or runs the new page's loader) after a swap. Native serves `/_rusty/js/*` (immutable unless
   `RUSTY_DEV=1`), Workers copies the manifest's `files` to `_rusty/js/`, the Dockerfile has `esbuild` +
   `js` stages that mirror the release flags and write the same manifest.

To match a site's look: run `rusty capture <url>`, then follow `design/refs/<domain>/README.md`. Import
`theme.css` in `app/globals.css`, rebuild each `layout.md` section as a component with the token
utilities, and fill it with the person's own content.

15. Forms and Server Actions (`crates/rusty/src/{form,csrf}.rs`):
   - `rusty-build` finds `pub [async] fn action` and `#[action]` / `#[action(csrf = false)]` fns in
     `page.rs` (`find_actions`: `RUSTY-E004`, `RUSTY-E009`, `RUSTY-E019`) and generates `actionN_K` fns plus a
     `static ACTIONSN: [Action; _]` passed to `Page::with_actions`. Such pages list `POST` in `RouteInfo.methods`
     and routes.json carries `actions` (fn names). `#[action]` (rusty-macros) only checks its arguments
     (`RUSTY-V021`).
   - `App::respond` refuses bodies over `RUSTY_MAX_BODY` (`RUSTY-E014`; the native and Workers adapters stop
     reading at the same limit). A `POST` to a page with actions goes to `run_action`: the action from
     `?/name`, else the `_action` field, else `""` (`RUSTY-E018` when missing); then `csrf::check` unless the
     action opted out (`Sec-Fetch-Site`, `Origin` vs `Host`/`X-Forwarded-Host`/`RUSTY_ALLOWED_ORIGINS`, the
     masked token from `_rusty_csrf` or `x-rusty-csrf` against the signed cookie, `__Host-rusty-csrf`, or
     `rusty-csrf` without `Secure` when every host header is loopback; `RUSTY-E017`, fails closed
     without `RUSTY_SECRET`). `Redirect` → `303` (for `x-rusty-nav` requests to another origin: `204` +
     `x-rusty-location`, only for http(s) URLs; `nav.js` checks the scheme again), `Render` → `render_page` with `Request::action` set and the status replaced,
     `Response` as is, `Err` → `page_failed`.
   - After `apply_cookies`, `csrf::apply` writes the hidden field into same-origin `method=post` forms of
     every non-HEAD, non-Markdown HTML response (buffered: only if there is such a form; streamed: each
     chunk) and sets the cookie when the visitor has none. It runs after the page cache, so cached HTML never
     holds a token; responses that got one are `Cache-Control: private`.
   - `nav.js` sends same-origin POST forms with `fetch` (`post()`): `aria-busy`/`data-pending`, redirects as
     soft navigations, re-renders swapped in place keeping scroll and focusing `[aria-invalid="true"]`.
     A lost answer (`lost()`) clears the pending state and fires `rusty:action` with `status: 0`: the action
     may have run, so never add a native `form.submit()` fallback.

16. Static generation (`crates/rusty/src/export.rs`, `crates/rusty-cli/src/build.rs`):
   - `rusty-build` finds `pub [async] fn generate_static_params()` in a dynamic `page.rs` (`find_static_params`;
     `RUSTY-E120` when private, with arguments, in a static page or in `route.rs`) and generates
     `static_paramsN` (`IntoStaticParams`: `Vec<Params>` or `Result<..>`) passed to `Page::with_static_params`.
     Without `REVALIDATE`/`DYNAMIC` such a page also gets `Policy(None, ForceStatic)`. `RouteInfo.static_params`
     and routes.json `"static_params": true` (only when set) record it.
   - `rusty::run` answers `--prerender` and `--export <dir> [--trailing-slash] [--host h]` (one JSON line on
     stdout, then exit) instead of serving. `rusty build` runs `--prerender` with `RUSTY_CACHE_DISK=.rusty/cache`
     (cleared first; a set `RUSTY_CACHE_DISK` wins) and `PORT=0`; `rusty start` sets the same dir. A binary that
     prints `rusty: ready on` (its main ignores the flag) is killed; prerender problems are warnings.
   - Both go through `App::respond_static` (buffered, no CSRF token injection) and read
     `RequestState.reads`, the first visitor-dependent thing the request did (`Request::header` except `host`,
     `headers`, `cookie(s)`, `set_cookie`, `session`), prefixed `app/middleware.rs` when middleware did it.
   - `export::render` renders every target in memory (`Site { pages, files, problems }`; `Content::Copy` for
     `public/`, `.rusty/{globals.css,islands,js}` and `AGENTS.md`, written last like the native server's
     precedence); `export::export` writes only when there is no problem (`RUSTY-E121` structural or a
     visitor read, `RUSTY-E122` bad param sets, `RUSTY-E123` non-200, `RUSTY-E124` unsafe or unwritable `--out`, `RUSTY-E125` a route's file also written by
     another route or a `public/`/framework file; files no route renders keep the server's precedence).

17. Test kit (`crates/rusty/src/test/`, feature `test`, `cfg(not(wasm32))`; `crates/rusty-cli/src/test.rs`):
   - `rusty::test::app(app())` → `TestApp`; requests (`TestRequest`, `IntoFuture`) go through
     `App::handle_stream(..).collect()` with `Host: localhost`, the jar's cookies, and for unsafe methods a CSRF
     token minted by `csrf::test_token` (a real signed cookie + masked token; the `_rusty_csrf` field for
     `.form`, `x-rusty-csrf` otherwise). It sets `RUSTY_SECRET` to `TEST_SECRET` when the process has none.
     No async runtime inside: tests use `#[tokio::test]`.
   - Assertion failures panic with `RUSTY-E142` (`#[track_caller]`, so the location is the test's line),
     bad selectors `RUSTY-E143`, snapshots `RUSTY-E141`. `assert_snapshot!` names files
     `tests/snapshots/<test file>__<fn>.snap.html` from the type name of a fn item defined in the macro.
   - `test::db()` pushes an in-memory SQLite (migrations applied) on a thread-local stack in `db::testing`;
     `db::db()` checks it first. Dropping the `TestDb` pops it.
   - Templates ship `tests/app.rs` and get `{{rusty_test_dep}}` (`rusty` with `features = ["test"]`) plus
     `tokio` under `[dev-dependencies]`.
18. Internationalization (`crates/rusty/src/i18n.rs`, `crates/rusty-build/src/i18n.rs`, `crates/rusty-macros/src/t.rs`):
   - `rusty-build` reads `[i18n]` from `rusty.toml` (`Scan.i18n`), checks it and every `messages/<locale>.toml`
     (when `messages/` exists) and generates `.with_i18n(&I18n::new(..))`; routes.json gains an `i18n` key and
     `/llms.txt` a Locales section.
   - `App::respond_with` → `resolve_locale`: a leading locale segment is taken off `req.path` (`req.locale`,
     `req.locale_in_path`), else `I18n::detect` (untracked cookie/header reads). `locale_redirect` answers `307`
     for unprefixed GET/HEAD non-API URLs when `prefix_default`. Middleware and routing run inside
     `i18n::WithLocale` (a thread-local `(config, locale)`); `render_shell` puts it in the `Registry` so `Scoped`
     sets it for the shell, `<Suspense>` sections and background refreshes. Localized API URLs are 404s.
   - Pages: `localize_document` sets `<html lang>` and injects `hreflang`/`og:locale`; unprefixed pages send
     `Vary: Accept, Cookie, Accept-Language`. Page cache key `page:{html|md}:{locale}:{path}?{query}`;
     `path_tag` strips the prefix. `export::urls` expands page targets per locale.
   - Links: generated page link fns and `href!` call `finish_page` (current locale); `href!(.., locale = "fr")`
     → `finish_page_in` (checked, `RUSTY-E157`); `Href::locale`.
   - `t!` expands to a `match` on `i18n::locale_or(default)` holding every locale's `format!`, plural forms via
     `i18n::plural`, and `include_bytes!` of the catalogs so edits rebuild. Under `hydrate` the current locale is
     `<html lang>`.
19. Images (`crates/rusty/src/image/`, `crates/rusty-cli/src/images.rs`):
   - `view!` special-cases `<Image src alt ..>` into `rusty::Image::new(src, alt).width(..)..` (`RUSTY-V030`
     without `src`/`alt`). It looks `src` up in the table the generated `app()` registers with
     `App::with_images` (a process-wide `OnceLock`): intrinsic size, blur (8 px PNG data URL), content hash,
     variants. With variants at the default quality it renders `<picture>` (AVIF, WebP `<source>`s, JPEG/PNG
     `<img>`) of `/_rusty/images/<stem>.<hash8>.<w>.<ext>`; otherwise an `<img>` whose `srcset` points at
     `/_rusty/image?url=&w=&q=&v=` (Next.js width rules: `sizes` → every allowed width, else 1x/2x).
   - `App::respond_with` answers `GET/HEAD /_rusty/image` before `agent_file` and middleware
     (`image::serve`). The query is checked on every target (`RUSTY-E160`: allowed width, 1–100 quality,
     `public/` path without `..`/`//`/`/_rusty/`, or a remote URL matching `RUSTY_IMAGE_REMOTE_PATTERNS`).
     Natively with feature `images` the bytes are read (or fetched with ureq, no redirects) and encoded on a
     thread of their own (`cache::on_thread`), at most `RUSTY_IMAGE_CONCURRENCY` at once (`RUSTY-E163`),
     with byte/pixel caps (`RUSTY-E162`); results go to `rusty::cache` under `image:<hash>:<w>:<q>:<class>`.
     `v` matching the content hash makes the answer `immutable`. On Workers: `cf.image` with
     `RUSTY_IMAGE_RESIZING=cloudflare`, else a `307` to the original (also natively without `images`).
   - `rusty-cli` runs `images::prepare` before every app build (`project::cargo_build`, Workers'
     `worker_build`): `rusty dev` writes `manifest.dev.json` (no copies), builds write `manifest.json` plus
     the copies (every allowed width below the intrinsic one + the intrinsic width; reused by hash; stale
     ones pruned). The path goes to `rusty-build` in `RUSTY_IMAGES` (fallback: `.rusty/images/manifest.json`),
     which keeps only entries whose file is in `public/`. Native serves `/_rusty/images/*` (immutable), the
     Workers build copies them to assets, `export::render` copies them to `_rusty/images/`.
   - `opengraph_image.rs` (any folder but a catch-all, `RUSTY-E167`; `pub fn image`, `RUSTY-E166`; optional
     `pub const SIZE`) becomes an API route `<folder>/opengraph-image` (`Route.og`) whose generated handler
     calls `image::og_image_response` (feature `og`, else `501` `RUSTY-E165`): SVG → PNG, cached under
     `og:<path>` with the `path:` tag of its page. Pages at and below the folder carry `Route.og_image`
     and their `metaN` ends with `image::og_metadata` (fills params; keeps images the page set). The static
     export writes a dynamic folder's image once per param set of the page beside it (`export::og_page`).

20. One version for the CLI and the app (`crates/rusty-cli/src/release.rs`, `rusty_build::generate`):
   - CLI side: `release::check` runs `cargo metadata` before `rusty build` (every target), `rusty dev` (again when
     Cargo.toml or Cargo.lock change) and `rusty preview` write anything, and compares the direct `rusty` and
     `rusty-build` packages with its own version, exactly. For a `-dev` version from git the commits must match too.
     `RUSTY-E179` mismatch, `RUSTY-E180` crates.io package. `rusty doctor` reports it as `version`.
   - App side: every app build gets `RUSTY_CLI_VERSION`. `rusty-build` refuses another version, and a CLI that sets
     `RUSTY_ISLANDS`/`RUSTY_JS`/`RUSTY_IMAGES` without it (0.1.0, from before the check). Plain cargo sets none of
     them. **A new way for the CLI to build an app must set `RUSTY_CLI_VERSION`.**

## Releasing

`main` always carries a `-dev` version, so a tag never names two different builds. `0.1.0` is never released. To
release `0.2.0`:

1. Set the version in `Cargo.toml` (`[workspace.package]` and the three `=` requirements under
   `[workspace.dependencies]`) and in `crates/rusty-cli/Cargo.toml` (the `rusty` requirement). Cargo refuses the
   workspace when they differ. Then `cargo check --workspace` and, in `bench/rusty/`, `cargo metadata > /dev/null`
   update both `Cargo.lock` files.
2. `cargo run -p rusty-cli -- template-bundles` (the prebuilt bundles record the version), then the checks under
   "Rules" and `scripts/check-templates.sh`.
3. Commit it all as `release: v0.2.0` and open a pull request. It changes the version, so the `release` workflow
   dry-runs on it: the CLI, its checksum and the smoke test, with a local stand-in for the tag. Merge when it passes.
4. Tag that commit on `main`: `git tag v0.2.0 && git push origin v0.2.0`. Never move a tag: apps pin it. The
   `release` workflow (`.github/workflows/release.yml`) checks the tag, builds `rusty-linux-x64` (static musl) and
   its `.sha256`, tests both and only then publishes the release. When it fails nothing is public: re-run it, or fix
   the cause and release the next patch version. The asset names are documented: do not rename them.
5. Repeat 1 and 2 with the next `-dev` version (`0.3.0-dev`) and merge that.

## Rules

- Stable Rust only. Before every commit, run and pass:
  `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Keep `crates/rusty` independent of the server. Anything tokio/hyper goes in `native.rs` behind
  `feature = "native"`, and anything workers-rs in `workers.rs` behind `feature = "workers"`. Their
  dependencies are target-gated in `crates/rusty/Cargo.toml` (tokio/hyper/rusqlite: not wasm32;
  `worker`: wasm32 only), so either feature is inert on the other target. `BoxFuture` is not `Send` on
  wasm32. CI checks `cargo check -p rusty --target wasm32-unknown-unknown --no-default-features --features workers,db`.
- The Workers toolchain is pinned in `crates/rusty-cli/src/workers.rs` (`WORKER_BUILD_VERSION`,
  `WRANGLER_VERSION`, `COMPATIBILITY_DATE`); keep `worker` in the workspace `Cargo.toml` on the same
  minor as `worker-build`.
- Public surfaces other tickets build on: `Manifest`/`RouteInfo` (serializable route table),
  `App::handle`/`App::handle_stream`/`StreamResponse`/`BodyStream`, `Metadata`, `Request`/`Response`, `IntoView`/`IntoResponse`, the `RUSTY-*` error codes, the
  generated `app()`/`MANIFEST`/`__rusty_workers_app`, the `rusty::db` API, the island
  assets (`IslandAssets`, `.rusty/islands/` + `/_rusty/islands/`), the JS bundles (`JsModule`,
  `JsIsland`/`<rusty-js data-module data-props>`, `.rusty/js/` + its `manifest.json` + `/_rusty/js/`, the
  `mount(el, props)`/`unmount(el)` module contract and `window.rustyJs.mount/unmount`), `rusty::cache` (`REVALIDATE`/`DYNAMIC`,
  `x-rusty-cache` values, `revalidate_path`/`revalidate_tag`/`cached`/`fetch`), the cookie and session API
  (`Cookie`, `Request::cookie/set_cookie/signed_cookie/encrypted_cookie/session`, `Response::set_cookie`,
  `rusty::session`, the `__Host-rusty-session` cookie and `rusty_sessions` table, `RUSTY_SECRET` format)
  and `rusty::auth`, forms and Server Actions (`Request::form/form_fields/multipart/action_data`,
  `rusty::form`, `ActionResult`, `#[action]`, the `_rusty_csrf` field, `x-rusty-csrf` header and
  `__Host-rusty-csrf` cookie, `RUSTY_MAX_BODY`/`RUSTY_MAX_FILE_SIZE`/`RUSTY_ALLOWED_ORIGINS`), the island
  component API (`use_state`, `use_effect`, `use_memo`, `use_ref`, `use_reducer`, `Deps`/`Mount`, `key=`),
  typed routes (the generated `routes` module and its naming, `XParams` structs, `href!`, `Href`,
  `FromRequest`, `$OUT_DIR/rusty_routes.txt`, `RUSTY_ROUTES_TABLE`),
  i18n (`rusty.toml` `[i18n]`, `messages/<locale>.toml`, `t!`, `I18n`, `Request::locale`, `Href::locale`,
  the `rusty-locale` cookie, `/{locale}/…` URLs, `href!(.., locale =)`, the `i18n` key of routes.json),
  the dependency lines `rusty new` writes, the `v<version>` tags, the release assets `rusty-linux-x64` and
  `rusty-linux-x64.sha256`, and `RUSTY_CLI_VERSION`,
  hosting (`rusty::files` and its key rules, the `FILES` binding and its `_rusty/` prefix, `rusty::rate_limit`,
  `deploy/rusty-bundle.json`, `rusty doctor --hosting fredrin` check names),
  middleware (`app/middleware.rs`, `Next`, `MATCHER`, `Request::set_response_header`,
  `Request::matches`, the `middleware` key of `/_rusty/routes.json`), the test kit (`rusty::test`,
  `assert_snapshot!`, the snapshot file names and masks, `RUSTY_UPDATE_SNAPSHOTS`), and static generation
  (`generate_static_params`, `Params`, `rusty::export`, the `--prerender`/`--export` binary flags,
  `.rusty/cache`, `rusty build --static` and its file layout, `static_params` in routes.json), and images
  (`Image`/`<Image>` props, `rusty::image::{ImageInfo, Variant, Format}`, `/_rusty/image` and its query,
  `/_rusty/images/` + `.rusty/images/manifest.json`, `RUSTY_IMAGE_*`, `opengraph_image.rs` with `image`/`SIZE`
  and its `/opengraph-image` URL). Change them deliberately and update
  both AGENTS.md files.
- Error messages start with a stable code: `RUSTY-E0xx`/`RUSTY-E1xx` (routing/CLI/runtime), `RUSTY-V0xx` (`view!`
  and the component macros), `RUSTY-H0xx` (islands, logged in the browser console).
  Never renumber an existing code; add new ones. Every code must be in `crates/rusty-build/src/errors.rs`
  (title + hint) and have a `#### RUSTY-…` entry in the template AGENTS.md error index (a test checks it).
  The docs anchor of a code is `AGENTS.md#rusty-e005`.
- Actions refuse cross-site posts by default; never weaken `csrf::check`, never inject the token into a
  form whose `action` may leave the origin, and never let a cached response carry a token.
- Client navigation is a public contract: the `<!--rusty-layout:<file>:<hash>-->` /
  `<!--/rusty-layout:…-->` markers the generated layout chain writes, the `x-rusty-nav: 1` header,
  `/_rusty/nav.js`, `App::spa`, the `data-rusty-reload` / `data-rusty-prefetch` attributes, the
  `rusty:submit` / `rusty:navigate` / `rusty:action` events (`rusty:action` with `status: 0` and `error` when
  a POST's answer is lost; a POST is never sent twice), `aria-busy`/`data-pending` on pending forms, the
  `x-rusty-location` header and `window.rusty.{navigate,prefetch,render}`.
- Public surfaces also include `/llms.txt`, the `/_rusty/routes.json` shape (`kind`: page/route/layout),
  the `--json` outputs of `rusty build|dev|routes|doctor|test` and the diagnostic JSON shape.
- `rusty capture` must never copy content: no page text (only lengths), no downloaded images, logos or
  fonts, no cookies, and `robots.txt` is obeyed unless `--respect-robots=false`.
- Never log cookie values, session data or secrets (`Cookie`, `Keys` and `Session` redact `Debug`). Secrets
  and signatures are compared in constant time.
- `view!` output must stay escaped by default. `raw()` is the only escape hatch.
- `view!` lowering lives in `rusty-build/src/view.rs` only: the macro and `rusty dev` must lower the
  same way (hot patches carry statics the CLI lowered). Release codegen must not change because of hot
  patching: keep the template table under `cfg(debug_assertions)`.
- Spans matter: macro errors must point at the user's tokens (`quote_spanned!` with the input span).
- Browser-only code goes behind `feature = "hydrate"`, never `target_arch = "wasm32"`: the Workers
  server is wasm32 too. Check it with
  `cargo clippy -p rusty --no-default-features --features hydrate --target wasm32-unknown-unknown -- -D warnings`.
- Island assets are a public contract: files in `.rusty/islands/` (named in its `manifest.json`), served
  as static files under `/_rusty/islands/` by every runtime adapter (Workers included).
- To bump wasm-bindgen, change the `=` pin in `crates/rusty/Cargo.toml`, `WASM_BINDGEN_VERSION` and
  every checksum in `crates/rusty-cli/src/islands.rs` (from the release's `*.sha256sum` files).
- To bump Tailwind, update `VERSION` and every checksum in `tailwind.rs` from the release's
  `sha256sums.txt`.
- To bump esbuild, update `VERSION` and every checksum in `crates/rusty-cli/src/esbuild.rs`: download each
  `https://registry.npmjs.org/@esbuild/<platform>/-/<platform>-<version>.tgz`, check its SHA-512 against
  the registry's `dist.integrity` (`npm view @esbuild/<platform>@<version> dist.integrity`), then record its
  `sha256sum`. The Dockerfile reads the version and Linux checksums through placeholders. Keep the esbuild
  flags in `js.rs` and the template `Dockerfile` (`js` stage) identical.
- JS supply chain: the esbuild tarball is verified before it is unpacked or run; Rusty never adds flags
  that loosen the package manager's defaults (install scripts run only as it allows) and never talks to
  the registry for packages itself.
- The welcome page (template `app/page.rs`) is a plain Hello World: Tailwind classes with the theme
  tokens, and no client JavaScript of its own: no islands on it (the template's example island lives
  on `/counter`); only the framework's `/_rusty/nav.js`.

## Tests

- `fixtures/app/tests/test_kit.rs`: `rusty::test` itself (requests, the jar across requests, forms with CSRF,
  redirects, selectors, failure messages, snapshot masking and mismatches, a fresh DB per test; snapshots
  in `fixtures/app/tests/snapshots/`). The first tests of `fixtures/app/tests/app.rs` use the kit too.
  `crates/rusty/src/test/{html,snapshot}.rs` and `crates/rusty-cli/src/test.rs` have unit tests (selectors,
  masking, diff, libtest parsing).
- `crates/rusty/tests/view.rs`: the `view!` macro, components and escaping.
- `crates/rusty/tests/href_ui.rs`: trybuild UI tests of `href!` (`tests/ui/href/`: a pass case and the
  `RUSTY-E130..E132` errors against a fixed `routes.txt`); regenerate `.stderr` with `TRYBUILD=overwrite`.
- `crates/rusty/tests/island.rs`: island prop serialization and markers, and the component model through
  `__private::TestIsland` (re-renders, batching, hooks and effects, keyed components, `RUSTY-H009/H010/H011`,
  signals still working). `crates/rusty/src/reconcile.rs`: the DOM diff on an in-memory DOM.
- `crates/rusty/tests/js_island.rs`: `<JsIsland>` rendering and prop escaping. `fixtures/app/app/js/`:
  the JS loader on buffered and streamed pages, and none elsewhere.
- `crates/rusty-cli/src/js.rs`: esbuild error parsing and the metafile → manifest / `RUSTY_JS` mapping.
- `crates/rusty/src/{metadata,stream}.rs`: metadata merging and `<head>` injection; markers, bot detection.
- `fixtures/app/tests/app.rs`: generated routing end to end: static, dynamic, catch-all, groups, nested
  layouts, API methods, 404/405, error pages, metadata through the layout chain, and streaming (in-order,
  out-of-order, buffered, section errors; `app/stream/`), typed links (`routes::…`, `href!` and
  `SlugParams`/`RestParams` pages in `app/blog/`, `app/docs/`), and the page cache (`app/cache/`, `app/api/cache/`:
  miss, hit, stale, path and tag revalidation, personal and credentialed requests, force-dynamic, sections),
  and cookies and sessions in their own test binaries (they set `RUSTY_SECRET` etc. for the process):
  `tests/cookies.rs` (`app/cookies/`, `app/session/`, `app/api/cookies/`: parsing, several `Set-Cookie`
  through `handle` and `handle_stream`, signed tampering, rotation, the SQLite session store, cache
  BYPASS) and `tests/cookie_session.rs` (the encrypted cookie store). It also covers `/llms.txt` (with `app/llms.txt`),
  `/_rusty/routes.json` and `Accept: text/markdown`, middleware in its own binary (`tests/middleware.rs`,
  `app/middleware.rs`, `app/mw/`, `app/admin/`, `app/login/`, `app/api/login/`: continue with headers and
  cookies, redirect, rewrite, respond, matcher, the session-gated `/admin`, the page cache, streaming,
  framework files skipped), and client navigation (`nav_*`: layout boundary markers,
  the script on every page and `/_rusty/nav.js`, buffered `x-rusty-nav` requests with their `<head>`).
  Static generation has its own binary, `tests/static_export.rs` (`app/static/`, `app/api/feed.json/`:
  sync and async `generate_static_params`, prerender then `HIT`, the export file tree, every `RUSTY-E121` refusal).
  Locales have their own binaries, `tests/i18n.rs` (`rusty.toml`, `messages/`, `app/intl/`: prefixed routing,
  detection order, `t!`, links, hreflang, the cache per locale, sections, llms.txt) and `tests/i18n_prefixed.rs`
  (`prefix_default` redirects); `crates/rusty/tests/i18n_ui.rs` is the trybuild UI test of `t!` errors (`tests/ui/t/`).
  Forms and Server Actions have their own binary, `tests/actions.rs` (`app/actions/`: parsing, multipart
  uploads, 413s, 303, 422 re-render, named actions, CSRF rejections and acceptance, cached pages).
- Images: `crates/rusty/src/image/` unit tests (srcset widths, query checks, remote patterns, codecs, OG
  rendering), `crates/rusty/tests/image.rs` (`<Image>` markup, `<picture>` of variants),
  `fixtures/app/tests/images.rs` (`app/images/`, `app/static/[slug]/opengraph_image.rs`, `public/images/`: the
  endpoint's formats, refusals and cache headers, OG PNG + metadata + cache), `crates/rusty-cli/src/images.rs`
  (manifests, copies, reuse, pruning), `crates/rusty-build` (OG routes, `E156`/`E157`, the image table).
- `crates/rusty/src/nav.rs`: boundary hashing and script injection. The client runtime is checked in a real
  browser: `.claude/skills/verify-app/features/navigation.md`.
- `crates/rusty/tests/nav.test.mjs`: POST forms in `nav.js` on a stubbed DOM (a lost answer: one request,
  pending state cleared, `rusty:action` with `status: 0`). Needs only Node: `node --test crates/rusty/tests/nav.test.mjs`.
- `crates/rusty/src/markdown.rs`: HTML → Markdown.
- `crates/rusty-build/src/{lib,errors}.rs`: scanning, coded errors and the error index.
- `crates/rusty-cli/src/{new,dev,diag,doctor,routes}.rs`: the template contents (every code documented),
  change classification, diagnostics parsing, doctor checks and the routes table.
- Hot patches: `crates/rusty-cli/src/hot.rs` (literal-only vs code, mixed, islands, new files, nested
  `view!`), `crates/rusty-cli/src/speed.rs` (dev profile), and `fixtures/app/tests/hot.rs` (its own
  binary: the macro's keys match `diff`'s, the endpoint's token/version/hash checks, patched output).
- `scripts/check-templates.sh` (CI job `templates`): every template builds and serves `/`, the blog post
  and 404, the blog's `rusty build --static --trailing-slash` export served by `python3 -m http.server`, the api-sqlite create/list round-trip, and `--healthcheck`.

To see a change in a real app, follow `.claude/skills/verify-app/SKILL.md` (build the CLI, `rusty new`
in a temp directory, `rusty dev`, then curl or take a screenshot). Islands need a real browser:
see `.claude/skills/verify-app/features/islands.md`.
