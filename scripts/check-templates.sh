#!/usr/bin/env bash
# For every starter template: `rusty new`, `cargo build`, start the app binary and
# require GET / = 200, plus a per-template check (blog post and 404, api-sqlite
# create + list round-trip, `--healthcheck`). CI runs it; it also works locally.
#
#   bash scripts/check-templates.sh            # all templates
#   bash scripts/check-templates.sh blog       # one
set -euo pipefail
cd "$(dirname "$0")/.."
REPO="$(pwd)"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
cargo build -q -p rusty-cli
RUSTY="$REPO/target/debug/rusty"
TEMPLATES=("$@")
[ ${#TEMPLATES[@]} -eq 0 ] && TEMPLATES=(minimal blog api-sqlite)
WORK="$(mktemp -d "${TMPDIR:-/tmp}/rusty-templates.XXXXXX")"
# One target dir for all templates, so dependencies compile once.
export CARGO_TARGET_DIR="${TEMPLATES_TARGET_DIR:-$WORK/target}"
PORT=3400
pid=""
cleanup() { [ -n "$pid" ] && kill "$pid" 2>/dev/null || true; }
trap cleanup EXIT
fail() { echo "FAIL [$t]: $*" >&2; [ -f app.log ] && tail -n 30 app.log >&2; exit 1; }
status() { curl -s -o /dev/null -w '%{http_code}' "$@"; }

for t in "${TEMPLATES[@]}"; do
  echo "== $t"
  cd "$WORK"
  "$RUSTY" new "t-$t" --template "$t" > /dev/null
  cd "t-$t"
  cargo build -q
  PORT=$((PORT + 1))
  URL="http://127.0.0.1:$PORT"
  PORT=$PORT RUSTY_ROOT="$PWD" "$CARGO_TARGET_DIR/debug/t-$t" > app.log 2>&1 &
  pid=$!
  for _ in $(seq 1 60); do
    [ "$(status "$URL/" || true)" = "200" ] && break
    kill -0 "$pid" 2>/dev/null || fail "the app exited"
    sleep 0.5
  done
  [ "$(status "$URL/")" = "200" ] || fail "GET / is not 200"
  echo "GET / 200"
  PORT=$PORT "$CARGO_TARGET_DIR/debug/t-$t" --healthcheck || fail "--healthcheck failed while serving"
  echo "--healthcheck 0"

  case "$t" in
    blog)
      curl -s "$URL/blog/hello-world" | grep -q '<title>Hello, world · t-blog</title>' || fail "post title"
      [ "$(status "$URL/blog/no-such-post")" = "404" ] || fail "unknown post is not 404"
      echo "GET /blog/hello-world 200 with its title; unknown slug 404"
      ;;
    api-sqlite)
      created=$(curl -s -w '\n%{http_code}' -X POST "$URL/api/items" -H 'content-type: application/json' -d '{"title":"from CI"}')
      [ "$(echo "$created" | tail -n 1)" = "201" ] || fail "POST /api/items: $created"
      id=$(echo "$created" | head -n 1 | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      curl -s "$URL/api/items" | grep -q '"title":"from CI"' || fail "GET /api/items does not list the new item"
      curl -s "$URL/" | grep -q 'from CI' || fail "/ does not list the new item"
      [ "$(status -X DELETE "$URL/api/items/$id")" = "204" ] || fail "DELETE"
      [ "$(status "$URL/api/items/$id")" = "404" ] || fail "deleted item is not 404"
      echo "POST 201 (id $id) → listed by GET /api/items and / → DELETE 204 → 404"
      ;;
  esac

  kill "$pid"; wait "$pid" 2>/dev/null || true; pid=""
  if PORT=$PORT "$CARGO_TARGET_DIR/debug/t-$t" --healthcheck 2>/dev/null; then fail "--healthcheck passed with no server"; fi
  echo "--healthcheck 1 after stop"
done
echo "ok: ${TEMPLATES[*]}"
