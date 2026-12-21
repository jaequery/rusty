# Caching and revalidation (ISR)

Code: `crates/rusty/src/cache/` (policy, entries, `cached`, `revalidate_*`; `memory.rs` LRU, `disk.rs`,
`edge.rs` for Workers), `cached_page` / `render_cacheable` / `refresh` in `crates/rusty/src/app.rs`, the
`Background` hook set in `native.rs` (tokio) and `workers.rs` (`ctx.wait_until`), and `find_const` +
`.with_cache(..)` codegen in `crates/rusty-build/src/lib.rs`. Tests: `cargo test -p rusty-fixture-app --test app cache`.

Add a page whose output changes on every render, and a route that revalidates it:

```sh
mkdir -p "$APP/app/clock" "$APP/app/api/revalidate"
cat > "$APP/app/clock/page.rs" <<'RS'
use rusty::prelude::*;
pub const REVALIDATE: Option<u64> = Some(5);
fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    { rusty::workers::worker::Date::now().as_millis() }
    #[cfg(not(target_arch = "wasm32"))]
    { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }
}
pub fn page() -> View {
    let rendered_at = now_ms();
    view! { <p id="rendered-at">"rendered at " {rendered_at}</p> }
}
RS
cat > "$APP/app/api/revalidate/route.rs" <<'RS'
use rusty::prelude::*;
pub async fn POST(req: Request) -> Response {
    let path = req.query_param("path").unwrap_or_else(|| "/clock".into());
    rusty::cache::revalidate_path(&path).await;
    Response::json(&json!({ "revalidated": path }))
}
RS
# once a second for 13 s: status header and timestamp
for i in $(seq 1 13); do curl -s -D - $URL/clock -o body | grep -i x-rusty-cache; grep -o 'rendered at [0-9]*' body; sleep 1; done
```

| Action | Expected state |
|---|---|
| `curl -X POST $URL/api/revalidate?path=/clock`, then the loop above | `MISS` once, `HIT` with the **same** timestamp for 5 s, then one `STALE` (still the old timestamp), then `HIT` with a **new** timestamp; repeats every ~5 s |
| `curl -X POST $URL/api/revalidate?path=/clock`, then `curl $URL/clock` | `MISS` with a new timestamp, then `HIT` |
| `curl -H 'Accept: text/markdown' $URL/clock` twice | `MISS` then `HIT`, `content-type: text/markdown` (its own entry) |
| `curl -H 'Authorization: Bearer x' $URL/clock` | `BYPASS`, a new timestamp each time |
| `curl -I $URL/clock` | `x-rusty-cache: HIT` (or `STALE`), no body |
| A page that calls `req.header("cookie")` with `REVALIDATE = Some(60)` | `BYPASS` on every request |
| `curl -D - $URL/` (the Hello World page has no `REVALIDATE`) | no `x-rusty-cache` header |
| `RUSTY_CACHE=off rusty dev` | no `x-rusty-cache` header anywhere; a new timestamp every request |

The same table holds under `rusty preview --target workers` (see [workers.md](workers.md); use
`127.0.0.1:8787`). There the stale copy is refreshed inside `ctx.waitUntil`. To prove the Cache API layer and
not just the isolate's memory, restart the preview (`pkill -f "rusty preview"; pkill -f workerd`, start it
again): the first request is `STALE`/`HIT` with the old timestamp, not `MISS`; and a
`POST /api/revalidate` made before a restart still gives a `MISS` after it.

Notes: `rusty dev` restarts the app on every change, which empties the in-memory cache. Set
`RUSTY_CACHE_DISK=.rusty/cache` to keep pages across restarts natively (one sub-folder per build).
