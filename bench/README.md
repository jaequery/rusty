# Benchmarks: Rusty vs Next.js

Two apps with the same five pages, measured the same way by one script. The latest results
are in [`results/latest.md`](results/latest.md) (tables) and
[`results/latest.json`](results/latest.json) (every number, every run, the machine). They are
published on the docs site at `/docs/benchmarks` (`site/content/docs/benchmarks.md`).

```sh
bench/run.sh                                              # full run, about 10 minutes
RUNS=1 DURATION=3 WARMUP=1 COLD_STARTS=2 bench/run.sh     # quick smoke run
```

Linux only (x86_64 or aarch64). It needs Node.js 22.13 or newer (for `node:sqlite`), a Rust
toolchain, and network access the first time. It is not run in CI: shared runners are too
noisy to compare against. The `bench` GitHub workflow runs it on demand
(`workflow_dispatch`) and uploads the results as an artifact.

## The apps

| Page | `rusty/` | `next/` |
|---|---|---|
| `/` static page | `app/page.rs`, rendered per request | `app/page.jsx`, prerendered at build time (Next.js default) |
| `/items/42` one SQLite row | `app/items/[id]/page.rs`, `rusty::db` | `app/items/[id]/page.jsx`, `node:sqlite`, `force-dynamic` |
| `/list` 100 rows in a table | `app/list/page.rs` | `app/list/page.jsx`, `force-dynamic` |
| `/counter` interactive widget | `#[island]` in `src/islands.rs` (WebAssembly) | `"use client"` component (React) |
| `/api/items` JSON (100 rows) | `app/api/items/route.rs` | `app/api/items/route.js`, `force-dynamic` |

Both render the same markup with the same layout, link the same `style.css` and read the
same data (`seed.sql`, loaded into a fresh SQLite file per app). Each framework keeps its
production defaults: Rusty's release build with client navigation on, Next.js 16
(`next build`, Turbopack, `output: "standalone"`, served by `node server.js`). Next.js
prerenders pages that read no data (`/` and `/counter`), so those compare Rusty's per-request
render with Next.js serving a cached file. Neither app caches the data pages.

## What is measured

For each app, `harness.mjs`:

1. **Cold start**: spawns the server and polls `GET /` every 2 ms until it answers 200. One
   uncounted start first (warms the OS file cache), then the median of `COLD_STARTS` (5).
   The resident memory 0.5 s after each start is the **idle RSS**.
2. **Bytes shipped**: fetches each page uncompressed, then every JS and WASM file it loads
   on first view (`<script src>` except `nomodule`, script preloads, and framework asset
   paths named in inline scripts: Rusty's island glue and `.wasm`, Next.js chunks). Sizes
   are gzip level 6, computed by the harness so both sides are compressed alike. CSS is the
   same file on both sides and is not counted.
3. **Load**: for each of `RUNS` (3) runs, a fresh server; for each page, `WARMUP` (3 s) of
   load, then `DURATION` (10 s) with [oha](https://github.com/hatoo/oha) 1.17.0 at
   `CONCURRENCY` (50) keep-alive connections, `accept-encoding: identity` (Rusty leaves
   compression to the proxy in front of it; Next.js would gzip every response itself).
   During the measured window it samples the server's resident memory (VmRSS of the whole
   process tree) every 100 ms for **peak RSS**, and reads its user + system CPU time from
   `/proc` before and after for **CPU per request**. Requests/s and p50/p99 latency come
   from oha. Every number reported is the median across runs.

With 4 or more CPUs, the server is pinned to the first half and oha to the second half
(`taskset`), so the load generator does not steal the server's CPU. Set `SERVER_CPUS` and
`LOAD_CPUS` (taskset lists; empty to not pin) to choose.

## Settings

| Variable | Default | |
|---|---|---|
| `RUNS` | 3 | measured runs per page (fresh server each) |
| `DURATION` | 10 | seconds of measured load per page and run |
| `WARMUP` | 3 | seconds of load before each measurement |
| `CONCURRENCY` | 50 | open connections |
| `COLD_STARTS` | 5 | counted cold starts |
| `SERVER_CPUS`, `LOAD_CPUS` | halves of the machine | CPU pinning |
| `OHA` | downloaded | path to your own oha |
| `OUT` | `bench/results` | where `latest.json` and `latest.md` go |
| `MACHINE_NOTES` | | free text added to the machine line |
| `BENCH_PORT` | 4600 | port the servers listen on |

Pinned tools: oha 1.17.0 and binaryen (`wasm-opt`, for the islands WASM) version 134.a are
downloaded into `bench/.tools/` and checked against SHA-256 in `run.sh`. Next.js 16.4.6 and
React 19.3.0 are pinned in `next/package.json` and `next/package-lock.json`. The Rusty app
uses the framework from this checkout (`path` dependencies).

## Dev loop

`devloop.mjs` measures the edit → see loop instead of serving: how long from saving a file to
the dev server serving the updated HTML. It copies `rusty/` and `next/` to a scratch directory
(the Rusty copy depends on this checkout's crates by absolute path), starts `rusty dev --json`
and `next dev`, and for each of `RUNS` (9) runs makes two edits to `/`, timing each until
`GET /` (polled every `POLL_MS`, 5 ms) contains the new text:

| Edit | `rusty/app/page.rs` | `next/app/page.jsx` |
|---|---|---|
| markup | the `<h1>` text inside `view!`: hot-patched, no cargo build | the `<h1>` JSX text |
| code | the title in `metadata()`: Rust outside `view!`, so `cargo build` + restart | the `metadata` title |

```sh
node bench/devloop.mjs                 # writes results/devloop.json and results/devloop.md
NEXT=0 node bench/devloop.mjs          # Rusty only
WORK=/tmp/devloop node bench/devloop.mjs   # reuse a scratch dir (skips the first cargo build and npm ci)
```

Rusty's step timing from the `--json` `build` events (`classify_ms`, `patch_ms`, `build_ms`,
`restart_ms`, `first_byte_ms`) is kept per run in `devloop.json`. `rusty/Cargo.toml` uses the dev
profile `rusty new` writes. Install `mold` to measure with it (`rusty dev` then links through
`mold -run`; the machine line names it).

A baseline to compare with comes from an older checkout and stays in the results as "before":

```sh
git worktree add /tmp/older <commit>
LABEL=before RUSTY_CHECKOUT=/tmp/older node bench/devloop.mjs
```

## Build cost

`build.mjs` measures what building costs, one command for all of it:

```sh
node bench/build.mjs                       # writes results/build.json and results/build.md
LABEL=before RUSTY_CHECKOUT=/tmp/older node bench/build.mjs    # the "before" columns
COLD_RUNS=1 WARM_RUNS=1 ONLY=starter node bench/build.mjs      # a quick look at one app
```

It builds three apps in a scratch directory: `rusty/` and `next/` (the same five pages) and
`starter`, what `rusty new` writes. For each:

| Step | What is timed |
|---|---|
| first dev build | `rusty dev` / `next dev` with nothing built, until `GET /` answers with the page |
| production build | `rusty build` / `next build` from nothing, again with no change, and after one edit of a page title |
| Worker build (`starter`) | `rusty build --target workers` the same three ways, and the quick build `rusty preview` serves (`--preview`) |

- **From nothing** means without `target/`, `.rusty/` or `.next/`. Downloads are not timed: `npm ci`,
  `cargo fetch` and one untimed build (which fetches Tailwind, esbuild, wasm-bindgen and wasm-opt) run first,
  and the timed Rust builds run with `CARGO_NET_OFFLINE=true`. The OS file cache is warm on both sides.
- **Memory** is the peak of the resident memory of the whole process tree, sampled every 100 ms from `/proc`.
  Pages shared by several processes count once per process, on both sides.
- **cargo and wasm-opt** times are how long a process of that name was running, from the same samples.
- **Disk** is what the build wrote plus `node_modules`. The crates in `~/.cargo/registry` are not counted.

It is Linux only and takes about half an hour. On a machine whose speed drifts, alternate short passes of the two
checkouts with `APPEND=1` (`COLD_RUNS=1 WARM_RUNS=0`, or `COLD_RUNS=0 WARM_RUNS=2`), which adds runs to the recorded ones. Run nothing
else on the machine meanwhile. The settings are at the top of the script.

## Publishing

`site/content/docs/benchmarks.md` includes `results/latest.md` at the
`<!-- bench-results -->` marker, `results/devloop.md` at `<!-- devloop-results -->` and
`results/build.md` at `<!-- build-results -->`. After a run you want to publish: commit `results/`, update
the prose in that doc if a conclusion changed, and re-export the site
(`scripts/export-site.sh`).
