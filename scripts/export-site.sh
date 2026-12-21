#!/usr/bin/env bash
# Exports Rusty's site (site/) to static files in site/dist/, the folder Fredrin hosting
# serves (see the root package.json and wrangler.jsonc). Run it from anywhere after
# changing the site, the docs or the framework, and commit site/dist/.
#
#   scripts/export-site.sh [HOST]     # HOST: the hosted address, for canonical/OG URLs
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

cargo build -q -p rusty-cli
cd site
# `rusty build` writes the minified Tailwind CSS to .rusty/globals.css (and builds the
# native release binary, which the export does not need but proves the site compiles).
../target/debug/rusty build
cargo run -q --release -p rusty-site --example export -- dist "$@"
