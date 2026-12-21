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

Images are usually the largest bytes on a page, and plain `<img>` tags send the same file to every screen. These numbers are for the minimal template's `/images` page: one `<Image>` of `public/images/hero.jpg`, a 1600×1000 JPEG of 379,927 bytes (371 KiB), with `sizes="(max-width: 720px) 100vw, 672px"`. `rusty build` wrote the copies (rav1e AVIF at speed 8 and quality 75), and headless Chromium loaded the page from `rusty start`.

| Visitor | `<Image>` sends | Bytes | vs. the original file |
| --- | --- | --- | --- |
| phone, 390 px wide, 1x | 640 px AVIF | 6,237 | 98% smaller |
| desktop, 672 px column, 1x | 750 px AVIF | 9,464 | 97% smaller |
| desktop, no AVIF or WebP support, 1x | 750 px JPEG | 37,992 | 90% smaller |
| phone, 390 px wide, 3x | 1200 px AVIF | 65,156 | 83% smaller |
| desktop, 672 px column, 2x | 1600 px AVIF | 219,885 | 42% smaller |

The first two rows are what the browser actually picked. The others follow from the same `srcset` and `sizes`. Every copy is a static file named by its content hash and cached for a year, and the page reserves the image's space from its `width` and `height`, so it causes no layout shift. The Next.js side of `bench/` has no image page, so this table compares against serving the original file rather than against `next/image`. Reproduce it with `rusty new demo && cd demo && rusty build && ls -l .rusty/images`.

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

Measured 2026-12-21 with `node bench/devloop.mjs` (5 runs per edit; median, min–max). Machine: unknown (4 CPUs, 16 GB), Linux 4.19.0-gvisor x64; rustc 1.100.1 (20ddd0171 2026-11-25); Node.js v24.22.3.

| Edit on `/` | Rusty (`rusty dev`) | Next.js 16 (`next dev`) |
| --- | --- | --- |
| Markup: the `<h1>` text (Rusty: hot patch, no build) | **63 ms** (59–89) | **78 ms** (67–149) |
| Code: the page title in `metadata()` (Rusty: cargo build + restart) | **3279 ms** (1752–7978) | **88 ms** (77–116) |

Rusty's own step timing (`rusty dev --json`, medians):

- markup: classify 52 ms (50 ms debounce included) · patch 1 ms · first byte 1 ms
- code: classify 54 ms · build 3114 ms · restart 35 ms · first byte 3 ms

The clock starts right before the file is written and stops when `GET /` returns the new text (polled every 5 ms), so it includes each tool's file watching and debounce.

- **Markup edits skip the compiler.** Changing text, a class or other static markup inside `view!` is hot-patched into the running app: `rusty dev` re-reads the file, checks that only literal markup changed, and sends the new strings to the app. There is no `cargo build` and no restart. Expressions, control flow, components and code outside `view!` still rebuild, and so does a save that mixes both kinds.
- **Code edits are a Rust build.** The page title lives in `metadata()`, Rust code, so `rusty dev` runs `cargo build` and restarts the app. The new template's lean dev profile (`debug = "line-tables-only"`) and `mold` (when installed) keep that short. This is the row where Next.js, which only re-bundles JavaScript, can win.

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

It needs Linux, Node.js 22.13 or newer and a Rust toolchain. The settings (runs, duration, concurrency, CPU pinning) are in `bench/README.md`. It is not part of CI, because shared runners are too noisy to compare. The `bench` GitHub workflow runs it on demand and uploads the results.

[← Previous

Error index](/docs/error-index)

On this page

- [Results](#results)
- [Images](#images)
- [Reading the numbers](#reading-the-numbers)
- [Dev loop](#dev-loop)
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
