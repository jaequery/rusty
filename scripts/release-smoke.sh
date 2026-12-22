#!/usr/bin/env bash
# What a build host does with a released CLI, run by .github/workflows/release.yml in a clean
# container that has Node and git but no Rusty checkout (it installs Rust and worker-build):
# verify the checksum and install the CLI, then per template `rusty new`, commit, clone
# elsewhere, `rusty build --target workers`. Last, an app of another version must be refused.
#
# Changes the machine it runs on (rustup, git config, ~/.local/bin): only for a throwaway one.
#
#   docker run --rm -v "$PWD/dist:/release:ro" -v "$PWD/scripts/release-smoke.sh:/smoke.sh:ro" \
#     -e WORKER_BUILD_VERSION=0.9.0 node:22-bookworm bash /smoke.sh /release
#
# RUSTY_SMOKE_GIT=<repository>: a local clone that stands in for GitHub (git's `insteadOf`), to
# rehearse a tag that was never pushed.
set -euo pipefail
release="$(realpath "${1:?usage: release-smoke.sh <directory with rusty-linux-x64 and its .sha256>}")"
: "${WORKER_BUILD_VERSION:?the worker-build version to install}"
repository=https://github.com/jaequery/rusty
# A commit of main with version 0.1.0, which no released command can match.
other_version=7739eeaecfdeb685fb5a063f89d45046aee2a42e
work="$(mktemp -d)"
fail() { echo "FAIL: $*" >&2; exit 1; }

if command -v rusty > /dev/null; then fail "a rusty command is already installed here"; fi
[ -z "${RUSTY_PATH:-}${RUSTY_GIT:-}" ] || fail "RUSTY_PATH or RUSTY_GIT is set"

echo "== build host: Rust, the wasm32 target, worker-build $WORKER_BUILD_VERSION, Node $(node --version)"
command -v rustup > /dev/null \
  || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
rustup target add wasm32-unknown-unknown
command -v worker-build > /dev/null \
  || cargo install worker-build --version "$WORKER_BUILD_VERSION" --locked --quiet
git config --global user.name smoke
git config --global user.email smoke@example.com
if [ -n "${RUSTY_SMOKE_GIT:-}" ]; then
  git config --global "url.$RUSTY_SMOKE_GIT.insteadOf" "$repository"
  git config --global --add safe.directory '*'
  export CARGO_NET_GIT_FETCH_WITH_CLI=true
fi

echo "== the packaged CLI"
cd "$release"
sha256sum -c rusty-linux-x64.sha256
install -D -m 755 rusty-linux-x64 "$HOME/.local/bin/rusty"
rusty --version

# Dependencies the templates share compile once.
export CARGO_TARGET_DIR="$work/target"
for template in minimal api-sqlite; do
  echo "== $template: rusty new, commit, clone, rusty build --target workers"
  app="smoke-$template"
  mkdir -p "$work/author" "$work/host"
  cd "$work/author"
  rusty new "$app" --template "$template"
  cd "$app"
  [ -f deploy/rusty-bundle.json ] || fail "rusty new wrote no prebuilt deploy/"
  grep "git = \"$repository\"" Cargo.toml || fail "the app does not get Rusty from $repository"
  if grep 'path = "' Cargo.toml; then fail "the app depends on a local path"; fi
  git add -A
  git commit -q -m "First commit"
  git clone -q "$work/author/$app" "$work/host/$app"
  rm -rf "${work:?}/author"

  cd "$work/host/$app"
  rm -rf deploy # the committed bundle: everything checked below comes from this build
  if [ "$template" = minimal ]; then
    # The starter has no image: an 800 x 500 gradient, for the copies the CLI makes of public/.
    mkdir -p public/images
    node -e '
      const { crc32, deflateSync } = require("node:zlib");
      const [w, h] = [800, 500];
      const rows = Buffer.alloc((w * 3 + 1) * h);
      for (let y = 0; y < h; y++)
        for (let x = 0; x < w; x++) rows.set([(x * 255) / w, (y * 255) / h, 128], y * (w * 3 + 1) + 1 + x * 3);
      const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b; };
      const chunk = (type, data) => {
        const body = Buffer.concat([Buffer.from(type), data]);
        return Buffer.concat([u32(data.length), body, u32(crc32(body))]);
      };
      const header = Buffer.concat([u32(w), u32(h), Buffer.from([8, 2, 0, 0, 0])]);
      process.stdout.write(Buffer.concat([
        Buffer.from("89504e470d0a1a0a", "hex"),
        chunk("IHDR", header), chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0)),
      ]));' > public/images/hero.png
  fi
  rusty build --target workers
  has() { compgen -G "$1" > /dev/null || fail "$template: the build has no $1"; echo "$template: $(compgen -G "$1" | head -n 1)"; }
  has 'dist/worker/index.js'
  has 'dist/worker/*.wasm'
  has 'dist/assets/_rusty/globals.css'
  if [ "$template" = minimal ]; then
    has 'dist/assets/_rusty/js/chart-*.js'
    has 'dist/assets/_rusty/images/hero.*.640.avif'
    has 'dist/assets/_rusty/images/hero.*.640.webp'
  fi
  node scripts/hosting-build.mjs --check
  [ -z "$(git status --porcelain -- Cargo.toml Cargo.lock)" ] || fail "$template: the build changed Cargo.toml or Cargo.lock"
done

echo "== an app of another version is refused"
cd "$work/host/smoke-minimal"
sed -i -E "s/(tag|rev) = \"[^\"]*\"/rev = \"$other_version\"/" Cargo.toml
if rusty build --target workers > "$work/mismatch.log" 2>&1; then
  cat "$work/mismatch.log" >&2
  fail "rusty built an app of another version"
fi
grep 'RUSTY-E179' "$work/mismatch.log" || { cat "$work/mismatch.log" >&2; fail "the refusal is not RUSTY-E179"; }
echo "ok"
