---
type: code
title: Runtime
description: The request path inside the rusty crate and the storage APIs that switch by target.
resource: [crates/rusty/src/app.rs, crates/rusty/src/cache/, crates/rusty/src/files.rs, crates/rusty/src/db.rs, crates/rusty/src/native.rs, crates/rusty/src/workers.rs]
tags: [runtime, cache, storage, workers]
updated: 2026-12-22
verified:
  commit: 7739eeaecfdeb685fb5a063f89d45046aee2a42e
---
`App` answers framework files, runs the middleware, looks in the page cache, then renders the page or calls the handler. `handle` buffers; `handle_stream` streams `<Suspense>` sections. It knows nothing about tokio or Workers: `native.rs` and `workers.rs` adapt it.

Storage has one API and a backend per target:

- `db.rs`: SQLite natively, D1 (binding `DB`) on Workers.
- `files.rs`: a folder natively, R2 (binding `FILES`) on Workers. Keys under `_rusty/` belong to the framework.
- `cache/`: memory plus `disk.rs` natively, memory plus `edge.rs` on Workers. `edge.rs` keeps entries in a named cache and revalidation times in KV, R2 or the Cache API, in that order. It must never use the default cache: see [no default cache on Workers](../traps/no-default-cache-on-workers.md).

Server code for Workers is wasm32 too, so browser-only code is gated on the crate's hydration feature, never on the target.
