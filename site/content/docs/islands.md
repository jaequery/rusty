# Islands

> **Status: in progress for v1.** This page describes the decided design. Today every Rusty page is rendered on the server and ships no client JavaScript; the hydration API is not in a released build yet.

Rusty v1 renders on the server. Islands add interactivity where a page needs it: a component is compiled to WebAssembly and hydrated in the browser, while the rest of the page stays plain HTML.

## The decided design

- **Opt-in per component.** An interactive component is marked as an island. Everything else stays server-only, with no WebAssembly shipped for it.
- **Same `view!` markup.** An island is written with the same `view!` macro and `#[component]` functions as the rest of the app, so its first render is ordinary server HTML.
- **Hydrated in place.** The browser loads the island's WebAssembly and attaches to the server-rendered markup instead of re-rendering the page.
- **Works without JavaScript.** Before (or without) hydration the island is still the server-rendered HTML.

## Today

- Pages ship no client JavaScript of their own. Rusty adds one small module for [client navigation](/docs/navigation) and the small swap script for out-of-order [streaming](/docs/streaming).
- Forms and links work without JavaScript: post to an API route and redirect with `Response::redirect`.
- If you need a script now, put it in `public/` and load it from your layout with `<script src="/app.js" defer></script>`.
