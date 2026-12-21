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

Docs · Build

# Styling with Tailwind

Rusty runs the official **Tailwind v4 standalone CLI** for you, so styling is 100% Tailwind-compatible with no Node.js toolchain. The CLI downloads one pinned version (4.3.5), verifies its SHA-256 checksum, caches it per user and runs it from `rusty dev` (`--watch`) and `rusty build` (`--minify`).

## Where styles live

- `app/globals.css` is the input. It is compiled to `/_rusty/globals.css`, which the root layout links.
- Use utility classes in `class="..."` attributes anywhere in `app/**/*.rs` and `src/**/*.rs`.
- Class names must appear literally in the source. Choose between complete strings with `if`/`match`; never concatenate fragments.

```css
/* app/globals.css */
@import "tailwindcss" source(none);

/* Where Tailwind looks for class names. */
@source "./";
@source "../src";

@theme {
  --font-sans: "Inter", ui-sans-serif, system-ui, sans-serif;
  --font-mono: "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
  --color-ink: #121211;
  --color-paper: #edece7;
  --color-accent: #e8553a;
  --breakpoint-desk: 56.25rem;   /* the desk: variant, 900px and up */
}
```

## Design tokens

Every token in `@theme` becomes utilities: `--color-accent` gives `bg-accent`, `text-accent`, `border-accent`; `--breakpoint-desk` gives the `desk:` variant. Keep tokens in this one block so a redesign is one edit.

## Fonts

Fonts are self-hosted in `public/fonts/` and declared with `@font-face` in `globals.css`. The minimal template ships Inter and JetBrains Mono (both under the SIL Open Font License) and preloads them from the root layout.

## Component CSS

For things utilities cannot express (a grain overlay, styles for rendered Markdown), add plain CSS under `@layer components` in `globals.css`. This site styles its docs that way: one `.doc` class in its `globals.css` covers every rendered Markdown element.

## Matching a site's look

`rusty capture <url>` saves a site's look as a reference: screenshots at 1440 px and 390 px, a layout outline, design tokens and a Tailwind `@theme` file, in `design/refs/<domain>/`. It never copies the site's text, images, logos or fonts, and it obeys `robots.txt`.

1. Look at `desktop.png` and `mobile.png`, and read `layout.md`.
2. Add `@import "../design/refs/example.com/theme.css";` after `@import "tailwindcss"` in `app/globals.css`.
3. Build one `#[component]` per section in `src/`, using the token utilities.
4. Fill it with your own content.

## Offline or pinned binaries

Set `RUSTY_TAILWIND_BIN` to use a local Tailwind binary (`RUSTY-E032` means the download failed), and `RUSTY_CACHE_DIR` to move the cache.

[← Previous

Images](/docs/images)
[Next →

Database](/docs/database)

On this page

- [Where styles live](#where-styles-live)
- [Design tokens](#design-tokens)
- [Fonts](#fonts)
- [Component CSS](#component-css)
- [Matching a site's look](#matching-a-site-s-look)
- [Offline or pinned binaries](#offline-or-pinned-binaries)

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
