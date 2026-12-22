# Benchmarks

How much faster and lighter is Rusty than Next.js? These are measurements, not estimates: two apps with the same five pages, run by one script in this repository (`bench/run.sh`), on the machine named below. Run it yourself to get numbers for your hardware.

## Results

<!-- bench-results -->

## Images

Images are usually the largest bytes on a page, and plain `<img>` tags send the same file to every screen. These numbers are for a page with one `<Image>` of `bench/hero.jpg`, a 1600×1000 JPEG of 379,927 bytes (371 KiB), with `sizes="(max-width: 720px) 100vw, 672px"`. `rusty build` wrote the copies (rav1e AVIF at speed 8 and quality 75), and headless Chromium loaded the page from `rusty start`.

| Visitor | `<Image>` sends | Bytes | vs. the original file |
|---|---|---|---|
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

<!-- devloop-results -->

- **Markup edits skip the compiler.** Changing text, a class or other static markup inside `view!` is hot-patched into the running app: `rusty dev` re-reads the file, checks that only literal markup changed, and sends the new strings to the app. There is no `cargo build` and no restart. Expressions, control flow, components and code outside `view!` still rebuild, and so does a save that mixes both kinds.
- **Code edits are a Rust build.** The page title lives in `metadata()`, Rust code, so `rusty dev` runs `cargo build` and restarts the app. The new template's lean dev profile (`debug = "line-tables-only"`) and `mold` (when installed) keep that short. This is the row where Next.js, which only re-bundles JavaScript, wins by a wide margin.
- **What changed between "before" and "after".** An edit of server code no longer rebuilds the islands and the JavaScript bundles, and no longer links the library file that only the Worker build needs. Passes of the two versions alternated on the same machine. When that shared machine was slower, the same edit took 2.9 s before and 1.7 s after.
- **Where the rest goes.** Of about 0.9 s of `cargo build`, linking the app's binary takes about half, compiling the app's own code about a quarter, and cargo with the route-table build script the rest.

## Build cost

Rust compiles the framework and every dependency on your machine; Next.js arrives as compiled JavaScript. `bench/build.mjs` measures what that costs. "Before" is Rusty before new apps left the image features off and before the build changes below. "From nothing" means no `target/`, `.rusty/` or `.next/`; downloads are not timed.

<!-- build-results -->

- **Next.js wins the first build, clearly.** `next dev` answers in about 10 s and `next build` takes about 22 s; Rusty needs one to two and a half minutes for either, more memory and more disk. You pay that once per machine and after a dependency change.
- **Rebuilds are close.** With dependencies compiled, a production rebuild after a one-line edit takes a few seconds in both.
- **New apps no longer compile image crates they do not use.** The features `og` and `images` compile resvg, rav1e, libwebp and a TLS library. They are off in every template now, and [turned on in one step](/docs/images#turning-the-features-on). This is most of the difference in the second table and the Worker's size. The five-page app never used them, so its builds from nothing did not get faster: the two columns overlap, and in alternating `cargo build` runs the new version used about 10% less CPU time.
- **Unchanged builds do nothing.** Cargo used to compile the app again on every build of an app without `rusty.toml`.
- **`rusty preview` has its own build**, without size optimization, which makes repeated previews faster. From nothing it is no faster than the deploy build. `rusty build --target workers` still makes a fully optimized Worker.
- **The machine is noisy.** It is a shared cloud VM whose speed drifts by a factor of two or more, so the table shows ranges, and most passes of the two versions alternated. Trust large differences, not small ones.

## Method

The two apps are in `bench/rusty/` (Rusty from this checkout, release build, client navigation on) and `bench/next/` (Next.js 16.4.6, React 19.3.0, `next build` with `output: "standalone"`, served by `node server.js`). Both render the same markup, link the same stylesheet and read the same 100 rows (`bench/seed.sql`) from SQLite: `rusty::db` on one side, Node's built-in `node:sqlite` on the other. The data pages are `force-dynamic` in Next.js, so neither side caches them.

| Page | What it does |
|---|---|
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
