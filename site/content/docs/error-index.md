# Error index

Every Rusty diagnostic starts with a stable code. `RUSTY-E0xx` and `RUSTY-E1xx` codes come from routing, the CLI and the runtime; `RUSTY-V0xx` codes come from the `view!` and `#[component]` macros. A code never changes its meaning, and codes are never renumbered.

Each code below has an anchor: `/docs/error-index#rusty-e005`. In a project, the same index sits at the end of `AGENTS.md` (`AGENTS.md#rusty-e005`). This table is generated from the CLI's own error list at build time, so it always matches the release the site was built with.

## Every code

<!-- error-table -->

## Reading a diagnostic

```
[RUSTY-E070] app/page.rs:10:23: mismatched types (rustc E0308)
  hint: fix the Rust error at the file and line shown; `rustc --explain <code>` explains the rustc code
  docs: AGENTS.md#rusty-e070
```

The code, then the file and line, then the message. `hint` says how to fix it and `docs` is the anchor in the project's `AGENTS.md`.

With `--json` (`rusty build`, `rusty dev`, `rusty routes`, `rusty doctor`) it is one JSON object: `{"code","message","file","line","column","rustc_code","hint","docs"}`.
