Measured 2026-12-22 (before) and 2026-12-22 (after) with `node bench/build.mjs` (median, min–max; every run is in `bench/results/build.json`).
Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); worker-build 0.9.0; Node.js v24.22.3; Next.js 16.4.6.

The same five pages in both frameworks:

|  | Rusty, before | Rusty, after | Next.js 16.4.6 |
|---|---|---|---|
| First dev build, until `/` answers | **61 s** (50–68) | **80 s** (48–97) | **10 s** (8.3–13) |
| Production build, from nothing | **123 s** (103–199) | **150 s** (108–285) | **22 s** (16–27) |
| Production build, nothing changed | **6.2 s** (5.4–6.5) | **2.7 s** (2.6–2.9) | **7.4 s** (4.5–9.4) |
| Production build, one line edited | **5.5 s** (5.1–11) | **5.3 s** (5.2–5.9) | **8.1 s** (5.7–14) |
| Peak memory, first dev build | 2.7 GB | 2.5 GB | 764 MB |
| Peak memory, production build | 2.5 GB | 2.4 GB | 1.6 GB |
| Disk after the first dev build | 854 MB | 812 MB | 333 MB |
| Disk after a production build | 423 MB | 397 MB | 380 MB |

The app `rusty new` writes:

|  | Before | After |
|---|---|---|
| First dev build, until `/` answers | **361 s** (240–563) | **79 s** (66–88) |
| Production build, from nothing | **342 s** (306–385) | **77 s** (75–77) |
| Production build, nothing changed | **5.7 s** (3.6–11) | **1.1 s** (1.1–3.8) |
| Production build, one line edited | **5.8 s** (3.9–14) | **3.3 s** (2.8–6.0) |
| Peak memory, first dev build | 2.8 GB | 2.7 GB |
| Peak memory, production build | 2.8 GB | 2.6 GB |
| Disk after the first dev build | 1.3 GB | 793 MB |
| Disk after a production build | 823 MB | 370 MB |

Its Cloudflare Worker (`rusty build --target workers`; before, `rusty preview` made the same build):

|  | Before | After | After, for `rusty preview` |
|---|---|---|---|
| From nothing | **131 s** (128–299) | **98 s** (87–111) | **133 s** (97–166) |
| … of which cargo | **113 s** (109–266) | **92 s** (82–106) | **128 s** (92–158) |
| … of which wasm-opt | **8.8 s** (8.8–9.5) | **2.7 s** (2.6–3.0) | none |
| Nothing changed | **16 s** (13–18) | **6.6 s** (5.2–17) | **4.5 s** (3.0–4.7) |
| One line edited | **14 s** (12–18) | **7.6 s** (7.1–22) | **4.3 s** (3.9–5.5) |
| Peak memory, from nothing | 3.3 GB | 2.7 GB | 2.7 GB |
| Worker size, gzipped | 1445 KiB | 360 KiB | – |
