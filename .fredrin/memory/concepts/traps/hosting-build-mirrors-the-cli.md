---
type: traps
title: hosting-build.mjs mirrors the CLI
description: The hashes and size limits exist twice, in Rust and in plain Node, and must change together.
resource: [crates/rusty-cli/src/workers.rs, crates/rusty-cli/src/hosting.rs, crates/rusty-cli/templates/minimal/scripts/hosting-build.mjs]
---
Adding a directory to `SOURCE_DIRS` in `workers.rs` alone looks complete and breaks every deploy: the script hashes other files and reports `RUSTY-E108`. The same holds for `SOURCE_FILES`, the lockfile names, the line-ending rule and the limits in `hosting.rs`.

Projects already created keep their old copy of the script. Changing what the existing `source` field covers makes their bundles read as stale forever, so new inputs get a field of their own, as `npm` did.
