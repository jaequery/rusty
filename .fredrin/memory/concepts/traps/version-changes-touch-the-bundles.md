---
type: traps
title: A version change touches the bundles
description: Changing the workspace version makes every prebuilt template bundle stale, and testing rusty new from a checkout needs RUSTY_PATH.
resource: [Cargo.toml, crates/rusty-cli/src/bundles.rs, crates/rusty-cli/src/release.rs]
---
The prebuilt bundles record the version and a hash of the framework's manifests. Editing the version alone compiles and passes the unit tests, but `rusty new` then writes no deploy bundle and CI fails with `RUSTY-E178`. Rebuild them with `template-bundles` in the same commit, on the release and again on the return to a `-dev` version.

A command built from a checkout does not use that checkout for new apps: it writes the git commit it was built from. Without `RUSTY_PATH`, a test of `rusty new` runs against GitHub's copy of that commit, or fails when it was never pushed, and says nothing about uncommitted changes.

A dry run of the `release` workflow on a release version has the same problem: its apps name a tag that does not exist yet. The workflow gives the smoke test a local clone with that tag instead (`RUSTY_SMOKE_GIT`).
