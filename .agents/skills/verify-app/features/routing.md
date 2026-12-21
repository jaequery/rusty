# Routing

Code: `crates/rusty-build/src/lib.rs` (scan + codegen), `crates/rusty/src/app.rs` (matching, layouts,
errors). Tests: `fixtures/app/tests/app.rs`.

| Action (against `$APP`, `rusty dev` running) | Expected state |
|---|---|
| `curl -s -w '%{http_code}' $URL/` | 200, HTML wrapped by `app/layout.rs` (`<!DOCTYPE html><html lang="en">`) |
| Add `app/blog/[slug]/page.rs` (see SKILL.md), wait for `reloaded` in `dev.log`, `curl $URL/blog/hello` | 200, `hello` rendered (escaped: try `/blog/%3Cb%3E` → `&lt;b&gt;`) |
| Add `app/blog/layout.rs` with `pub fn layout(children: View) -> View { view!{ <div id="blog">{children}</div> } }` | `/blog/hello` now contains `<div id="blog">` inside `<body>` (nested layouts) |
| `curl -s -i $URL/api/hello?name=x` | 200, `content-type: application/json`, `{"hello":"x"}` |
| `curl -s -i -X DELETE $URL/api/hello` | 405 with `allow: GET` |
| `curl -s -o /dev/null -w '%{http_code}' $URL/nope` | 404 (default page, or `app/not_found.rs` if present) |
| Add `app/x/page.rs` with `fn page()` (not `pub`) | build fails: `[RUSTY-E004] app/x/page.rs:N` in `dev.log` and in the overlay |

Side effects: every added or removed file under `app/` triggers a rebuild. `rusty routes` and
`/_rusty/routes.json` show the new table after the reload.
