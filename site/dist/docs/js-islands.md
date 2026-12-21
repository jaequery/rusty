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

Docs · Core

# JS islands and npm packages

Rusty renders pages on the server in Rust. When a page needs a browser library from npm (a chart, a map, a rich-text editor, a date picker, an animation library), write a **JS island**: a JavaScript or TypeScript module in `js/` that mounts itself on a server-rendered element. Server-side Node packages are out of scope: the server is Rust, and npm code runs only in the browser.

## Add a package

```sh
rusty add chart.js            # or chart.js@4.6.3, several at once, scoped names
rusty remove chart.js
```

`rusty add` runs your package manager (npm, pnpm or bun: the one whose lockfile the project has, else the first one installed; `RUSTY_PACKAGE_MANAGER` to choose) and updates `package.json` and the lockfile. Commit both. Without any package manager it stops with `RUSTY-E100`.

## Write an entry

Every `js/<name>.{js,mjs,jsx,ts,tsx}` is an entry, mounted as `module="<name>"`. It exports `mount(el, props)`:

```ts
// js/chart.ts
import { Chart, BarController, BarElement, CategoryScale, LinearScale } from "chart.js";
Chart.register(BarController, BarElement, CategoryScale, LinearScale);

export function mount(el: HTMLElement, props: { labels: string[]; values: number[] }) {
  const canvas = document.createElement("canvas");
  el.replaceChildren(canvas);
  const chart = new Chart(canvas, {
    type: "bar",
    data: { labels: props.labels, datasets: [{ data: props.values }] },
  });
  return () => chart.destroy(); // optional cleanup
}
```

Files whose name starts with `_` (`js/_format.ts`) are shared modules, not entries.

## Mount it from a page

```rust
use rusty::prelude::*;

#[derive(rusty::serde::Serialize)]
#[serde(crate = "rusty::serde")]
struct ChartProps { labels: Vec<String>, values: Vec<u32> }

pub fn page() -> View {
    let props = ChartProps { labels: vec!["Mon".into(), "Tue".into()], values: vec![3, 5] };
    view! {
        <JsIsland module="chart" props={props} class="h-64">
            <p>"Loading the chart…"</p>
        </JsIsland>
    }
}
```

That renders `<rusty-js data-module="chart" data-props="{…}" class="h-64" style="display:block">` with the children as the server-rendered fallback. Props are any `Serialize` value; they are serialized with serde and escaped exactly like island props.

## What the browser gets

- **Pages without a JS island get no JS island code.** A page that renders one gets a small module loader before `</body>` (streamed pages too).
- **Client navigation:** when a link swaps the page in place, JS islands in the removed content are unmounted and those in the new content are mounted.
- When an element comes within 200 px of the viewport, the loader imports its module from `/_rusty/js/` and calls `mount(el, props)`. CSS the module imports (`import "leaflet/dist/leaflet.css"`) is bundled into a stylesheet that is linked first.
- For client-side navigation, `window.rustyJs.unmount(root)` runs each mounted module's `unmount(el)` export and cleanup function, and `window.rustyJs.mount(root)` mounts new content.
- Errors appear in the browser console: `RUSTY-H007` (module missing, not bundled, or no `mount` export) and `RUSTY-H008` (`mount` threw).

## Bundling

Rusty bundles with a **pinned esbuild**, downloaded once into your user cache from the npm registry and checked against its SHA-256 before it runs. No Node.js is needed to bundle (only a package manager to install packages).

|  | Output in `.rusty/js/` |
| --- | --- |
| `rusty dev` | `<name>.js` with inline source maps. Every change in `js/`, `package.json` or the lockfile re-bundles and reloads the page; errors show in the browser overlay as `RUSTY-E105` with the file and line. |
| `rusty build` | minified `<name>-<hash>.js`, shared code in `chunks/`, imported CSS and files content-hashed, plus `manifest.json`. |

The bundles are served at `/_rusty/js/` by the native server (cached forever outside `rusty dev`), copied into the Workers static assets by `rusty build --target workers`, and built by the generated `Dockerfile` (an `esbuild` stage and a `node` stage that runs `npm ci`).

## Lockfiles and supply chain

- Builds install exactly what the committed lockfile says (`npm ci`, `pnpm install --frozen-lockfile`, `bun install --frozen-lockfile`) whenever `node_modules/` is missing or older than the lockfile.
- Rusty never contacts the npm registry itself, except to download the pinned esbuild tarball, and it passes no extra flags to your package manager: install scripts run only as its defaults allow.
- `rusty doctor` reports the esbuild binary (`esbuild`) and the package manager (`packages`).

## JS islands or `#[island]`?

Use an [`#[island]`](/docs/islands) for interactivity written in Rust (signals, events, the same `view!` code on both sides). Use a JS island to reach the npm ecosystem. A page can use both.

[← Previous

Islands](/docs/islands)
[Next →

Images](/docs/images)

On this page

- [Add a package](#add-a-package)
- [Write an entry](#write-an-entry)
- [Mount it from a page](#mount-it-from-a-page)
- [What the browser gets](#what-the-browser-gets)
- [Bundling](#bundling)
- [Lockfiles and supply chain](#lockfiles-and-supply-chain)
- [JS islands or #[island]?](#js-islands-or-island)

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
