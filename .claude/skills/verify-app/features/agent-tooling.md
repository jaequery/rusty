# Agent tooling

Code: `crates/rusty/src/app.rs` (`/llms.txt`, `/_rusty/routes.json`, Markdown negotiation),
`crates/rusty/src/markdown.rs` (HTML → Markdown), `crates/rusty-build/src/lib.rs` (`llms_txt`, `routes_json`),
`crates/rusty-build/src/errors.rs` (error index), `crates/rusty-cli/src/{diag,doctor,routes,build,dev}.rs`.
Tests: `fixtures/app/tests/app.rs`, `cargo test -p rusty-cli`.

| Action (against `$APP`, `rusty dev` running) | Expected state |
|---|---|
| `curl -si -H 'Accept: text/markdown' $URL/` | 200, `content-type: text/markdown; charset=utf-8`, `vary: Accept`, a Markdown body (`## For agents · machine-readable`, a `\| /llms.txt \| … \|` table, `[Read AGENTS.md](/AGENTS.md)`), no `<` tags |
| `curl -si $URL/` | still `text/html`, with `vary: Accept` |
| `curl -s $URL/llms.txt` | 200 `text/plain`: `# demo`, a `> ` summary, `## Docs`, `## Pages`, `## API` |
| `printf '## Optional\n\n- [About](/about): x\n' > $APP/app/llms.txt`, wait for the rebuild, `curl -s $URL/llms.txt` | the section is appended at the end |
| `curl -s $URL/_rusty/routes.json \| jq '.routes[] \| [.kind,.path,.file]'` | every page, API route and layout (`layout /`, `page /`, `route /api/hello`) |
| `"$REPO/target/debug/rusty" routes --json` in `$APP` | byte-identical to `/_rusty/routes.json` (`diff <(curl -s …) <(rusty routes --json)`) |
| `"$REPO/target/debug/rusty" doctor --json; echo $?` in `$APP` | valid JSON (`jq -e .ok`), every check `ok` (or `warn` for Tailwind not cached), exit 0 |
| Add `app/[a]/page.rs` and `app/[b]/page.rs`, run `rusty doctor --json; echo $?` | exit 1, the `routes` check fails with `diagnostic.code == "RUSTY-E005"`, `docs: AGENTS.md#rusty-e005`, `build` skipped |
| Break a type in `app/page.rs` (e.g. `let routes: u32 = …`), run `rusty build --json` | exit 1, `{"ok":false,"diagnostics":[{"code":"RUSTY-E070","file":"app/page.rs","line":N,"rustc_code":"E0308",…}]}`; under `rusty dev` the overlay starts with `[RUSTY-E070] app/page.rs:N:M:` |
| `rusty dev --json` (instead of `rusty dev`) | stdout is NDJSON: `{"event":"ready",…}`, then `{"event":"change",…}` and `{"event":"build","ok":…}` per save |

Production gate: run the release binary (`rusty build && rusty start`): `/_rusty/routes.json` is 404 unless
the app runs with `RUSTY_EXPOSE_ROUTES=1`. `/llms.txt` and Markdown pages work in both.

Side effects: none beyond the usual rebuilds; `rusty doctor` only runs `cargo check` (writes `target/`).
