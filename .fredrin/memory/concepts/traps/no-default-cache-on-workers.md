---
type: traps
title: No default cache on Workers
description: caches.default is disabled on Fredrin hosting and touching it aborts the request.
resource: crates/rusty/src/cache/edge.rs
tags: [cache, workers, hosting]
updated: 2026-12-22
verified:
  commit: 7739eeaecfdeb685fb5a063f89d45046aee2a42e
---
`Cache::default()` works under `wrangler dev` and on a plain Cloudflare account, then panics on hosts that run many customers' Workers, Fredrin hosting included: `caches.default` throws there and the `worker` crate unwraps it. A panic aborts the wasm instance.

`edge.rs` opens a named cache with `Cache::open` instead. Do not store page entries in R2 either: they are keyed by URL and query, so a crawler could fill a billed bucket.

Where the cache sits in a request: [runtime](../code/runtime.md).
