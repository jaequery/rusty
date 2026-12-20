# Tailwind v4

Code: `crates/rusty-cli/src/tailwind.rs` (pinned `VERSION`, per-platform SHA-256 `CHECKSUMS`, cache,
`--watch`/`--minify`). Input `app/globals.css`, output `.rusty/globals.css`, served at `/_rusty/globals.css`.

| Action | Expected state |
|---|---|
| First `rusty dev` with an empty cache | `dev.log`: `downloading Tailwind CSS v4.x.y (...) into <cache>/tailwindcss/v4.x.y`. Binary saved there. |
| `sha256sum <cache>/tailwindcss/v*/tailwindcss-*` | equals the entry in `CHECKSUMS` for this platform |
| `curl -s $URL/_rusty/globals.css \| grep -o '\.uppercase'` | found: utilities used in `app/**/*.rs` and `src/**/*.rs` are compiled |
| `curl -s $URL/_rusty/globals.css \| grep -o 'bg-ink'` | found: `@theme` tokens from `app/globals.css` become utilities |
| Add `class="underline decoration-wavy"` to a page and save | after the reload, `decoration-wavy` appears in the CSS |
| `rusty build` in `$APP` | `.rusty/globals.css` minified (one line). Release binary path printed. |
