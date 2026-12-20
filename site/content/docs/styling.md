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
