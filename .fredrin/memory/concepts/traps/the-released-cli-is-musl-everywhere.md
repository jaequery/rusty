---
type: traps
title: The released CLI is musl everywhere
description: The prebuilt command is one static musl binary for all of Linux x64, so its compile target says nothing about the machine it runs on.
resource: [crates/rusty-cli/src/tailwind.rs, .github/workflows/release.yml]
tags: [cli, release, linux]
updated: 2026-12-22
---
Choosing a download with `cfg!(target_env = "musl")` passes every test of a CLI compiled on the machine, and breaks the released one: on Debian it would fetch the musl Tailwind, whose loader is not there. Ask the machine instead, as `musl_host` does with the glibc loader.

The same holds for any tool the command downloads and runs. Prefer builds that are static (esbuild, wasm-bindgen on x64). Only `scripts/release-smoke.sh` runs the released binary, so test such a change with a musl build.
