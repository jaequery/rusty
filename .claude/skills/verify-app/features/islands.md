# Islands (WASM hydration)

Code: `crates/rusty/src/{island,fiber,reconcile,reactive}.rs`, `crates/rusty-macros/src/island.rs`, `on:` handling in
`crates/rusty-macros/src/view.rs`, and `crates/rusty-cli/src/islands.rs` (the WASM build).
Tests: `crates/rusty/tests/island.rs` (`cargo test -p rusty --test island`).
Template: `src/islands.rs` (`Counter`) and `app/counter/page.rs` (`/counter`).

Needs `rustup target add wasm32-unknown-unknown`. The first `rusty dev` downloads wasm-bindgen into the
cache (`warn` in doctor until then). `curl` only shows the server HTML, so interactivity needs a browser.

| Action | Expected state |
|---|---|
| `cargo test -p rusty --test island` and `cargo test -p rusty --lib reconcile` | all pass: `data-props` escaping, deterministic `data-rh="N.M"` / `<!--rc:N-->` markers, hooks, batching, keyed components, `RUSTY-H009/H010/H011`; the DOM diff |
| `rusty dev`, then `ls $APP/.rusty/islands/` | `rusty_islands-<hash>.js`, `rusty_islands-<hash>.wasm`, `manifest.json` |
| `curl -s $URL/counter \| grep -o '<rusty-island[^>]*>'` | `<rusty-island data-island="Counter" data-props="{&quot;start&quot;:0}" style="display:contents">` |
| `curl -s $URL/counter \| grep -c 'data-rusty-islands'` | `1`: the loader is on pages with islands |
| `curl -s $URL/ \| grep -o '<script[^>]*>'` | `<script type="module" src="/_rusty/nav.js?v=…" data-rusty-nav>` (client navigation) and `<script data-rusty-dev>` (added by `rusty dev`); no `data-rusty-islands` |
| Browser: open `/counter`, wait for `rusty-island[data-hydrated]`, click `+` ten times | the count reads `10` and the size label (plain `if` in the body) `big`; the network shows the `.js` and `.wasm` from `/_rusty/islands/`; no console errors |
| Todo list on `/counter`: focus a row's text input, set the caret, then `el.click()` another row's "Move up" from JS (keeps focus) | the rows reorder as the same DOM nodes; focus and caret stay in the input; console logs `todos: N left` and `todos: cleanup (…)` when the count changes |
| Add an island with two `use_state` setters in one handler and a `use_ref` render counter | one click = one re-render |
| Add an island with a hook inside `if` and toggle it | console: `[RUSTY-H009] component <Name> changed the order of its hooks …` |
| Make the island render differently in the browser (e.g. text from `cfg!(target_arch = "wasm32")`) | console: `[RUSTY-H001] hydration mismatch in island <Name> at …` with both HTML versions; the island gets `data-rusty-mismatch`, is patched to the browser render and still works |
| `rusty build` | prints `built islands → .rusty/islands/rusty_islands-<hash>.wasm (<size>…)`; then `rusty start` serves the assets with `cache-control: public, max-age=31536000, immutable` |

Browser check with Playwright (install it in a scratch directory: `npm i playwright && npx playwright
install chromium`). `<rusty-island>` is `display: contents`, so wait for it as `attached`, not visible:

```js
// node click.js  (run from the directory where playwright is installed)
const { chromium } = require('playwright');
(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage();
  page.on('console', m => console.log('console', m.type(), m.text()));
  await page.goto('http://localhost:3000/counter');
  await page.waitForSelector('rusty-island[data-hydrated]', { state: 'attached', timeout: 15000 });
  for (let i = 0; i < 10; i++) await page.getByLabel('Increment').click();
  console.log('count =', await page.locator('[data-testid=count]').innerText()); // 10
  console.log('size =', await page.locator('[data-testid=size]').textContent()); // big
  await page.screenshot({ path: process.env.VERIFY_DIR + '/counter.png' });
  await browser.close();
})();
```

Report the WASM size `rusty build` prints (and `gzip -9c <wasm> | wc -c` for the transfer size).
