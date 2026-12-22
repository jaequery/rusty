# Client navigation (SPA-style links)

Code: `crates/rusty/src/nav.rs` (markers, injection, `/_rusty/nav.js`), `crates/rusty/src/nav.js` (the
runtime), `layout_open`/`layout_close` calls in `crates/rusty-build/src/lib.rs` codegen, the loader's
`window.__rustyIslands.scan()` and `__rustyDispose` in `crates/rusty/src/island.rs`.
Tests: `node --test crates/rusty/tests/nav.test.mjs` (POST forms), `cargo test -p rusty --lib nav` and the `nav_*` tests in `fixtures/app/tests/app.rs`.

Set up two pages that share a layout with an island in it (the template's `Counter`):

```sh
mkdir -p "$APP/app/shop/b"
cat > "$APP/app/shop/layout.rs" <<'RS'
use crate::islands::Counter;
use rusty::prelude::*;
pub fn layout(children: View) -> View {
    view! {
        <nav><a id="to-a" href="/shop">"A"</a><a id="to-b" href="/shop/b">"B"</a></nav>
        <Counter start=0 />
        <main>{children}</main>
    }
}
RS
printf 'use rusty::prelude::*;\npub fn metadata() -> Metadata { Metadata::new().title("Page A") }\npub fn page() -> View { view! { <h1>"Page A"</h1> } }\n' > "$APP/app/shop/page.rs"
printf 'use rusty::prelude::*;\npub fn metadata() -> Metadata { Metadata::new().title("Page B") }\npub fn page() -> View { view! { <h1>"Page B"</h1> } }\n' > "$APP/app/shop/b/page.rs"
```

| Action | Expected state |
|---|---|
| `curl -s $URL/shop \| grep -o '<!--/\?rusty-layout:[^>]*-->'` | four markers: `app/layout.rs:<hash>` around `app/shop/layout.rs:<hash>`, each opened and closed |
| `curl -s $URL/shop/b` | the same two hashes as `/shop` (same layout markup) |
| `curl -s $URL/shop \| grep -o '<script[^>]*data-rusty-nav[^>]*>'` | one `<script type="module" src="/_rusty/nav.js?v=…" data-rusty-nav>` before `</body>` |
| `curl -sI "$URL/_rusty/nav.js?v=x"` | `200`, `text/javascript`, `cache-control: public, max-age=31536000, immutable` |
| `curl -s -H 'x-rusty-nav: 1' -D - $URL/<streamed page>` | `x-rusty-render: buffered`, sections resolved, no `<template>` |
| Browser: open `/shop`, set `window.__m = 1`, click `+` three times, hover `#to-b`, click it | a fetch of `/shop/b` with `x-rusty-nav: 1` on hover (prefetch), no document request on click; URL `/shop/b`, title `Page B · <app>`, `window.__m === 1`, the count still `3`, focus on `<main>`, `[aria-live]` reads the title |
| Browser: hover a link to a page showing a count, then submit a POST form whose action changes the count (redirect, 2xx re-render or JSON), then click the link | a second fetch of the page and the new count; with no action, or a `422` answer, the click sends no second fetch |
| Browser: back, then forward | URLs and titles follow, the count stays `3`, the scroll position of `/shop` comes back |
| Browser: from `/` (no islands) click the `/counter` link | the counter hydrates (the loader is inserted) and counts |
| Browser: navigate away from a page with an island | the removed `<rusty-island>` has `__rustyDispose === null` (disposed) |
| Browser: GET form submit | URL gets `?q=…`, no document request |
| Browser: submit a POST form whose response is dropped after the server got it | one POST, no document request, the typed values stay, no `aria-busy`/`data-pending`, `rusty:action` with `detail.status === 0` |
| Browser: add `data-rusty-reload` to a link and click it | a real document load (`window.__m` is gone) |
| Browser with JavaScript disabled: click `#to-b` | a normal document load, page renders |
| Edit a page file after a client navigation | `rusty dev` reloads the current (navigated) URL; a broken build shows the overlay |

Playwright: record `page.on('request')` and split `resourceType() === 'document'` from requests that carry
the `x-rusty-nav` header; a client navigation adds only the latter.
