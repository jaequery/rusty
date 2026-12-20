# Cloudflare Workers and `rusty::db`

Code: `crates/rusty/src/workers.rs` (the `fetch` export, Request/Response conversion, `env()`),
`crates/rusty/src/db.rs` (rusqlite natively, D1 on wasm32), `crates/rusty-build/src/lib.rs` (the
`__rusty_workers_app` hook in generated code), `crates/rusty-cli/src/workers.rs` (`build --target workers`,
`preview`), `crates/rusty-cli/src/db.rs` (`rusty db migrate`).

One-time setup: `rustup target add wasm32-unknown-unknown`,
`cargo install worker-build --version 0.9.0 --locked`, and Node.js 22+ (`rusty preview` runs
`npx wrangler@4.176.0` unless `wrangler` is on PATH).

Add a database route to `$APP` first: `features = ["workers", "db"]` on the `rusty` dependency in
`$APP/Cargo.toml`, `$APP/migrations/0001_init.sql` creating a `notes` table, and
`$APP/app/api/notes/route.rs` with `GET` (query) and `POST` (insert). The example is in the app's
`AGENTS.md`, under "Database".

| Action | Expected state |
|---|---|
| `rusty db migrate` in `$APP` | `applied migrations/0001_init.sql`. Run it again and you get `0 migration(s) applied, 1 already applied`. `.rusty/db.sqlite` has the table and a `d1_migrations` row. |
| `rusty dev`, then `curl -X POST -d '{"body":"hi"}' $URL/api/notes` and `curl $URL/api/notes` | `201 {"id":1,"body":"hi"}`, then `200 [{"id":1,"body":"hi"}]` (SQLite) |
| `rusty build --target workers` in `$APP` | `.rusty/workers/build/index.js` + `index_bg.wasm`; `.rusty/workers/assets/` has `public/**`, `_rusty/globals.css`, `AGENTS.md`; `wrangler.jsonc` written once (`d1_databases` binding `DB`, no `database_id`) |
| `rusty preview --target workers --port 8787` (background; logs to a file) | migrations applied to the local D1 (`0001_init.sql ✅`), the nested `[custom build]` prints `Worker already built`, then `Ready on http://127.0.0.1:8787` |
| `curl -i 127.0.0.1:8787/`, `/_rusty/globals.css`, `/fonts/inter-latin.woff2`, `/nope` | 200 welcome page HTML, 200 `text/css`, 200 `font/woff2`, 404 |
| The same POST/GET against `127.0.0.1:8787/api/notes` | the same JSON, read from and written to D1 |
| Edit `$APP/app/page.rs` while the preview runs | the log shows `[custom build] Running: rusty build --target workers` compiling again (no "already built"), then wrangler reloads the Worker with the change |
| `npx playwright screenshot ... http://127.0.0.1:8787/` | the welcome page fully styled, with the route table including `/api/notes` |
| App without `src/lib.rs` (move it back into `main.rs`) | `rusty build --target workers` fails with `RUSTY-E080` |

Stop the preview with `pkill -f "rusty preview"; pkill -f workerd`. The local D1 lives in `$APP/.wrangler/`.
