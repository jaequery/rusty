Measured 2026-12-21 with `node bench/devloop.mjs` (5 runs per edit; median, min–max).
Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); Node.js v24.22.3.

| Edit on `/` | Rusty (`rusty dev`) | Next.js 16 (`next dev`) |
|---|---|---|
| Markup: the `<h1>` text (Rusty: hot patch, no build) | **63 ms** (59–89) | **78 ms** (67–149) |
| Code: the page title in `metadata()` (Rusty: cargo build + restart) | **3279 ms** (1752–7978) | **88 ms** (77–116) |

Rusty's own step timing (`rusty dev --json`, medians):

- markup: classify 52 ms (50 ms debounce included) · patch 1 ms · first byte 1 ms
- code: classify 54 ms · build 3114 ms · restart 35 ms · first byte 3 ms

The clock starts right before the file is written and stops when `GET /` returns the new text
(polled every 5 ms), so it includes each tool's file watching and debounce.
