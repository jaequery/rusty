# Rusty's site (`site/`)

Code: `site/` (a workspace member, `rusty-site`): `app/` routes, `content/docs/*.md` (the docs),
`src/content.rs` (doc index, Markdown → HTML), `src/home.rs`, `src/seo.rs`, `app/llms.txt`, `public/og/`.
See `site/AGENTS.md`.

The site is a real Rusty app, so drive it directly instead of `launch.sh`:

```sh
cargo build -p rusty-cli
cd site && nohup ../target/debug/rusty dev --port 3000 > /tmp/site-dev.log 2>&1 &
# wait until: curl -s -o /dev/null -w '%{http_code}' localhost:3000/   → 200
```

| Action | Expected state |
|---|---|
| `curl` `/`, `/docs`, `/templates`, `/changelog` and `/docs/<slug>` for every `site/content/docs/*.md` | 200 each; `/docs/nope` → 404 (the site's `not_found.rs`) |
| `curl -s $URL/llms.txt` | the generated index, then a `## Rusty docs` section with one `- [Title](/docs/<slug>)` line per doc |
| `curl -sI -H 'Accept: text/markdown' $URL/docs/routing` | `content-type: text/markdown`; the body has `# Routing` and its `##` headings |
| `curl -s $URL/docs/routing \| grep og:` | `og:title`, `og:description`, `og:image` = `http://localhost:3000/og/docs.jpg` (200) |
| `curl -s $URL/docs/error-index \| grep -c 'id="rusty-'` | one anchor per entry in `rusty_build::errors::ERRORS` |
| Home page | the hero diagram lists the site's own `app/` files and routes, joined by glowing strands |
| Add `content/docs/x.md` + a `doc!` line in `src/content.rs` | `/docs/x` is 200 and shows in the sidebar (add it to `app/llms.txt` too) |
| `rusty build --target workers` then `rusty preview --target workers --port 8787` in `site/` | `/`, `/docs/routing`, `/og/home.jpg`, `/_rusty/globals.css` → 200 from wrangler |

Screenshots:

```sh
npx playwright screenshot --viewport-size=1280,900 --wait-for-timeout=800 $URL/ home.png
npx playwright screenshot --viewport-size=1280,900 --wait-for-timeout=800 $URL/docs/routing docs.png
```

`rusty dev` does not watch `content/`: after editing a Markdown file, touch a file in `src/` to rebuild.
