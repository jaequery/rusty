---
type: code
title: Overview
description: What Rusty is and how its four crates fit together, from app/ files to a served page.
resource: crates/
---
Rusty is a server-rendered web framework in Rust with file routing, built for coding agents. A user's app depends on `rusty` and is driven by the `rusty` command.

- `rusty-build` runs in the app's `build.rs`: it scans `app/`, checks signatures and generates the route table.
- `rusty-macros` holds `view!`, `#[component]`, `#[island]`, `href!` and `t!`.
- `rusty` is the runtime: `App` takes a request and returns a response, with no server inside.
- `rusty-cli` creates, develops, builds, checks and tests apps, and embeds the starter templates.

The same `App` runs behind two adapters: hyper natively and `fetch` on Cloudflare Workers. Every error starts with a stable `RUSTY-` code listed in `rusty-build` and in the template's `AGENTS.md`.

See [runtime](runtime.md), [route generation](route-generation.md), [CLI](cli.md) and [hosting bundle](hosting-bundle.md).
