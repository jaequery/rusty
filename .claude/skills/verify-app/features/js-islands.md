# JS islands and npm packages

The minimal template ships `js/chart.ts` (Chart.js from npm, `package.json` + `package-lock.json`) and
`/chart`, which mounts it with `<JsIsland module="chart" props={..}>`. JS islands need a real browser
to prove: `curl` only shows the server HTML.

## Dev

After `launch.sh`, `dev.log` shows `npm ci` (first run) and the esbuild download (first run per machine).

```sh
ls $APP/.rusty/js                                  # chart.js, manifest.json, manifest.dev.json
curl -s $URL/chart | grep -o '<rusty-js[^>]*>'     # data-module="chart" data-props="{…escaped…}"
curl -s $URL/chart | grep -c data-rusty-js         # 1: the JS loader
curl -s $URL/ | grep -c '/_rusty/js/\|data-rusty-js'   # 0: no JS on pages without a JS island
curl -sI $URL/_rusty/js/chart.js                   # 200 text/javascript, cache-control: no-cache
```

In a browser (Playwright: see SKILL.md), `/chart` must draw a `<canvas>` inside `<rusty-js>` with
non-blank pixels, and the fallback `<p>` must be gone. Then:

- **Live reload:** change `backgroundColor` in `$APP/js/chart.ts`. `dev.log` prints
  `Edited js/chart.ts → bundled in N ms` (no Rust rebuild) and the page reloads with the new colour.
- **Overlay:** add a syntax error. The page shows `[RUSTY-E105] js/ did not bundle` with
  `js/chart.ts:LINE:COL`; fixing it reloads the chart.
- **Lazy loading:** with a viewport shorter than the element's top minus 200 px, no
  `/_rusty/js/` request happens until you scroll.
- The console must have no `RUSTY-H007`/`RUSTY-H008`.

## Release, Workers, packages

```sh
cd $APP && rusty build          # "bundled js/ → .rusty/js/ (1 entry: chart-<HASH>.js; …)"
rusty start --port 3200 &       # GET /_rusty/js/chart-<HASH>.js: 200, immutable cache
printf 'const a b = 1;\n' >> js/chart.ts && rusty build --json   # RUSTY-E105, file js/chart.ts, line
rusty build --target workers    # .rusty/workers/assets/_rusty/js/chart-<HASH>.js
rusty preview --target workers  # /chart draws the chart on wrangler dev
rusty add dayjs && rusty remove dayjs                  # package.json + package-lock.json updated
env PATH=/usr/bin:/bin rusty add left-pad              # RUSTY-E100 when no npm/pnpm/bun
rusty doctor --json             # checks "esbuild" (checksum verified) and "packages" (npm …)
```
