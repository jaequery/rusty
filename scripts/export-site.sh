#!/usr/bin/env bash
# Exports Rusty's site (site/) to static files in site/dist/, the folder Fredrin hosting
# serves (see the root package.json and wrangler.jsonc), with `rusty build --static`.
# Run it from anywhere after changing the site, the docs or the framework, and commit
# site/dist/.
#
#   scripts/export-site.sh [HOST]     # HOST: the hosted address, for canonical/OG URLs
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

cargo build -q -p rusty-cli
cd site
# Minified Tailwind CSS, the release binary, then every page (each doc from
# `generate_static_params`), its Markdown twin, 404.html, public/ and the assets.
../target/debug/rusty build --static --out dist --host "${1:-rust-next.staging.fredrin.dev}"
