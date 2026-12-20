# Welcome page (design C2)

Code: `crates/rusty-cli/templates/minimal/app/page.rs`, `.../src/welcome.rs`, `.../app/layout.rs`,
`.../app/globals.css`, `.../public/fonts/`.

| Action | Expected state |
|---|---|
| `curl -s $URL/` | 200. Contains `Files in.`, the file tree rows (`app/`, `page.rs`, `api/hello/`, `route.rs`, `public/`), the live routes (`>/<`, `>/api/hello<`) and the "For agents" table, all as HTML text. |
| `curl -s $URL/ \| grep -c '<script'` | 1 under `rusty dev` (the reload script). 0 under `rusty start`. |
| Add `app/blog/[slug]/page.rs` | after the reload: `/blog/:slug` in the route list, `blog/[slug]/` in the tree, and the dev panel says `Added app/blog/[slug]/page.rs. Route /blog/:slug is live.` |
| Screenshot at 1280×900 (see SKILL.md) | matches the design: near-black grain, uppercase Inter headline, JetBrains Mono labels, `#E8553A` glow strands from route files to routes, underlined "READ AGENTS.MD" |
| Screenshot at 390 px wide (`--viewport-size=390,844 --full-page`) | a single column; no strands |
| `curl -s -o /dev/null -w '%{http_code} %{content_type}' $URL/fonts/inter-latin.woff2` | `200 font/woff2` (self-hosted) |
