#!/usr/bin/env bash
# The first step of .github/workflows/release.yml: a release tag must be `v` + the workspace
# version, and that version a release (no `-dev`). Prints the version.
#
#   scripts/release-check-tag.sh v0.2.0
set -euo pipefail
cd "$(dirname "$0")/.."
tag="${1:?usage: scripts/release-check-tag.sh <tag>}"
version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)"
[ -n "$version" ] || { echo "no version under [workspace.package] in Cargo.toml" >&2; exit 1; }
if [ "$tag" != "v$version" ]; then
  echo "tag $tag does not match the workspace version $version (expected v$version)" >&2
  exit 1
fi
case "$version" in
  *-*) echo "$version is not a release version: set the release version first (AGENTS.md, Releasing)" >&2; exit 1 ;;
esac
echo "$version"
