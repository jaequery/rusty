[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

[Docs index](/docs)

Start

- [Getting started](/docs/getting-started)

Core

- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)
- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)
- [Navigation](/docs/navigation)
- [Islands](/docs/islands)
- [JS islands and npm](/docs/js-islands)

Build

- [Images](/docs/images)
- [Styling with Tailwind](/docs/styling)
- [Database](/docs/database)
- [Testing](/docs/testing)
- [Static generation](/docs/static-export)
- [Deploying](/docs/deploying)

Agents

- [Agent tooling](/docs/agent-tooling)
- [Error index](/docs/error-index)

Project

- [Benchmarks](/docs/benchmarks)

Docs · Project

# Benchmarks

How much faster and lighter is Rusty than Next.js? These are measurements, not estimates: two apps with the same five pages, run by one script in this repository (`bench/run.sh`), on the machine named below. Run it yourself to get numbers for your hardware.

## Results

Rusty 0.1.0 vs Next.js 16.4.6, measured 2026-12-21.

**Throughput and latency** (higher req/s and lower latency are better)

| Page | Rusty req/s | Next.js req/s | Rusty p50 / p99 ms | Next.js p50 / p99 ms | Throughput |
| --- | --- | --- | --- | --- | --- |
| Static page `/` | 22,640 | 1,052 | 1.97 / 6.53 | 43.0 / 91.4 | 22× Rusty |
| Dynamic page (1 SQLite row) `/items/42` | 2,967 | 295 | 15.1 / 45.6 | 165.8 / 244.2 | 10× Rusty |
| List of 100 rows `/list` | 1,635 | 165 | 27.6 / 68.3 | 299.3 / 1190.8 | 9.9× Rusty |
| Interactive widget `/counter` | 11,302 | 1,229 | 4.24 / 9.98 | 38.9 / 78.2 | 9.2× Rusty |
| JSON API (100 rows) `/api/items` | 2,414 | 581 | 19.9 / 43.1 | 82.4 / 177.1 | 4.2× Rusty |

**Server cost under load** (lower is better)

| Page | Rusty peak RSS MB | Next.js peak RSS MB | Rusty CPU µs/req | Next.js CPU µs/req | CPU per request |
| --- | --- | --- | --- | --- | --- |
| `/` | 10.3 | 405.0 | 65 | 1,026 | 16× Rusty |
| `/items/42` | 66.7 | 476.6 | 606 | 3,890 | 6.4× Rusty |
| `/list` | 75.0 | 501.7 | 1,022 | 7,219 | 7.1× Rusty |
| `/counter` | 101.8 | 508.1 | 219 | 867 | 4.0× Rusty |
| `/api/items` | 102.0 | 517.1 | 761 | 1,816 | 2.4× Rusty |

**Bytes shipped on first view** (HTML or JSON document, plus the scripts it loads; gzip level 6, KB; lower is better)

| Page | Rusty document | Next.js document | Rusty JS + WASM | Next.js JS | Total |
| --- | --- | --- | --- | --- | --- |
| `/` | 0.6 | 2.1 | 4.3 | 131.7 | 27× Rusty |
| `/items/42` | 0.5 | 2.1 | 4.3 | 131.7 | 28× Rusty |
| `/list` | 2.0 | 6.5 | 4.3 | 131.7 | 22× Rusty |
| `/counter` | 1.1 | 2.0 | 9.1 + 45.2 | 132.1 | 2.4× Rusty |
| `/api/items` | 1.4 | 1.4 | 0 | 0 | same |

**Startup and idle memory** (lower is better)

|  | Rusty | Next.js |  |
| --- | --- | --- | --- |
| Cold start to first 200 (ms, median) | 27.1 | 785.4 | 29× Rusty |
| Idle RSS after start (MB) | 10.3 | 188.8 | 18× Rusty |

Machine: GenuineIntel family 6 model 143, 4 cores, 16 GB, Debian GNU/Linux 12 (bookworm) (kernel 4.19.0-gvisor); v24.22.3, rustc 1.100.1 (20ddd0171 2026-11-25), oha 1.17.0. A cloud VM in a gVisor sandbox (Sapphire Rapids class): gVisor's user-space network stack and syscall overhead lower the absolute numbers for both apps; compare the ratios.

Method: 3 runs per page, each on a freshly started server; 3 s warmup then 10 s at 50 concurrent keep-alive connections; medians across runs. Server pinned to CPUs 0-1, load generator to 2-3. Cold start: median of 5 starts.

## Images

Images are usually the largest bytes on a page, and plain `<img>` tags send the same file to every screen. These numbers are for a page with one `<Image>` of `bench/hero.jpg`, a 1600×1000 JPEG of 379,927 bytes (371 KiB), with `sizes="(max-width: 720px) 100vw, 672px"`. `rusty build` wrote the copies (rav1e AVIF at speed 8 and quality 75), and headless Chromium loaded the page from `rusty start`.

| Visitor | `<Image>` sends | Bytes | vs. the original file |
| --- | --- | --- | --- |
| phone, 390 px wide, 1x | 640 px AVIF | 6,237 | 98% smaller |
| desktop, 672 px column, 1x | 750 px AVIF | 9,464 | 97% smaller |
| desktop, no AVIF or WebP support, 1x | 750 px JPEG | 37,992 | 90% smaller |
| phone, 390 px wide, 3x | 1200 px AVIF | 65,156 | 83% smaller |
| desktop, 672 px column, 2x | 1600 px AVIF | 219,885 | 42% smaller |

The first two rows are what the browser actually picked. The others follow from the same `srcset` and `sizes`. Every copy is a static file named by its content hash and cached for a year, and the page reserves the image's space from its `width` and `height`, so it causes no layout shift. The Next.js side of `bench/` has no image page, so this table compares against serving the original file rather than against `next/image`. Reproduce it by copying `bench/hero.jpg` into `public/` of a new app: `rusty build && ls -l .rusty/images`.

## Reading the numbers

- **Throughput and CPU.** Rusty serves 4× to 22× the requests per second and spends 2.4× to 16× less CPU per request. The gap is widest on pages Rusty renders from Rust alone (`/`, `/counter`), and narrowest on the JSON route. That route is mostly SQLite and JSON encoding, which Node does in native code too.
- **Next.js serves `/` and `/counter` from a prerendered file.** It renders pages that read no data at build time, by default. Rusty renders them on every request, unless the page sets `REVALIDATE` (see [Caching](/docs/caching)). The static-page row therefore compares Rusty rendering with Next.js serving a cached file.
- **Next.js's JavaScript buys features.** Its ~132 KB includes React and the App Router client (prefetching, client-side transitions). Rusty ships `/_rusty/nav.js` (about 4 KB) for client navigation on every page. It adds the island glue and WebAssembly only on pages with an island, so `/counter` is where the gap is smallest: 2.4×, with 45 KB of WASM for one counter.
- **Memory.** Rusty idles at about 10 MB and Next.js at about 190 MB. Peak RSS is measured per page, but the pages run in sequence on the same server, so later rows include memory kept from earlier ones (Rusty grows from 10 MB to about 100 MB over the run, Next.js from 405 MB to 517 MB).
- **Where Next.js wins.** On these five pages, nowhere: no row measured in its favour. The narrowest gaps are the JSON API (4.2× throughput, 2.4× CPU) and the bytes shipped for the island page (2.4×). The JSON document is the same size on both sides.
- **Cores.** Node runs JavaScript on one thread per process, and the Next.js server here is one process. Rusty's server uses every core it is given (two here). The CPU-per-request column factors that out: it is total CPU time divided by requests served. Running Next.js as a cluster of processes would raise its throughput, at the cost of its memory per process.
- **The machine.** The numbers above come from a cloud VM in a gVisor sandbox, whose user-space network stack slows every request on both sides. Absolute numbers on bare metal are higher. Trust the ratios more than the raw req/s.

## Dev loop

How long from saving a file to the dev server serving the new HTML? `bench/devloop.mjs` edits the `/` page of both bench apps while their dev servers run (`rusty dev`, `next dev`), and polls `GET /` until the new text appears.

Measured 2026-12-22 with `node bench/devloop.mjs` (runs per edit: 12 before, 21 after; median, min–max). Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); Node.js v24.22.3.

| Edit on `/` | Rusty, before | Rusty, after | Next.js 16 (`next dev`) |
| --- | --- | --- | --- |
| Markup: the `<h1>` text (Rusty: hot patch, no build) | **61 ms** (56–100) | **60 ms** (54–63) | **69 ms** (55–90) |
| Code: the page title in `metadata()` (Rusty: cargo build + restart) | **1459 ms** (1353–1794) | **1088 ms** (937–1304) | **66 ms** (60–104) |

Rusty's own step timing (`rusty dev --json`, medians):

- markup: classify 52 ms (50 ms debounce included) · patch 0 ms · first byte 0 ms
- code: classify 52 ms · build 935 ms · restart 32 ms · first byte 1 ms

The clock starts right before the file is written and stops when `GET /` returns the new text (polled every 5 ms, every 50 ms after the first 200), so it includes each tool's file watching and debounce.

- **Markup edits skip the compiler.** Changing text, a class or other static markup inside `view!` is hot-patched into the running app: `rusty dev` re-reads the file, checks that only literal markup changed, and sends the new strings to the app. There is no `cargo build` and no restart. Expressions, control flow, components and code outside `view!` still rebuild, and so does a save that mixes both kinds.
- **Code edits are a Rust build.** The page title lives in `metadata()`, Rust code, so `rusty dev` runs `cargo build` and restarts the app. The new template's lean dev profile (`debug = "line-tables-only"`) and `mold` (when installed) keep that short. This is the row where Next.js, which only re-bundles JavaScript, wins by a wide margin.
- **What changed between "before" and "after".** An edit of server code no longer rebuilds the islands and the JavaScript bundles, and no longer links the library file that only the Worker build needs. Passes of the two versions alternated on the same machine. When that shared machine was slower, the same edit took 2.9 s before and 1.7 s after.
- **Where the rest goes.** Of about 0.9 s of `cargo build`, linking the app's binary takes about half, compiling the app's own code about a quarter, and cargo with the route-table build script the rest.

## Build cost

Rust compiles the framework and every dependency on your machine; Next.js arrives as compiled JavaScript. `bench/build.mjs` measures what that costs. "Before" is Rusty before new apps left the image features off and before the build changes below. "From nothing" means no `target/`, `.rusty/` or `.next/`; downloads are not timed.

Measured 2026-12-22 (before) and 2026-12-22 (after) with `node bench/build.mjs` (median, min–max; every run is in `bench/results/build.json`). Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); worker-build 0.9.0; Node.js v24.22.3; Next.js 16.4.6.

The same five pages in both frameworks:

|  | Rusty, before | Rusty, after | Next.js 16.4.6 |
| --- | --- | --- | --- |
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
| --- | --- | --- |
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
| --- | --- | --- | --- |
| From nothing | **131 s** (128–299) | **98 s** (87–111) | **133 s** (97–166) |
| … of which cargo | **113 s** (109–266) | **92 s** (82–106) | **128 s** (92–158) |
| … of which wasm-opt | **8.8 s** (8.8–9.5) | **2.7 s** (2.6–3.0) | none |
| Nothing changed | **16 s** (13–18) | **6.6 s** (5.2–17) | **4.5 s** (3.0–4.7) |
| One line edited | **14 s** (12–18) | **7.6 s** (7.1–22) | **4.3 s** (3.9–5.5) |
| Peak memory, from nothing | 3.3 GB | 2.7 GB | 2.7 GB |
| Worker size, gzipped | 1445 KiB | 360 KiB | – |

- **Next.js wins the first build, clearly.** `next dev` answers in about 10 s and `next build` takes about 22 s; Rusty needs one to two and a half minutes for either, more memory and more disk. You pay that once per machine and after a dependency change.
- **Rebuilds are close.** With dependencies compiled, a production rebuild after a one-line edit takes a few seconds in both.
- **New apps no longer compile image crates they do not use.** The features `og` and `images` compile resvg, rav1e, libwebp and a TLS library. They are off in every template now, and [turned on in one step](/docs/images#turning-the-features-on). This is most of the difference in the second table and the Worker's size. The five-page app never used them, so its builds from nothing did not get faster: the two columns overlap, and in alternating `cargo build` runs the new version used about 10% less CPU time.
- **Unchanged builds do nothing.** Cargo used to compile the app again on every build of an app without `rusty.toml`.
- **`rusty preview` has its own build**, without size optimization, which makes repeated previews faster. From nothing it is no faster than the deploy build. `rusty build --target workers` still makes a fully optimized Worker.
- **The machine is noisy.** It is a shared cloud VM whose speed drifts by a factor of two or more, so the table shows ranges, and most passes of the two versions alternated. Trust large differences, not small ones.

## Method

The two apps are in `bench/rusty/` (Rusty from this checkout, release build, client navigation on) and `bench/next/` (Next.js 16.4.6, React 19.3.0, `next build` with `output: "standalone"`, served by `node server.js`). Both render the same markup, link the same stylesheet and read the same 100 rows (`bench/seed.sql`) from SQLite: `rusty::db` on one side, Node's built-in `node:sqlite` on the other. The data pages are `force-dynamic` in Next.js, so neither side caches them.

| Page | What it does |
| --- | --- |
| `/` | static: a heading, two paragraphs, a list of links |
| `/items/42` | reads one row by id |
| `/list` | reads 100 rows into a table |
| `/counter` | one interactive counter: a Rusty island (WebAssembly) / a React client component |
| `/api/items` | the 100 rows as JSON |

For each app, `bench/harness.mjs` measures:

1. **Cold start**: spawn the server and poll `GET /` every 2 ms until it answers 200. One start is not counted (it warms the file cache); the median of five follows. The memory 0.5 s after start is the idle RSS.
2. **Bytes shipped**: each page's document, then every JS and WASM file it loads on first view. Sizes are gzip level 6, computed by the harness so both sides are compressed alike. The stylesheet is the same on both sides and is not counted.
3. **Load**: three runs, each on a freshly started server. For each page there are 3 s of warmup, then 10 s of [oha](https://github.com/hatoo/oha) 1.17.0 at 50 keep-alive connections, uncompressed. During the measured window the harness samples the server's resident memory every 100 ms and reads its CPU time from `/proc`. Every number is the median of the three runs.

The server is pinned to half the CPUs and the load generator to the other half, so they do not compete. oha and `wasm-opt` are downloaded at pinned versions and checked against SHA-256. Every raw number, every run and the machine description are in `bench/results/latest.json`.

## Run it yourself

```sh
bench/run.sh                                              # about 10 minutes
RUNS=1 DURATION=3 WARMUP=1 COLD_STARTS=2 bench/run.sh     # a quick smoke run
```

The dev-loop table comes from a separate script:

```sh
node bench/devloop.mjs                    # Rusty and Next.js, 5 runs per edit
NEXT=0 node bench/devloop.mjs             # Rusty only
```

And the build-cost tables from a third, which takes about half an hour:

```sh
node bench/build.mjs                      # Rusty, the `rusty new` app and Next.js
```

It needs Linux, Node.js 22.13 or newer and a Rust toolchain. The settings (runs, duration, concurrency, CPU pinning) are in `bench/README.md`. It is not part of CI, because shared runners are too noisy to compare. The `bench` GitHub workflow runs it on demand and uploads the results.

[← Previous

Error index](/docs/error-index)

On this page

- [Results](#results)
- [Images](#images)
- [Reading the numbers](#reading-the-numbers)
- [Dev loop](#dev-loop)
- [Build cost](#build-cost)
- [Method](#method)
- [Run it yourself](#run-it-yourself)

Agents: request this page with Accept: text/markdown.

[rusty](/)

A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app.

Docs

- [Getting started](/docs/getting-started)
- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)

Build and ship

- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)

For agents

- [/llms.txt](/llms.txt) every doc, as an index
- [/docs/agent-tooling](/docs/agent-tooling) AGENTS.md, routes.json, doctor
- [/docs/error-index](/docs/error-index) every RUSTY-* code

MIT or Apache-2.0 Rendered on the server · client navigation in 4 KB of JS
