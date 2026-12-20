#!/usr/bin/env bash
# Read-only health check for verifying Rusty. Changes nothing. Exit 1 if any check fails.
set -u
cd "$(dirname "$0")/../../../.." || exit 1
PORT="${PORT:-3000}"
fails=0
ok()   { echo "ok    $*"; }
warn() { echo "warn  $*"; }
fail() { echo "fail  $*"; fails=$((fails + 1)); }

[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if command -v cargo >/dev/null 2>&1; then ok "cargo: $(cargo --version)"; else fail "cargo not found (install from https://rustup.rs)"; fi
if command -v rustc >/dev/null 2>&1; then ok "rustc: $(rustc --version)"; else fail "rustc not found"; fi
[ -f Cargo.toml ] && grep -q 'crates/rusty-cli' Cargo.toml && ok "repo: $(pwd)" || fail "not the Rusty repo root"

if command -v rustc >/dev/null 2>&1 && [ -n "$(ls "$(rustc --print target-libdir --target wasm32-unknown-unknown 2>/dev/null)" 2>/dev/null)" ]; then
  ok "wasm32-unknown-unknown target installed (islands)"
else warn "wasm32-unknown-unknown target missing: islands stay static HTML (rustup target add wasm32-unknown-unknown)"; fi

if [ -x target/debug/rusty ]; then ok "cli: target/debug/rusty ($(target/debug/rusty --version 2>/dev/null))"
else warn "cli not built yet (launch.sh builds it)"; fi

cache="${RUSTY_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/rusty}"
[ "$(uname)" = "Darwin" ] && cache="${RUSTY_CACHE_DIR:-$HOME/Library/Caches/rusty}"
version=$(grep -oE 'VERSION: &str = "[0-9.]+"' crates/rusty-cli/src/tailwind.rs | grep -oE '[0-9.]+[0-9]')
if ls "$cache/tailwindcss/v$version/"tailwindcss-* >/dev/null 2>&1; then ok "tailwind v$version cached in $cache"
elif [ -n "${RUSTY_TAILWIND_BIN:-}" ]; then ok "tailwind from RUSTY_TAILWIND_BIN=$RUSTY_TAILWIND_BIN"
else warn "tailwind v$version not cached; the first rusty dev downloads it (needs github.com)"; fi

wbg=$(grep -oE 'WASM_BINDGEN_VERSION: &str = "[0-9.]+"' crates/rusty-cli/src/islands.rs | grep -oE '[0-9.]+[0-9]')
if [ -x "$cache/wasm-bindgen/v$wbg/wasm-bindgen" ] || [ -n "${RUSTY_WASM_BINDGEN_BIN:-}" ]; then ok "wasm-bindgen $wbg available"
else warn "wasm-bindgen $wbg not cached; the first islands build downloads it (needs github.com)"; fi

code=$(curl -s -o /dev/null -m 3 -w '%{http_code}' "http://localhost:$PORT/" 2>/dev/null)
if [ "$code" = "000" ] || [ -z "$code" ]; then ok "port $PORT free"
else warn "port $PORT already answers (HTTP $code); a server is running there"; fi

for pidfile in /tmp/rusty-verify.*/dev.pid "${TMPDIR:-/tmp}"/rusty-verify.*/dev.pid; do
  [ -f "$pidfile" ] || continue
  pid=$(cat "$pidfile")
  if kill -0 "$pid" 2>/dev/null; then ok "verify session running: $(dirname "$pidfile") (pid $pid)"; fi
done

[ "$fails" -eq 0 ] && exit 0 || exit 1
