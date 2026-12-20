# Dev reload

Code: `crates/rusty-cli/src/dev.rs` (watcher, rebuild, proxy, SSE, overlay).

| Action | Expected state / side effect |
|---|---|
| `curl -sN $URL/_rusty/dev/events > $VERIFY_DIR/sse.log &` | first event `data: hello:<session>` |
| Edit text in `$APP/app/page.rs` and save | `dev.log`: `Edited app/page.rs, rebuilding` then `→ reloaded in N ms`. `sse.log` gets `data: reload`. `curl $URL/` shows the new text. |
| `curl -s $URL/ \| grep -c data-rusty-dev` | 1: the reload script is injected by the dev proxy only (a `rusty start` build has none) |
| Break the page (e.g. a mismatched tag) and save | `GET /` returns 500 with the overlay (`data-rusty-overlay`) showing the compiler error. `sse.log` gets `reload`. |
| Fix it and save | `GET /` returns 200 again |
| Edit `$APP/public/favicon.svg` | `reload` event, no rebuild |
| Change a class in `app/page.rs` | Tailwind (watch mode) rewrites `.rusty/globals.css`, then a `reload` or `css` event |
