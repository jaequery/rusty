---
type: code
title: Hosting bundle
description: Why deploy/ is committed, how staleness is detected, and what keeps it in sync.
resource: [crates/rusty-cli/src/workers.rs, crates/rusty-cli/src/hosting.rs, crates/rusty-cli/src/bundles.rs, crates/rusty-cli/src/dev.rs, crates/rusty-cli/templates/minimal/scripts/hosting-build.mjs, crates/rusty-cli/templates/minimal/githooks/pre-commit]
tags: [hosting, workers, deploy, templates]
updated: 2026-12-22
verified:
  commit: 7739eeaecfdeb685fb5a063f89d45046aee2a42e
---
Fredrin hosting builds with JavaScript only, so the compiled Worker is committed in `deploy/`. The host runs `hosting-build.mjs`, which checks the bundle and copies it to `dist/`.

- `bundles.rs` ships a prebuilt bundle per template, because a cold Worker build takes minutes. `install` records the new project's hash in it, which is only true while no compiled template file contains the project name.
- `source_hash` covers the Rust sources and assets, `npm_hash` the lockfile. The build takes the source hash before compiling, so an edit made meanwhile reads as stale.
- `build_in` installs a missing toolchain and holds a lock, because the hook, `rusty dev` and a person may build at once.
- The `pre-commit` hook checks the index, not the working tree, and rebuilds when they differ. `start_bundle` does it in `rusty dev` after a pause; `refresh` after a native build.
- `check_size` and the script both enforce the size limits.

The script repeats the hashes and limits in plain Node: read [hosting-build.mjs mirrors the CLI](../traps/hosting-build-mirrors-the-cli.md) before changing either side.
