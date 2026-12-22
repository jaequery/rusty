---
type: traps
title: Cargo takes a missing watched file for a changed one
description: A rerun-if-changed line for a file that does not exist compiles the app on every build.
resource: [crates/rusty-build/src/lib.rs, crates/rusty-cli/src/project.rs]
---
`cargo:rerun-if-changed=rusty.toml` looks harmless in an app without `rusty.toml`. Cargo then reruns the build script on every call, and a rerun compiles the app again even when its output is the same.

`rusty-build` therefore watches an optional input only when it exists, and learns that one appeared from `RUSTY_INPUTS`, which `rusty` passes to cargo. A plain `cargo build` has no `RUSTY_INPUTS` and still watches them all.

In the same way, an environment variable read with `option_env!` belongs in the generated app code, not in the `rusty` crate: when `RUSTY_BUILD_ID` was read there, each edit recompiled the framework.
