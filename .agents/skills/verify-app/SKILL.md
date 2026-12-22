---
name: verify-app
description: Launch and drive a real Rusty app to prove a framework change works. Builds the `rusty` CLI, runs `rusty new` in a temp directory, starts `rusty dev`, then requests real routes, edits files and captures evidence. Use after changing anything in crates/ or the minimal template, or when asked to "verify", "run the app", "check the welcome page" or "prove routing / reload / Tailwind works".
---

# verify-app: drive a real Rusty app

Unit tests are not proof. This skill runs the real CLI against a freshly generated project, the way a user
does. All paths below are relative to the repo root.

## 1. Doctor (read-only)

```sh
bash .agents/skills/verify-app/scripts/doctor.sh
```

Prints one `ok`/`warn`/`fail` line per check: Rust toolchain, the wasm32 target, the CLI binary, the
Tailwind and wasm-bindgen caches, port 3000,
and a running verify session if there is one. It changes nothing. Exit code 0 means no `fail`. Fix every
`fail` before launching.

## 2. Launch

```sh
bash .agents/skills/verify-app/scripts/launch.sh          # PORT=3000 by default
TEMPLATE=blog bash .agents/skills/verify-app/scripts/launch.sh       # or api-sqlite; default minimal
```

It runs `cargo build -p rusty-cli` and `rusty new demo --template $TEMPLATE` in a new temp directory, then starts `rusty dev` in
the background. It sets `RUSTY_PATH` to this checkout: do the same whenever you run `rusty new` yourself, or the
project gets Rusty from GitHub (`git = ...`) instead of the code you are testing. It waits until `GET /` returns **200** (the first build compiles dependencies: allow about
2 minutes) and prints:

```
VERIFY_DIR=/tmp/rusty-verify.XXXX    # evidence directory (kept)
APP=/tmp/rusty-verify.XXXX/demo      # the generated project
URL=http://localhost:3000
```

Ready means `GET /` returned 200. Logs go to `$VERIFY_DIR/dev.log`, and the PID of `rusty dev` to
`$VERIFY_DIR/dev.pid`. If it fails, read the last lines of `dev.log`. Compile errors and `RUSTY-E…` codes
appear there.

## 3. Drive

Use real requests and real file edits against `$APP`. Record each **action**, the **state** it produced and
any **side effects** (new routes, a rebuild, a reload event) in `$VERIFY_DIR/evidence.md`. The feature map
says what to check for each area:

| Area | File |
|---|---|
| File routing: static, `[slug]`, layouts, API routes, 404/405 | [features/routing.md](features/routing.md) |
| `view!` macro: escaping, components, compile errors | [features/view.md](features/view.md) |
| Dev reload: rebuild on save, SSE `reload`, error overlay | [features/dev-reload.md](features/dev-reload.md) |
| Tailwind v4: pinned CLI, compiled utilities | [features/tailwind.md](features/tailwind.md) |
| Welcome page: Hello World at `/`, screenshot | [features/welcome-page.md](features/welcome-page.md) |
| Metadata (`<head>` tags) and streaming SSR (`<Suspense>`, chunk timings, JS off) | [features/metadata-streaming.md](features/metadata-streaming.md) |
| Agent tooling: `/llms.txt`, `/_rusty/routes.json`, Markdown pages, `rusty doctor/routes`, coded `--json` diagnostics | [features/agent-tooling.md](features/agent-tooling.md) |
| Islands: `#[island]`, WASM hydration, no islands JS elsewhere, mismatch errors | [features/islands.md](features/islands.md) |
| Client navigation: layout markers, `/_rusty/nav.js`, prefetch, kept layout islands, back/forward, JS off | [features/navigation.md](features/navigation.md) |
| JS islands and npm: `rusty add`, `js/` bundles (esbuild), `<JsIsland>`, overlay, lazy loading, Workers | [features/js-islands.md](features/js-islands.md) |
| Images: `<Image>`, `/_rusty/image` (formats, refusals), `rusty build` copies, `/opengraph-image` | [features/images.md](features/images.md) |
| Cloudflare Workers build, `rusty preview`, `rusty::db` + migrations (native and D1) | [features/workers.md](features/workers.md) |
| Templates (blog, api-sqlite), starter components, Docker (`rusty docker`, `--healthcheck`) | [features/templates.md](features/templates.md) |
| Caching / ISR: `REVALIDATE`, `x-rusty-cache` HIT/MISS/STALE/BYPASS, `revalidate_path`/`revalidate_tag`, native and Workers | [features/caching.md](features/caching.md) |
| Rusty's own site in `site/`: every page 200, docs from `content/`, `/llms.txt`, Markdown, Open Graph, Workers build | [features/site.md](features/site.md) |

The core loop for any change:

```sh
curl -s -o /dev/null -w '%{http_code}\n' $URL/            # 200
mkdir -p "$APP/app/blog/[slug]"
cat > "$APP/app/blog/[slug]/page.rs" <<'RS'
use rusty::prelude::*;
pub async fn page(req: &Request) -> View {
    view! { <h1>{req.param("slug").unwrap_or_default()}</h1> }
}
RS
# wait for "Added app/blog/[slug]/page.rs → reloaded" in dev.log, then:
curl -s $URL/blog/hello                                    # <h1>hello</h1> … 200
```

Screenshots (needs Chromium; `npx playwright install chromium`, plus `sudo npx playwright install-deps
chromium` on a bare Linux box):

```sh
npx playwright screenshot --viewport-size=1280,900 --wait-for-timeout=800 $URL/ $VERIFY_DIR/welcome.png
```

## 4. Evidence

Keep `$VERIFY_DIR`: `dev.log`, `evidence.md`, curl outputs and screenshots. In a Fredrin ticket, upload
screenshots with `./.fredrin/fredrin ticket upload <png> --kind after --pair welcome-page`. Report the
commands you ran and their real outputs, including failures.

## 5. Cleanup

```sh
bash .agents/skills/verify-app/scripts/stop.sh "$VERIFY_DIR"
```

It stops only the `rusty dev` process this skill started (from `dev.pid`, with SIGTERM). `rusty dev` then
stops its app and Tailwind. It never kills other processes and never deletes `$VERIFY_DIR`.
