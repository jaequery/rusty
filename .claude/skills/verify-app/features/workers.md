# Cloudflare Workers and `rusty::db`

Code: `crates/rusty/src/workers.rs` (the `fetch` export, Request/Response conversion, `env()`),
`crates/rusty/src/db.rs` (rusqlite natively, D1 on wasm32), `crates/rusty-build/src/lib.rs` (the
`__rusty_workers_app` hook in generated code), `crates/rusty-cli/src/workers.rs` (`build --target workers`,
`preview`), `crates/rusty-cli/src/db.rs` (`rusty db migrate`).

The first Worker build installs the wasm32 target and worker-build when they are missing. You need Node.js 22+ (`rusty preview` runs
`npx wrangler@4.176.0` unless `wrangler` is on PATH).

Add a database route to `$APP` first: `features = ["workers", "db"]` on the `rusty` dependency in
`$APP/Cargo.toml`, `$APP/migrations/0001_init.sql` creating a `notes` table, and
`$APP/app/api/notes/route.rs` with `GET` (query) and `POST` (insert). The example is in the app's
`AGENTS.md`, under "Database".

| Action | Expected state |
|---|---|
| `rusty db migrate` in `$APP` | `applied migrations/0001_init.sql`. Run it again and you get `0 migration(s) applied, 1 already applied`. `.rusty/db.sqlite` has the table and a `d1_migrations` row. |
| `rusty dev`, then `curl -X POST -d '{"body":"hi"}' $URL/api/notes` and `curl $URL/api/notes` | `201 {"id":1,"body":"hi"}`, then `200 [{"id":1,"body":"hi"}]` (SQLite) |
| `rusty build --target workers` in `$APP` | `.rusty/workers/build/index.js` + `index_bg.wasm`; `.rusty/workers/assets/` has `public/**`, `_rusty/globals.css`, `AGENTS.md`; `deploy/` (`worker/index.js`, `worker/index_bg.wasm`, `assets/`, `rusty-bundle.json`, no `.gitignore`) copied to `dist/`; `wrangler.jsonc` written once (`main` `dist/worker/index.js`, `assets.directory` `dist/assets`, no `build`, `d1_databases` binding `DB`, no `database_id`). Run it twice: `deploy/` is byte-identical |
| `rusty preview --target workers --port 8787` (background; logs to a file) | migrations applied to the local D1 (`0001_init.sql ✅`), then `Ready on http://127.0.0.1:8787` (with an old config that has `build.command`, the nested `[custom build]` prints `Worker already built` first) |
| `curl -i 127.0.0.1:8787/`, `/_rusty/globals.css`, `/fonts/inter-latin.woff2`, `/nope` | 200 Hello World page HTML, 200 `text/css`, 200 `font/woff2`, 404 |
| The same POST/GET against `127.0.0.1:8787/api/notes` | the same JSON, read from and written to D1 |
| Edit `$APP/app/page.rs`, run `rusty preview` again | the change is served (new configs have no build command, so wrangler does not rebuild on its own) |
| `npx playwright screenshot ... http://127.0.0.1:8787/` | the Hello World page fully styled |
| App without `src/lib.rs` (move it back into `main.rs`) | `rusty build --target workers` fails with `RUSTY-E080` |

Stop the preview with `pkill -f "rusty preview"; pkill -f workerd`. The local D1 lives in `$APP/.wrangler/`.

## Fredrin hosting: deploy without Rust

Fredrin hosting runs only `npm run build`, then `wrangler deploy`. Prove that path with no Rust tools on `PATH`:

| Action | Expected state |
|---|---|
| `npm run build` after `rm -rf deploy` in a fresh `rusty new` app | exit 1, `[RUSTY-E107] no Worker bundle: deploy/rusty-bundle.json is missing` |
| `RUSTY_PATH=<checkout> rusty new` (seconds: `deploy/` is prebuilt), `git add -A && git commit`, then `git clone` it elsewhere | `git ls-files deploy/worker` lists `index.js` and `index_bg.wasm` |
| In the clone: `env -i HOME=$HOME PATH=/usr/local/bin:/usr/bin:/bin bash -c 'command -v cargo; npm ci && npm run build && npx wrangler@4.176.0 deploy --dry-run'` | no cargo; `copied deploy/ to dist/`; the dry run lists `env.DB` and exits 0 |
| Same env: `npx wrangler@4.176.0 d1 migrations apply DB --local`, then `npx wrangler@4.176.0 dev --port 8790` | `/` and `/_rusty/globals.css` 200; api-sqlite: `POST /api/items` 201, then `GET /api/items` lists it |
| Append a line to `app/page.rs` in the clone, `npm run build` | exit 1, `[RUSTY-E108] deploy/ was built from other sources`; `RUSTY_ALLOW_STALE_BUNDLE=1 npm run build` copies it anyway |
| An old `wrangler.jsonc` (`main` in `.rusty/workers/`, `build.command`), then `rusty build --target workers` | the file is byte-identical, and rusty prints what to change |
| Edit `app/page.rs`, `git commit -am x` | the pre-commit hook rebuilds `deploy/` and adds it; with no `rusty` on `PATH` the commit is refused with `RUSTY-E108` |
| `rusty doctor --hosting fredrin` | exit 0 in a new app; `RUSTY-E109` after `head -c 11000000 /dev/urandom > deploy/worker/index.js` |

`bash scripts/check-templates.sh` runs all of this, plus `__Host-` cookies and an upload to the local R2.
