# Metadata and streaming SSR

Code: `crates/rusty/src/metadata.rs` (merge, render, `<head>` injection), `crates/rusty/src/stream.rs`
(`<Suspense>` registry, in-order/out-of-order renderers, `BodyStream`), `crates/rusty/src/app.rs`
(`handle_stream`), `crates/rusty/src/native.rs` (chunked body), `crates/rusty-cli/src/dev.rs` (the proxy
passes chunks through). Tests: `fixtures/app/tests/app.rs` (`metadata_*`, `stream_*`; pages in
`fixtures/app/app/stream/`).

The demo needs a real async delay. Add `tokio = { version = "1", features = ["time"] }` under
`[dependencies]` in `$APP/Cargo.toml`, then create `$APP/app/slow/page.rs`:

```rust
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Streaming demo").description("A <Suspense> section that takes 2 s")
}

pub fn page() -> View {
    view! {
        <main class="mx-auto max-w-2xl p-10">
            <h1 class="text-3xl font-semibold">"Streaming demo"</h1>
            <Suspense fallback={view! { <p class="slow animate-pulse">"Loading the slow section…"</p> }}>
                {tokio::time::sleep(std::time::Duration::from_secs(2)).await}
                <p class="slow">"Slow section: loaded after 2 s"</p>
            </Suspense>
            <footer class="mt-8 opacity-60">"Footer (after the section in the document)"</footer>
        </main>
    }
}
```

(`{()}` renders nothing, so `{sleep(..).await}` is just a delay.)

Time each chunk with a timestamper that reads raw bytes from stdin and prints the milliseconds since it
started, the byte count and a preview: `curl -sN $URL/slow | python3 -u ts.py`.

| Action | Expected state |
|---|---|
| `curl -s -o /dev/null -w '%{time_starttransfer} %{time_total}\n' $URL/slow` | first byte under 0.1 s; total about 2 s |
| `curl -sN $URL/slow \| python3 -u ts.py` | chunk 1 at under 100 ms: `<head>` and `<h1>`, ends before the section. Chunk 2 at about 2000 ms: `<p class="slow">…` and the footer. Then `</body></html>` (in dev, with the reload script before it) |
| `curl -sI $URL/slow` (HEAD) | buffered: `content-length`, no `transfer-encoding` |
| `curl -s -D - $URL/slow` (no cookie = JS off) | `transfer-encoding: chunked`, `x-rusty-render: streamed-in-order`; the section sits in place between `<h1>` and the footer, with no `<template>` and no fallback |
| `curl -sN -H 'cookie: rusty-js=1' $URL/slow` | `x-rusty-render: streamed-out-of-order`: chunk 1 has the fallback inside `<template data-rs="0"></template>…<!--/rs:0-->`; at about 2 s, `<template id="rs-c-0">` plus `<script>$rs(0)</script>` |
| `curl -s -A Googlebot $URL/slow` / `-H 'accept: text/markdown'` | `x-rusty-render: buffered`, the whole page in one body, no scripts |
| `curl -s $URL/slow \| grep -o '<title>[^<]*</title>'` | `<title>Streaming demo · demo</title>` (the template's title template) |
| Browser with JS: `npx playwright screenshot --wait-for-timeout=3000 $URL/slow out.png` | the section in place, no fallback left |
| A section that returns `Err` (`{Err::<View, Error>(Error::internal("x"))?}`) | the nearest `error.rs` renders in its place (or `<div role="alert" data-rusty-error="500">`); `RUSTY-E050` in `dev.log`; status 200 |

Side effects: none beyond the requests. The inline script sets the `rusty-js=1` cookie (path `/`, 1 year).
