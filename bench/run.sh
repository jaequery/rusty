#!/usr/bin/env bash
# Rusty vs Next.js on the same five pages. Builds both apps for production, then runs
# bench/harness.mjs, which writes bench/results/latest.json and latest.md.
#
#   bench/run.sh                                   # full run (~10 minutes)
#   RUNS=1 DURATION=3 WARMUP=1 COLD_STARTS=2 bench/run.sh   # quick smoke run
#
# Needs Linux (x86_64 or aarch64), Node.js >= 22.13, a Rust toolchain with the
# wasm32-unknown-unknown target (it is added with rustup when missing) and network access
# for the first run. The load generator (oha) and wasm-opt (binaryen) are downloaded at
# pinned versions, checked against SHA-256, into bench/.tools/. Set OHA=/path/to/oha to
# use your own. See bench/README.md for the method and every setting.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
tools="$here/.tools"

OHA_VERSION="1.17.0"
BINARYEN_VERSION="134.a"

die() { echo "bench: $*" >&2; exit 1; }
say() { echo "bench: $*" >&2; }

[ "$(uname -s)" = "Linux" ] || die "Linux only (memory and CPU are read from /proc)"
case "$(uname -m)" in
  x86_64)
    oha_asset="oha-linux-amd64"
    oha_sha="85c6eb98066b8c8bd513b2dd96fafd8f9863249ea653606bae1ca2e3a75c43d2"
    binaryen_arch="x86_64"
    binaryen_sha="1d36402f83ccef82f7d53ed5cc4a1f55b73b4e9e141e469397cdcdc33d46f6dd"
    ;;
  aarch64 | arm64)
    oha_asset="oha-linux-arm64"
    oha_sha="0b360c858f6277a5fca691d38adbd2dbc8c344d049ddf1a12fee8a762351ea24"
    binaryen_arch="aarch64"
    binaryen_sha="9dee1c7735f4aaff2a18bd62b6087147f49dff66e709de436ffa7560a208c4df"
    ;;
  *) die "unsupported CPU $(uname -m): set OHA to an oha binary and put wasm-opt on PATH" ;;
esac

command -v node >/dev/null || die "Node.js is required (>= 22.13, for node:sqlite)"
node -e 'const [a,b]=process.versions.node.split(".").map(Number); process.exit(a>22||(a===22&&b>=13)?0:1)' \
  || die "Node.js >= 22.13 is required (found $(node --version))"
command -v cargo >/dev/null || die "cargo is required (https://rustup.rs)"

# fetch URL SHA256 DEST: download once, verify every time.
fetch() {
  local url="$1" sha="$2" dest="$3"
  if [ ! -f "$dest" ]; then
    say "downloading $url"
    curl -fsSL --retry 3 -o "$dest.part" "$url"
    mv "$dest.part" "$dest"
  fi
  echo "$sha  $dest" | sha256sum -c --quiet - || { rm -f "$dest"; die "checksum mismatch for $url"; }
}

mkdir -p "$tools"
if [ -z "${OHA:-}" ]; then
  fetch "https://github.com/hatoo/oha/releases/download/v$OHA_VERSION/$oha_asset" "$oha_sha" "$tools/oha-$OHA_VERSION"
  chmod +x "$tools/oha-$OHA_VERSION"
  export OHA="$tools/oha-$OHA_VERSION"
fi

if ! command -v wasm-opt >/dev/null; then
  tarball="binaryen-version_$BINARYEN_VERSION-$binaryen_arch-linux.tar.gz"
  fetch "https://github.com/WebAssembly/binaryen/releases/download/version_$BINARYEN_VERSION/$tarball" \
    "$binaryen_sha" "$tools/$tarball"
  if [ ! -x "$tools/binaryen-version_$BINARYEN_VERSION/bin/wasm-opt" ]; then
    tar -xzf "$tools/$tarball" -C "$tools"
  fi
  export PATH="$tools/binaryen-version_$BINARYEN_VERSION/bin:$PATH"
fi

if command -v rustup >/dev/null && ! rustup target list --installed | grep -q wasm32-unknown-unknown; then
  rustup target add wasm32-unknown-unknown
fi

# ---- build both apps for production --------------------------------------------------

say "building the rusty CLI"
(cd "$root" && cargo build -q --release -p rusty-cli)
say "building bench/rusty (rusty build: release binary + islands)"
(cd "$here/rusty" && "$root/target/release/rusty" build)

say "building bench/next (next build, standalone output)"
(
  cd "$here/next"
  npm ci --no-audit --no-fund --loglevel=error
  rm -rf .next
  NEXT_TELEMETRY_DISABLED=1 npx --no-install next build
  # The standalone server serves public/ and .next/static/ only when they are copied in.
  cp -r public .next/standalone/
  cp -r .next/static .next/standalone/.next/
)

# ---- pin the server and the load generator to separate CPUs ---------------------------

if [ -z "${SERVER_CPUS+x}" ] && command -v taskset >/dev/null; then
  n="$(nproc)"
  if [ "$n" -ge 4 ]; then
    half=$((n / 2))
    export SERVER_CPUS="0-$((half - 1))" LOAD_CPUS="$half-$((n - 1))"
  else
    export SERVER_CPUS="" LOAD_CPUS=""
  fi
fi
export NEXT_TELEMETRY_DISABLED=1

say "measuring (RUNS=${RUNS:-3} DURATION=${DURATION:-10}s WARMUP=${WARMUP:-3}s CONCURRENCY=${CONCURRENCY:-50})"
node "$here/harness.mjs"
