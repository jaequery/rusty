---
type: code
title: Command line
description: The rusty command's modules and what each one drives.
resource: crates/rusty-cli/src/
---
`main.rs` parses arguments and prints coded errors; each command is a module.

- `new.rs` writes `templates/minimal/` and then the chosen template on top, starts a git repository and adds the prebuilt deploy bundle from `bundles.rs`.
- `dev.rs` proxies to the app, watches files and rebuilds; `hot.rs` patches markup-only edits without cargo.
- `build.rs` makes the native release and the static export; `workers.rs` makes the Worker.
- `tailwind.rs`, `esbuild.rs` and `islands.rs` fetch pinned, checksum-verified tools into the user cache.
- `doctor.rs` checks a project; `hosting.rs` checks the rules of Fredrin hosting.
- `release.rs` knows the command's version and commit, writes the git dependency of new apps, and refuses to build an app of another version. `rusty-build` compares again from the app's side.
- `diag.rs` turns compiler and CLI errors into the diagnostics `--json` prints.
