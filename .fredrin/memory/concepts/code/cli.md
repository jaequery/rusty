---
type: code
title: Command line
description: The rusty command's modules and what each one drives.
resource: crates/rusty-cli/src/
tags: [cli, dev-server, build, templates]
updated: 2026-12-22
verified:
  commit: 7739eeaecfdeb685fb5a063f89d45046aee2a42e
---
`main.rs` parses arguments and prints coded errors; each command is a module.

- `new.rs` writes `templates/minimal/` and then the chosen template on top, starts a git repository and adds the prebuilt deploy bundle from `bundles.rs`.
- `dev.rs` proxies to the app, watches files and rebuilds; `hot.rs` patches markup-only edits without cargo.
- `build.rs` makes the native release and the static export; `workers.rs` makes the Worker: optimized in `deploy/`, or quick and unoptimized in `.rusty/preview/` for `rusty preview`.
- `js.rs` bundles `js/` entries after `npm.rs` installs from the lockfile; `images.rs` records and resizes the images in `public/`.
- `tailwind.rs`, `esbuild.rs` and `islands.rs` fetch pinned, checksum-verified tools into the user cache, for the machine they run on: see [the released CLI is musl everywhere](../traps/the-released-cli-is-musl-everywhere.md).
- `test.rs` runs `cargo test` and turns failures into coded diagnostics; `db.rs` applies migrations to the native SQLite file.
- `routes.rs` prints the route table from the scan the build uses. `docker.rs` only prints the commands to run.
- `capture/` saves a site's look as a reference pack, never its content.
- `doctor.rs` checks a project; `hosting.rs` checks the rules of Fredrin hosting.
- `release.rs` knows the command's version and commit, writes the git dependency of new apps, and refuses to build an app of another version. `rusty-build` compares again from the app's side.
- `diag.rs` turns compiler and CLI errors into the diagnostics `--json` prints.

See [hosting bundle](hosting-bundle.md) for the Worker build and [route generation](route-generation.md) for the scan and `view!` lowering it shares.
