# Welcome page (Hello World)

Code: `crates/rusty-cli/templates/minimal/app/page.rs`, `.../app/layout.rs`,
`.../app/globals.css`, `.../public/fonts/`.

| Action | Expected state |
|---|---|
| `curl -s $URL/` | 200. Contains `Hello, world!`, the hint `Edit <code …>app/page.rs</code> and save`, and links `href="/counter"`, `href="/chart"`, `href="/AGENTS.md"`. |
| `curl -s $URL/ \| grep -c '<script'` | 2 under `rusty dev` (the reload script and `/_rusty/nav.js`). 1 under `rusty start` (`/_rusty/nav.js` only). |
| Add `app/blog/[slug]/page.rs` | after the reload, `/blog/hello` is 200 and `rusty routes` lists `/blog/:slug` |
| Screenshot at 1280×900 (see SKILL.md) | centred on the near-black grain: a large Inter "Hello, world!", a muted hint with `app/page.rs` in `#E8553A` JetBrains Mono, and a row of small mono links (`/counter`, `/chart`, `AGENTS.md`) |
| Screenshot at 390 px wide (`--viewport-size=390,844 --full-page`) | the same centred column, nothing overflowing |
| `curl -s -o /dev/null -w '%{http_code} %{content_type}' $URL/fonts/inter-latin.woff2` | `200 font/woff2` (self-hosted) |
