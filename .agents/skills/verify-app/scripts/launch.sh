#!/usr/bin/env bash
# Build the CLI, create a fresh project in a temp dir, start `rusty dev`, wait for GET / = 200.
# TEMPLATE=minimal (default), blog or api-sqlite picks the starter template.
set -euo pipefail
cd "$(dirname "$0")/../../../.."
REPO="$(pwd)"
PORT="${PORT:-3000}"
TEMPLATE="${TEMPLATE:-minimal}"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

cargo build -q -p rusty-cli
VERIFY_DIR="${VERIFY_DIR:-$(mktemp -d "${TMPDIR:-/tmp}/rusty-verify.XXXXXX")}"
mkdir -p "$VERIFY_DIR"
cd "$VERIFY_DIR"
export RUSTY_PATH="$REPO" # the project uses this checkout, not a commit from GitHub
"$REPO/target/debug/rusty" new demo --template "$TEMPLATE" > new.log
cd demo
nohup "$REPO/target/debug/rusty" dev --port "$PORT" > "$VERIFY_DIR/dev.log" 2>&1 &
echo $! > "$VERIFY_DIR/dev.pid"

for _ in $(seq 1 300); do
  code=$(curl -s -o /dev/null -m 2 -w '%{http_code}' "http://localhost:$PORT/" || true)
  if [ "$code" = "200" ]; then
    echo "VERIFY_DIR=$VERIFY_DIR"
    echo "APP=$VERIFY_DIR/demo"
    echo "URL=http://localhost:$PORT"
    echo "TEMPLATE=$TEMPLATE"
    exit 0
  fi
  if ! kill -0 "$(cat "$VERIFY_DIR/dev.pid")" 2>/dev/null; then
    echo "rusty dev exited; last log lines:" >&2
    tail -30 "$VERIFY_DIR/dev.log" >&2
    exit 1
  fi
  sleep 1
done
echo "GET / did not return 200 within 300 s; see $VERIFY_DIR/dev.log" >&2
exit 1
