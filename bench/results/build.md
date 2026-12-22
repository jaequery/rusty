Measured 2026-12-22 with `node bench/build.mjs` (median, min–max; 2 runs from nothing, 3 of each rebuild).
Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); 0.9.0; Node.js v24.22.3; Next.js 16.4.6.

The same five pages in both frameworks:

|  | Rusty, before | Rusty, after | Next.js 16.4.6 |
|---|---|---|---|
| First dev build, until `/` answers | **53 s** (50–57) | – | **8.4 s** (8.3–8.4) |
| Production build, from nothing | **173 s** (147–199) | – | **18 s** (16–20) |
| Production build, nothing changed | **6.2 s** (5.4–6.5) | – | **4.6 s** (4.5–5.7) |
| Production build, one line edited | **5.5 s** (5.1–11) | – | **6.5 s** (5.7–6.9) |
| Peak memory, first dev build | 2.6 GB | – | 764 MB |
| Peak memory, production build | 2.5 GB | – | 1.6 GB |
| Disk after the first dev build | 854 MB | – | 333 MB |
| Disk after a production build | 423 MB | – | 380 MB |

The app `rusty new` writes:

|  | Before | After |
|---|---|---|
| First dev build, until `/` answers | **402 s** (240–563) | – |
| Production build, from nothing | **324 s** (306–342) | – |
| Production build, nothing changed | **9.6 s** (8.5–11) | – |
| Production build, one line edited | **11 s** (9.4–14) | – |
| Peak memory, first dev build | 2.8 GB | – |
| Peak memory, production build | 2.8 GB | – |
| Disk after the first dev build | 1.3 GB | – |
| Disk after a production build | 823 MB | – |

Its Cloudflare Worker (`rusty build --target workers`; before, `rusty preview` made the same build):

|  | Before | After | After, for `rusty preview` |
|---|---|---|---|
| From nothing | **213 s** (128–299) | – | – |
| … of which cargo | **188 s** (109–266) | – | – |
| … of which wasm-opt | **9.1 s** (8.8–9.5) | – | – |
| Nothing changed | **16 s** (13–16) | – | – |
| One line edited | **12 s** (12–14) | – | – |
| Peak memory, from nothing | 3.3 GB | – | – |
| Worker size, gzipped | 1445 KiB | – | – |
