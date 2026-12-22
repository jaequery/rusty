---
type: code
title: Route generation
description: How files in app/ become the generated app() function and typed links.
resource: [crates/rusty-build/src/lib.rs, crates/rusty-build/src/typed.rs, crates/rusty-build/src/view.rs, crates/rusty-build/src/errors.rs]
tags: [routing, codegen, macros, errors]
updated: 2026-12-22
verified:
  commit: 7739eeaecfdeb685fb5a063f89d45046aee2a42e
---
`generate` runs in the app's build script. It calls `scan` on `app/`, reads each file with `syn` to check function names, async and arguments, and writes a Rust file with the manifest, one adapter per page or method and the `app()` function.

- `typed.rs` adds the `routes` module and the table that `href!` reads while the app compiles.
- `view.rs` lowers `view!` markup. The macro and the dev server share it: hot patches are only correct while both lower the same way.
- `errors.rs` is the index of every code. A new code also needs an entry in the template's `AGENTS.md`; a test compares them.

The generated `app()` is what the [runtime](runtime.md) serves; `rusty dev` in the [command line](cli.md) sends the hot patches.
