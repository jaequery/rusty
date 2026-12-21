#!/usr/bin/env bash
# For every starter template: `rusty new`, `cargo build`, `rusty test` (its example tests),
# start the app binary and
# require GET / = 200, plus a per-template check (blog post and 404, api-sqlite
# create + list round-trip, i18n English at / and French at /fr with the switcher links, `--healthcheck`,
# `/opengraph-image`, the minimal `/_rusty/image`; the blog exported with `rusty build --static` (with its
# OG image) and
# served by `python3 -m http.server`). For minimal, also `rusty build` (npm ci from
# the lockfile, the pinned esbuild, hashed JS bundles) and the release binary must serve
# the JS island page, its bundle, and no JavaScript on `/`. Every template's `npm run build`
# (the Fredrin hosting step) must refuse a missing Worker bundle with RUSTY-E107; when
# worker-build is installed (or RUSTY_CHECK_WORKERS=1), `rusty build --target workers` must
# write deploy/ and `npm run build` must copy it to a deployable dist/. Needs npm and the
# wasm32 target. CI runs it; it also works locally.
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
[ ${#TEMPLATES[@]} -eq 0 ] && TEMPLATES=(minimal blog api-sqlite i18n)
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
  # The template's example tests (tests/app.rs, rusty::test), as `rusty test --json` reports them.
  "$RUSTY" test --json > test.json 2> test.log || { cat test.json; tail -n 30 test.log >&2; fail "rusty test"; }
  grep -q '"event":"done".*"ok":true' test.json || fail "rusty test reported no passing run"
  echo "rusty test: $(grep -c '"event":"test"' test.json) tests passed"
  PORT=$((PORT + 1))
  URL="http://127.0.0.1:$PORT"
  # Form actions check their CSRF token against a cookie signed with RUSTY_SECRET.
  PORT=$PORT RUSTY_ROOT="$PWD" RUSTY_SECRET=check-templates-secret-0123456789abcdefgh "$CARGO_TARGET_DIR/debug/t-$t" > app.log 2>&1 &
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
  # Every template draws its link preview from app/opengraph_image.rs.
  [ "$(curl -s -o og.png -w '%{http_code} %{content_type}' "$URL/opengraph-image")" = "200 image/png" ] || fail "GET /opengraph-image"
  [ "$(head -c 8 og.png | od -An -tx1 | tr -d ' \n')" = "89504e470d0a1a0a" ] || fail "/opengraph-image is not a PNG"
  curl -s "$URL/" | grep -q '<meta property="og:image" content="/opengraph-image">' || fail "/ has no og:image"
  echo "GET /opengraph-image 200 image/png; / names it in og:image"

  case "$t" in
    minimal)
      # <Image> through the optimizer: a format from Accept, only allowed widths and sources.
      curl -s "$URL/images" | grep -q 'srcset="/_rusty/image?url=/images/hero.jpg&amp;w=16&amp;q=75' || fail "/images has no optimizer srcset"
      [ "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' -H 'accept: image/avif,image/webp,*/*' "$URL/_rusty/image?url=/images/hero.jpg&w=640&q=75")" = "200 image/avif" ] || fail "AVIF from /_rusty/image"
      [ "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' -H 'accept: */*' "$URL/_rusty/image?url=/images/hero.jpg&w=640")" = "200 image/jpeg" ] || fail "JPEG from /_rusty/image"
      [ "$(status "$URL/_rusty/image?url=/images/hero.jpg&w=641")" = "400" ] || fail "a width not in RUSTY_IMAGE_SIZES is not 400"
      [ "$(status "$URL/_rusty/image?url=https://example.com/a.jpg&w=640")" = "400" ] || fail "a remote URL without a pattern is not 400"
      echo "GET /_rusty/image: AVIF or JPEG from Accept; width 641 and an unlisted host 400"
      ;;
    blog)
      curl -s "$URL/blog/hello-world" | grep -q '<title>Hello, world · t-blog</title>' || fail "post title"
      [ "$(status "$URL/blog/no-such-post")" = "404" ] || fail "unknown post is not 404"
      echo "GET /blog/hello-world 200 with its title; unknown slug 404"
      # The same blog as plain files, served by a file server that knows nothing about Rusty.
      "$RUSTY" build --static --trailing-slash --out dist > build.log 2>&1 || { tail -n 30 build.log >&2; fail "rusty build --static"; }
      [ -f dist/blog/hello-world/index.html ] && [ -f dist/blog/hello-world/index.md ] && [ -f dist/404.html ] \
        || fail "dist/ is missing a post, its Markdown twin or 404.html: $(cd dist && find . -type f | sort | tr '\n' ' ')"
      SPORT=$((PORT + 100))
      (cd dist && exec python3 -m http.server "$SPORT" --bind 127.0.0.1) > static.log 2>&1 &
      spid=$!
      for _ in $(seq 1 40); do
        [ "$(status "http://127.0.0.1:$SPORT/" || true)" = "200" ] && break
        sleep 0.25
      done
      SURL="http://127.0.0.1:$SPORT"
      curl -s "$SURL/" | grep -q 'href="/blog/hello-world"' || { kill "$spid"; fail "static / does not link the post"; }
      curl -s "$SURL/blog/hello-world/" | grep -q '<title>Hello, world · t-blog</title>' || { kill "$spid"; fail "static post title"; }
      [ "$(status "$SURL/_rusty/globals.css")" = "200" ] || { kill "$spid"; fail "static globals.css"; }
      [ "$(status "$SURL/_rusty/nav.js")" = "200" ] || { kill "$spid"; fail "static nav.js"; }
      grep -q 'This page could not be found\|404' dist/404.html || { kill "$spid"; fail "404.html"; }
      [ "$(head -c 4 dist/opengraph-image | od -An -tx1 | tr -d ' \n')" = "89504e47" ] || { kill "$spid"; fail "dist/opengraph-image is not a PNG"; }
      kill "$spid"; wait "$spid" 2>/dev/null || true
      echo "rusty build --static: / and /blog/hello-world/ served by python3 -m http.server, plus 404.html and assets"
      ;;
    i18n)
      home=$(curl -s "$URL/")
      echo "$home" | grep -q '<html lang="en"' || fail "/ is not lang=en"
      echo "$home" | grep -q 'Hello from t-i18n' || fail "/ is not English"
      echo "$home" | grep -q 'href="/fr"' || fail "/ has no switcher link to /fr"
      fr=$(curl -s "$URL/fr")
      echo "$fr" | grep -q '<html lang="fr"' || fail "/fr is not lang=fr"
      echo "$fr" | grep -q 'Bonjour de la part de t-i18n' || fail "/fr is not French"
      echo "$fr" | grep -q 'hreflang="en" href="/"' || fail "/fr has no hreflang alternate"
      echo "$fr" | grep -q 'href="/fr/about"' || fail "/fr does not keep the locale in its links"
      curl -s "$URL/fr/about" | grep -q 'href="/about"' || fail "/fr/about has no switcher link to /about"
      curl -s -H 'accept-language: fr-FR,fr;q=0.9' "$URL/about" | grep -q '<html lang="fr"' || fail "Accept-Language: fr is not French"
      curl -s -H 'cookie: rusty-locale=fr' "$URL/" | grep -q 'Bonjour' || fail "the rusty-locale cookie is not French"
      curl -s "$URL/fr/llms.txt" | grep -q '(/fr/about)' || fail "/fr/llms.txt"
      echo "GET / English, /fr French with hreflang; the switcher links each page in the other language; cookie and Accept-Language detected"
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
      # The Server Action behind the form on /: CSRF token from the page, 422 with the
      # error inline, 303 on success, 403 without the token.
      curl -s -D head.txt "$URL/" > page.html
      token=$(sed -n 's/.*name="_rusty_csrf" value="\([^"]*\)".*/\1/p' page.html | head -n 1)
      [ -n "$token" ] || fail "no _rusty_csrf token in the form on /"
      # `rusty-csrf` on a loopback host like this one (`__Host-rusty-csrf` elsewhere).
      cookie=$(tr -d '\r' < head.txt | sed -n 's/^[Ss]et-[Cc]ookie: \(\(__Host-\)\{0,1\}rusty-csrf=[^;]*\);.*/\1/p')
      [ -n "$cookie" ] || fail "no rusty-csrf token cookie from /"
      [ "$(status -H "cookie: $cookie" -X POST "$URL/" --data-urlencode "_rusty_csrf=$token" --data-urlencode 'title=  ')" = "422" ] || fail "empty title is not 422"
      curl -s -H "cookie: $cookie" -X POST "$URL/" --data-urlencode "_rusty_csrf=$token" --data-urlencode 'title=  ' | grep -q 'Give the item a title' || fail "no inline field error"
      [ "$(status -H "cookie: $cookie" -X POST "$URL/" --data-urlencode "_rusty_csrf=$token" --data-urlencode 'title=from the form')" = "303" ] || fail "form post is not 303"
      curl -s "$URL/" | grep -q 'from the form' || fail "/ does not list the item added by the form"
      [ "$(status -X POST "$URL/" --data-urlencode 'title=forged')" = "403" ] || fail "a post without the token is not 403"
      echo "form action: 422 with the error inline, 303 on success, 403 without the token"
      ;;
  esac

  kill "$pid"; wait "$pid" 2>/dev/null || true; pid=""

  # Fredrin hosting runs only `npm run build` (plain Node): without a committed deploy/ it fails.
  if npm run build > npm-build.log 2>&1; then fail "npm run build passed with no deploy/"; fi
  grep -q 'RUSTY-E107' npm-build.log || { cat npm-build.log >&2; fail "npm run build without deploy/ is not RUSTY-E107"; }
  echo "npm run build without deploy/: RUSTY-E107"
  if [ "${RUSTY_CHECK_WORKERS:-}" = "1" ] || command -v worker-build > /dev/null; then
    "$RUSTY" build --target workers > workers.log 2>&1 || { tail -n 30 workers.log >&2; fail "rusty build --target workers"; }
    [ -f deploy/rusty-bundle.json ] && [ -f deploy/worker/index.js ] && [ -f deploy/worker/index_bg.wasm ] || fail "deploy/ is missing the bundle"
    [ ! -e deploy/worker/.gitignore ] || fail "deploy/worker/.gitignore would keep the Worker out of git"
    grep -q '"main": "dist/worker/index.js"' wrangler.jsonc || fail "wrangler.jsonc does not serve dist/"
    if grep -q '"command"' wrangler.jsonc; then fail "wrangler.jsonc has a build command"; fi
    rm -rf dist
    npm run build > npm-build.log 2>&1 || { cat npm-build.log >&2; fail "npm run build with deploy/"; }
    [ -f dist/worker/index.js ] && [ -f dist/worker/index_bg.wasm ] && [ -f dist/assets/_rusty/globals.css ] \
      || fail "npm run build did not make a deployable dist/: $(cd dist && find . -type f | sort | head -n 20 | tr '\n' ' ')"
    echo "// edited" >> app/page.rs
    if node scripts/hosting-build.mjs --check > npm-build.log 2>&1; then fail "a stale deploy/ passed --check"; fi
    grep -q 'RUSTY-E108' npm-build.log || fail "a stale deploy/ is not RUSTY-E108"
    echo "rusty build --target workers → deploy/; npm run build → dist/worker + dist/assets; stale bundle RUSTY-E108"
  fi

  if [ -d js ]; then
    "$RUSTY" build > build.log 2>&1 || { tail -n 30 build.log >&2; fail "rusty build"; }
    bundle=$(sed -n 's/.*"js": "\(chart-[A-Za-z0-9]*\.js\)".*/\1/p' .rusty/js/manifest.json)
    [ -n "$bundle" ] || fail "no hashed chart bundle in .rusty/js/manifest.json"
    PORT=$PORT RUSTY_ROOT="$PWD" "$(cat .rusty/release-bin)" > app.log 2>&1 &
    pid=$!
    for _ in $(seq 1 60); do
      [ "$(status "$URL/" || true)" = "200" ] && break
      sleep 0.5
    done
    chart=$(curl -s "$URL/chart")
    echo "$chart" | grep -q '<rusty-js data-module="chart"' || fail "/chart has no <rusty-js>"
    echo "$chart" | grep -q "/_rusty/js/$bundle" || fail "/chart's loader does not name $bundle"
    [ "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "$URL/_rusty/js/$bundle")" = "200 text/javascript; charset=utf-8" ] \
      || fail "GET /_rusty/js/$bundle"
    if curl -s "$URL/" | grep -q '/_rusty/js/\|data-rusty-js'; then fail "/ ships JS island code"; fi
    echo "rusty build: js/chart.ts → $bundle; /chart mounts it, GET /_rusty/js/$bundle 200, / has no JS"
    if [ -f public/images/hero.jpg ]; then
      avif=$(curl -s "$URL/images" | grep -o '/_rusty/images/hero\.[0-9a-f]*\.640\.avif' | head -n 1)
      [ -n "$avif" ] || fail "/images has no <picture> of build-time AVIF copies"
      [ "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "$URL$avif")" = "200 image/avif" ] || fail "GET $avif"
      curl -s -I "$URL$avif" | grep -qi 'cache-control: public, max-age=31536000, immutable' || fail "$avif is not cached forever"
      echo "rusty build: public/images/hero.jpg → .rusty/images/; /images renders a <picture>, GET $avif 200 immutable"
    fi
    kill "$pid"; wait "$pid" 2>/dev/null || true; pid=""
  fi

  if PORT=$PORT "$CARGO_TARGET_DIR/debug/t-$t" --healthcheck 2>/dev/null; then fail "--healthcheck passed with no server"; fi
  echo "--healthcheck 1 after stop"
done
echo "ok: ${TEMPLATES[*]}"
