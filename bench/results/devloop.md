Measured 2026-12-22 with `node bench/devloop.mjs` (runs per edit: 12 before, 21 after; median, min–max).
Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); Node.js v24.22.3.

| Edit on `/` | Rusty, before | Rusty, after | Next.js 16 (`next dev`) |
|---|---|---|---|
| Markup: the `<h1>` text (Rusty: hot patch, no build) | **61 ms** (56–100) | **60 ms** (54–63) | **69 ms** (55–90) |
| Code: the page title in `metadata()` (Rusty: cargo build + restart) | **1459 ms** (1353–1794) | **1088 ms** (937–1304) | **66 ms** (60–104) |

Rusty's own step timing (`rusty dev --json`, medians):

- markup: classify 52 ms (50 ms debounce included) · patch 0 ms · first byte 0 ms
- code: classify 52 ms · build 935 ms · restart 32 ms · first byte 1 ms

The clock starts right before the file is written and stops when `GET /` returns the new text
(polled every 5 ms, every 50 ms after the first 200), so it includes each tool's file watching and debounce.
