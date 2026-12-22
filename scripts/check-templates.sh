#!/usr/bin/env bash
# For every starter template: `rusty new`, `cargo build`, `rusty test` (its example tests),
# start the app binary and
# require GET / = 200, plus a per-template check (blog post and 404, api-sqlite
# create + list round-trip, i18n English at / and French at /fr with the switcher links, `--healthcheck`;
# the blog exported with `rusty build --static` and
# served by `python3 -m http.server`). For minimal, also `rusty build` (npm ci from
# the lockfile, the pinned esbuild, hashed JS bundles) and the release binary must serve
# the JS island page, its bundle, and no JavaScript on `/`.
#
# Optional features: no template's dependency tree has the image crates (native or wasm32), and
# what they add says so while it is off (RUSTY-E165, a 307 to the original image). For minimal,
# `og` and `images` are then turned on the way AGENTS.md says and must serve a PNG and AVIF.
#
# Fredrin hosting, for every template: what `rusty new` wrote is committed with no other step and
# passes `rusty doctor --hosting fredrin`; a clone of it, with no cargo on PATH, runs `npm ci &&
# npm run build`, `wrangler deploy --dry-run` and `wrangler dev` (GET / 200; api-sqlite create and
# list on the local D1). For minimal also: a commit that changes the sources is refused without
# `rusty` (RUSTY-E108) and carries a fresh bundle with it, cookies are `__Host-`, an upload lands
# in the local R2, and an oversized bundle is RUSTY-E109. Needs npm; the first run installs the
# wasm32 target and worker-build.
#
#   bash scripts/check-templates.sh            # all templates
#   bash scripts/check-templates.sh blog       # one
set -euo pipefail
cd "$(dirname "$0")/.."
REPO="$(pwd)"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
cargo build -q -p rusty-cli
RUSTY="$REPO/target/debug/rusty"
export RUSTY_PATH="$REPO" # new projects use the code under review, not a commit from GitHub
export PATH="$REPO/target/debug:$PATH" # the pre-commit hook of the new projects runs `rusty`
export GIT_AUTHOR_NAME=ci GIT_AUTHOR_EMAIL=ci@example.com GIT_COMMITTER_NAME=ci GIT_COMMITTER_EMAIL=ci@example.com
TEMPLATES=("$@")
[ ${#TEMPLATES[@]} -eq 0 ] && TEMPLATES=(minimal blog api-sqlite i18n)
WORK="$(mktemp -d "${TMPDIR:-/tmp}/rusty-templates.XXXXXX")"
# One target dir for all templates, so dependencies compile once.
export CARGO_TARGET_DIR="${TEMPLATES_TARGET_DIR:-$WORK/target}"
PORT="${CHECK_PORT:-3400}"
pid=""
WRANGLER_DIR="$WORK/wrangler"
cleanup() {
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
  pkill -KILL -f "$WRANGLER_DIR/" 2>/dev/null || true
}
trap cleanup EXIT
fail() { echo "FAIL [$t]: $*" >&2; [ -f app.log ] && tail -n 30 app.log >&2; exit 1; }
# The hosting builder: Node and git, no cargo and no rusty.
WRANGLER="$WRANGLER_DIR/node_modules/.bin/wrangler"
mkdir -p "$WRANGLER_DIR/bin"
npm install --silent --no-audit --no-fund --prefix "$WRANGLER_DIR" \
  "wrangler@$(sed -n 's/^pub const WRANGLER_VERSION: &str = "\(.*\)";/\1/p' "$REPO/crates/rusty-cli/src/workers.rs")"
for tool in node npm npx git; do ln -s "$(command -v $tool)" "$WRANGLER_DIR/bin/$tool"; done
js_only() { env -i HOME="$HOME" CI=1 WRANGLER_SEND_METRICS=false PATH="$WRANGLER_DIR/bin:/usr/bin:/bin" "$@"; }
if js_only sh -c 'command -v cargo || command -v rusty'; then echo "cargo or rusty is in /usr/bin: the hosting check needs a PATH without it" >&2; exit 1; fi
# Clones the project as pushed, builds it like the host and serves it on $WPORT.
serve_clone() {
  rm -rf "$WORK/clone"
  git clone -q . "$WORK/clone"
  cd "$WORK/clone"
  js_only npm ci --no-audit --no-fund > npm.log 2>&1 || { cat npm.log >&2; fail "npm ci"; }
  js_only npm run build > npm.log 2>&1 || { cat npm.log >&2; fail "npm run build in a clean clone"; }
  js_only "$WRANGLER" deploy --dry-run > dry.log 2>&1 || { cat dry.log >&2; fail "wrangler deploy --dry-run"; }
  if ls migrations/*.sql > /dev/null 2>&1; then
    js_only "$WRANGLER" d1 migrations apply DB --local > d1.log 2>&1 || { cat d1.log >&2; fail "d1 migrations"; }
  fi
  WPORT=$((PORT + 200))
  WURL="http://127.0.0.1:$WPORT"
  if (exec 3<> "/dev/tcp/127.0.0.1/$WPORT") 2> /dev/null; then fail "port $WPORT is in use: this would test another server"; fi
  # `exec`, so $pid is wrangler itself (it stops workerd on SIGTERM), not a shell around it.
  (exec env -i HOME="$HOME" CI=1 WRANGLER_SEND_METRICS=false PATH="$WRANGLER_DIR/bin:/usr/bin:/bin" \
    "$WRANGLER" dev --port "$WPORT" --ip 127.0.0.1 --inspector-port $((PORT + 300)) \
    --var RUSTY_SECRET:check-templates-secret-0123456789abcdefgh) > app.log 2>&1 < /dev/null &
  pid=$!
  for _ in $(seq 1 120); do
    [ "$(status "$WURL/" || true)" = "200" ] && break
    kill -0 "$pid" 2>/dev/null || fail "wrangler dev exited"
    sleep 0.5
  done
  [ "$(status "$WURL/")" = "200" ] || fail "GET / on wrangler dev is not 200"
  [ "$(status "$WURL/_rusty/globals.css")" = "200" ] || fail "globals.css on wrangler dev"
}
# wrangler and the workerd it starts, all run from this script's own $WRANGLER_DIR.
stop_wrangler() {
  pkill -TERM -f "$WRANGLER_DIR/" 2> /dev/null || true
  for _ in $(seq 1 20); do pgrep -f "$WRANGLER_DIR/" > /dev/null || return 0; sleep 0.25; done
  pkill -KILL -f "$WRANGLER_DIR/" 2> /dev/null || true
}
stop_clone() { stop_wrangler; wait "$pid" 2>/dev/null || true; pid=""; cd "$WORK/t-$t"; }
# A page with an <Image> and a link preview, which the templates leave to `og` and `images`.
add_images() {
  mkdir -p app/images public/images
  cp "$REPO/bench/hero.jpg" public/images/hero.jpg
  cat > app/images/page.rs <<'RS'
use rusty::prelude::*;

pub fn page() -> View {
    view! { <Image src="/images/hero.jpg" alt="Mountains" width=1600 height=1000 sizes="(max-width: 720px) 100vw, 672px" priority /> }
}
RS
  cat > app/opengraph_image.rs <<'RS'
use rusty::prelude::*;

pub fn image() -> View {
    view! { <svg viewBox="0 0 1200 630"><text x="80" y="330" font-size="96" fill="#111">"My app"</text></svg> }
}
RS
}
status() { curl -s --max-time 20 -o /dev/null -w '%{http_code}' "$@"; }

# The prebuilt bundles match the templates, and stay valid for any project name: cargo accepts the
# renamed Cargo.lock as it is (names that sort first and last, and that of a dependency), and the
# source hash check (RUSTY-E108) passes.
"$RUSTY" template-bundles --check
for name in aaa My_App serde syn zz-top; do
  t="name $name"
  cd "$WORK"
  "$RUSTY" new "$name" > new.log 2>&1 || { cat new.log >&2; fail "rusty new"; }
  cd "$name"
  cargo metadata --locked --format-version 1 > /dev/null 2> cargo.log || { cat cargo.log >&2; fail "cargo would change the Cargo.lock"; }
  node scripts/hosting-build.mjs --check || fail "the source hash check"
done

for t in "${TEMPLATES[@]}"; do
  echo "== $t"
  cd "$WORK"
  "$RUSTY" new "t-$t" --template "$t" > new.log 2>&1 || { cat new.log >&2; fail "rusty new"; }
  cd "t-$t"

  # Fredrin hosting: commit what `rusty new` wrote, nothing else.
  [ -d .git ] || fail "rusty new made no git repository (is TMPDIR inside one?): stopping before a commit lands in the wrong one"
  [ -f deploy/rusty-bundle.json ] || { cat ../new.log >&2; fail "rusty new wrote no deploy/"; }
  git add -A
  PATH="$WRANGLER_DIR/bin:/usr/bin:/bin" git commit -q -m "First commit" > commit.log 2>&1 || { cat commit.log >&2; fail "the first commit"; }
  rm commit.log
  [ -z "$(git status --porcelain)" ] || fail "rusty new left files git does not have: $(git status --porcelain)"
  "$RUSTY" doctor --hosting fredrin > "$WORK/doctor.log" 2>&1 || { cat "$WORK/doctor.log" >&2; fail "rusty doctor --hosting fredrin"; }
  serve_clone
  if [ "$t" = api-sqlite ]; then
    [ "$(status -X POST "$WURL/api/items" -H 'content-type: application/json' -d '{"title":"on D1"}')" = "201" ] || fail "POST /api/items on D1"
    curl -s "$WURL/api/items" | grep -q '"title":"on D1"' || fail "GET /api/items on D1"
    echo "wrangler dev: POST /api/items 201, listed from D1"
  fi
  stop_clone
  echo "hosting: rusty new, commit, clone, npm ci && npm run build (no cargo), wrangler deploy --dry-run, wrangler dev / 200"
  (cd "$WORK/clone" && rm -rf deploy && if js_only npm run build > npm.log 2>&1; then exit 1; fi && grep -q 'RUSTY-E107' npm.log) \
    || fail "npm run build without deploy/ is not RUSTY-E107"
  if [ "$t" = minimal ]; then
    # A page that uses the session, a form token and an upload.
    mkdir -p app/probe 'app/files/[name]'
    cat > app/probe/page.rs <<'RS'
use rusty::prelude::*;
use rusty::session::Session;

pub async fn page(req: &Request) -> Result<View> {
    let session: Session = req.session().await?;
    session.insert("seen", &true)?;
    Ok(view! {
        <h1>"Probe"</h1>
        <form method="post" enctype="multipart/form-data"><input type="file" name="file" /></form>
    })
}

pub async fn action(req: &Request) -> Result<ActionResult> {
    rusty::rate_limit::per_visitor(req, "RATE_LIMITER").await?;
    let form = req.multipart()?;
    let file = form.file("file").ok_or_else(|| Error::bad_request("no file"))?;
    rusty::files::put("probe.txt", file.bytes(), "text/plain").await?;
    Ok(ActionResult::redirect("/files/probe.txt"))
}
RS
    cat > 'app/files/[name]/route.rs' <<'RS'
use rusty::prelude::*;

pub async fn GET(req: Request) -> Result<Response> {
    match rusty::files::get(req.param("name").unwrap_or_default()).await? {
        Some(file) => Ok(file.into_response()),
        None => Err(Error::not_found()),
    }
}
RS
    # A rate limit of 2 a minute, so the third upload is refused.
    sed -i 's|^  "r2_buckets"|  "ratelimits": [{ "name": "RATE_LIMITER", "namespace_id": "1001", "simple": { "limit": 2, "period": 60 } }],\n  "r2_buckets"|' wrangler.jsonc
    git add -A
    if PATH="$WRANGLER_DIR/bin:/usr/bin:/bin" git commit -q -m "Probe" > "$WORK/commit.log" 2>&1; then fail "a commit with a stale deploy/ went through"; fi
    grep -q 'RUSTY-E108' "$WORK/commit.log" || { cat "$WORK/commit.log" >&2; fail "the refused commit does not say RUSTY-E108"; }
    git commit -q -m "Probe" > "$WORK/commit.log" 2>&1 || { tail -n 40 "$WORK/commit.log" >&2; fail "the pre-commit hook did not rebuild deploy/"; }
    [ -z "$(git status --porcelain)" ] || fail "the hook left changes behind: $(git status --porcelain)"
    echo "a commit that changes sources: refused without rusty (RUSTY-E108), carries a rebuilt deploy/ with it"
    serve_clone
    # As a visitor of the deployed host: `localhost` gets a CSRF cookie without `__Host-` (plain http).
    curl -s -D head.txt -H 'host: app.example.com' "$WURL/probe" > page.html
    for name in __Host-rusty-session __Host-rusty-csrf; do
      line=$(tr -d '\r' < head.txt | grep -i "^set-cookie: $name=") || { cat head.txt >&2; fail "no $name cookie"; }
      echo "$line" | grep -q '; Secure' && echo "$line" | grep -q '; Path=/;' || fail "$name is not Secure with Path=/"
      if echo "$line" | grep -qi 'domain='; then fail "$name has a Domain"; fi
    done
    echo "cookies on Workers: __Host-rusty-session and __Host-rusty-csrf, Secure, Path=/, no Domain"
    token=$(sed -n 's/.*name="_rusty_csrf" value="\([^"]*\)".*/\1/p' page.html | head -n 1)
    cookie=$(tr -d '\r' < head.txt | sed -n 's/^[Ss]et-[Cc]ookie: \(__Host-rusty-csrf=[^;]*\);.*/\1/p')
    echo "stored in R2" > upload.txt
    upload() { status -H 'host: app.example.com' -H "cookie: $cookie" --form-string "_rusty_csrf=$token" -F "file=@upload.txt" "$WURL/probe"; }
    [ "$(upload)" = "303" ] || fail "the upload is not 303"
    [ "$(curl -s "$WURL/files/probe.txt")" = "stored in R2" ] || fail "the upload is not read back from R2"
    [ -n "$(find .wrangler/state/v3/r2 -type f | head -n 1)" ] || fail "nothing in the local R2"
    upload > /dev/null
    [ "$(upload)" = "429" ] || fail "the third upload in a minute is not 429"
    echo "an upload lands in the local R2 and is read back; the third in a minute is 429"
    # Over the limit: 11 MB that do not compress, in a file the bundle lists.
    head -c 11000000 /dev/urandom > deploy/worker/index.js
    if js_only npm run build > npm.log 2>&1; then fail "npm run build accepted an oversized Worker"; fi
    grep -q 'RUSTY-E109' npm.log || fail "npm run build: an oversized Worker is not RUSTY-E109"
    if "$RUSTY" doctor --hosting fredrin > doctor.log 2>&1; then fail "rusty doctor accepted an oversized Worker"; fi
    grep -q 'RUSTY-E109' doctor.log || fail "rusty doctor: an oversized Worker is not RUSTY-E109"
    echo "an 11 MB Worker: RUSTY-E109 from npm run build and rusty doctor --hosting fredrin"
    stop_clone
    # The checks below expect a project that was never built (no resized image copies yet).
    rm -rf .rusty
  fi

  # Lean by default: none of the crates behind `og` and `images`.
  for platform in "" "--target wasm32-unknown-unknown"; do
    # shellcheck disable=SC2086
    cargo tree --prefix none -e normal,build $platform > tree.txt 2> cargo.log || { cat cargo.log >&2; fail "cargo tree $platform"; }
    if grep -E '^(resvg|rav1e|image|libwebp-sys) ' tree.txt; then fail "the default app compiles image crates (cargo tree $platform)"; fi
  done
  echo "cargo tree: no resvg, rav1e, image or libwebp-sys, native and wasm32"
  if [ "$t" = minimal ]; then add_images; fi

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

  if [ "$t" = minimal ]; then
    [ "$(status "$URL/opengraph-image")" = "501" ] || fail "opengraph_image.rs without the og feature is not 501"
    curl -s "$URL/opengraph-image" | grep -q 'RUSTY-E165' || fail "opengraph_image.rs without the og feature does not say RUSTY-E165"
    [ "$(curl -s -o /dev/null -w '%{http_code} %{redirect_url}' "$URL/_rusty/image?url=/images/hero.jpg&w=640")" = "307 $URL/images/hero.jpg" ] || fail "/_rusty/image without the images feature is not a 307 to the original"
    kill "$pid"; wait "$pid" 2>/dev/null || true; pid=""
    echo "og and images off: /opengraph-image 501 RUSTY-E165, /_rusty/image 307 to the original"
    # The documented step: the two features, and the dev-profile lines uncommented.
    sed -i 's/features = \["workers"\]/features = ["workers", "og", "images"]/' Cargo.toml
    sed -i -E 's/^# (\[profile\.dev\.package\]|[a-z0-9-]+\.opt-level = 3 .*)$/\1/' Cargo.toml
    grep -q '^rav1e.opt-level = 3' Cargo.toml || fail "Cargo.toml has no dev-profile lines to uncomment"
    cargo build -q 2> cargo.log || { cat cargo.log >&2; fail "cargo build with og and images"; }
    if grep -q 'did not match any packages' cargo.log; then cat cargo.log >&2; fail "a dev-profile line names a crate that is not used"; fi
    PORT=$PORT RUSTY_ROOT="$PWD" "$CARGO_TARGET_DIR/debug/t-$t" > app.log 2>&1 &
    pid=$!
    for _ in $(seq 1 60); do
      [ "$(status "$URL/" || true)" = "200" ] && break
      sleep 0.5
    done
    [ "$(curl -s -o og.png -w '%{http_code} %{content_type}' "$URL/opengraph-image")" = "200 image/png" ] || fail "GET /opengraph-image"
    [ "$(head -c 8 og.png | od -An -tx1 | tr -d ' \n')" = "89504e470d0a1a0a" ] || fail "/opengraph-image is not a PNG"
    curl -s "$URL/" | grep -q '<meta property="og:image" content="/opengraph-image">' || fail "/ has no og:image"
    # <Image> through the optimizer: a format from Accept, only allowed widths and sources.
    curl -s "$URL/images" | grep -q 'srcset="/_rusty/image?url=/images/hero.jpg&amp;w=16&amp;q=75' || fail "/images has no optimizer srcset"
    [ "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' -H 'accept: image/avif,image/webp,*/*' "$URL/_rusty/image?url=/images/hero.jpg&w=640&q=75")" = "200 image/avif" ] || fail "AVIF from /_rusty/image"
    [ "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' -H 'accept: */*' "$URL/_rusty/image?url=/images/hero.jpg&w=640")" = "200 image/jpeg" ] || fail "JPEG from /_rusty/image"
    [ "$(status "$URL/_rusty/image?url=/images/hero.jpg&w=641")" = "400" ] || fail "a width not in RUSTY_IMAGE_SIZES is not 400"
    [ "$(status "$URL/_rusty/image?url=https://example.com/a.jpg&w=640")" = "400" ] || fail "a remote URL without a pattern is not 400"
    echo "og and images on, as AGENTS.md says: /opengraph-image 200 image/png, /_rusty/image AVIF or JPEG from Accept; width 641 and an unlisted host 400"
  fi

  case "$t" in
    blog)
      curl -s "$URL/blog/hello-world" | grep -q '<title>Hello, world · My blog</title>' || fail "post title"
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
      curl -s "$SURL/blog/hello-world/" | grep -q '<title>Hello, world · My blog</title>' || { kill "$spid"; fail "static post title"; }
      [ "$(status "$SURL/_rusty/globals.css")" = "200" ] || { kill "$spid"; fail "static globals.css"; }
      [ "$(status "$SURL/_rusty/nav.js")" = "200" ] || { kill "$spid"; fail "static nav.js"; }
      grep -q 'This page could not be found\|404' dist/404.html || { kill "$spid"; fail "404.html"; }
      kill "$spid"; wait "$spid" 2>/dev/null || true
      echo "rusty build --static: / and /blog/hello-world/ served by python3 -m http.server, plus 404.html and assets"
      ;;
    i18n)
      home=$(curl -s "$URL/")
      echo "$home" | grep -q '<html lang="en"' || fail "/ is not lang=en"
      echo "$home" | grep -q 'Hello from Rusty' || fail "/ is not English"
      echo "$home" | grep -q 'href="/fr"' || fail "/ has no switcher link to /fr"
      fr=$(curl -s "$URL/fr")
      echo "$fr" | grep -q '<html lang="fr"' || fail "/fr is not lang=fr"
      echo "$fr" | grep -q 'Bonjour de la part de Rusty' || fail "/fr is not French"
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
