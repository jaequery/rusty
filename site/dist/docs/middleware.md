[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

[Docs index](/docs)

Start

- [Getting started](/docs/getting-started)

Core

- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)
- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)
- [Navigation](/docs/navigation)
- [Islands](/docs/islands)
- [JS islands and npm](/docs/js-islands)

Build

- [Images](/docs/images)
- [Styling with Tailwind](/docs/styling)
- [Database](/docs/database)
- [Testing](/docs/testing)
- [Static generation](/docs/static-export)
- [Deploying](/docs/deploying)

Agents

- [Agent tooling](/docs/agent-tooling)
- [Error index](/docs/error-index)

Project

- [Benchmarks](/docs/benchmarks)

Docs · Core

# Middleware

`app/middleware.rs` runs before route matching, like Next.js `middleware.ts`. Use it to protect whole sections of an app (`/admin/*`, `/app/*`), redirect old URLs, rewrite one URL to another route, or add response headers, in one place instead of on every page. It runs on the native server and on Cloudflare Workers, for buffered and streamed pages alike.

## Gate a section

```rust
// app/middleware.rs
use rusty::prelude::*;

pub const MATCHER: &[&str] = &["/admin", "/admin/*rest"];

pub async fn middleware(req: &Request) -> Result<Next> {
    let session = req.session().await?;
    if session.get::<bool>("admin") != Some(true) {
        return Ok(Next::Redirect(format!("/login?next={}", req.path())));
    }
    req.set_response_header("x-frame-options", "DENY");
    Ok(Next::Continue)
}
```

A logged-out visitor of `/admin` or anything below it gets a `307` to `/login`; a session with `admin = true` sees the page. Set the flag where you sign people in, after checking their password, and call `session.regenerate_id()?` there (see [Cookies and sessions](/docs/cookies-and-sessions)).

## What middleware returns

| `Next` | What happens |
| --- | --- |
| `Next::Continue` | the route runs as usual |
| `Next::Redirect(url)` | `307 Temporary Redirect` to `url` |
| `Next::Rewrite("/other?x=1")` | the route for `/other` answers, while the browser keeps its URL; params come from the new path, and its query (if any) replaces the old one |
| `Next::Respond(response)` | that response is sent and no route runs |

`middleware` takes `req: &Request`, may be `async`, and returns `Next` or `Result<Next>`. An `Err` renders `error.rs` (or `not_found.rs` for `Error::not_found()`); a panic is a 500.

Headers set with `req.set_response_header(name, value)` and cookies set with `req.set_cookie(..)` are added to the response whatever the outcome, so security headers or a visitor cookie need no route code. A header replaces the route's header of the same name, except `vary`, whose values are merged. Invalid names, values with line breaks, `set-cookie` (use `set_cookie`) and framework headers such as `content-length` are dropped with `RUSTY-E114`.

On a URL served by an API route, an `Err` from middleware is answered as JSON, like a handler's error: `{"error":{"status":401,"message":"…"}}`.

A rewrite is matched once more against the routes, and middleware does not run again for it, so a rewrite cannot loop. Its target must be a path on this site: `//host`, a full URL, a `#fragment` or `/_rusty/*` are `RUSTY-E113` and a 500. Use a redirect for other sites.

## Choosing paths

`MATCHER` lists route patterns in the same syntax as the route table: `/pricing`, `/u/:id`, `/admin/*rest`. A `*rest` segment needs at least one segment, so `/admin/*rest` does not match `/admin` itself: list both. Without `MATCHER`, middleware runs for every path. It must be a `pub const` list of string literals; the build checks every pattern (`RUSTY-E112`).

To treat paths differently inside one middleware, use `req.matches("/admin/*rest")`, which matches the way the router does. Never compare `req.path()` as a string: it is the raw path, and `//admin` or `/%61dmin` reach the `/admin` route too.

Framework and static files never reach middleware, even when a pattern matches them: `/_rusty/*` (the navigation script, island assets, the route table), `/llms.txt`, `/AGENTS.md` and everything in `public/`. Middleware runs for every method, and for URLs with no route, before the 404 page.

Only `app/middleware.rs` is used. A `middleware.rs` in a sub-folder fails the build with `RUSTY-E110`: narrow the root one with `MATCHER` instead.

## Middleware and the page cache

Middleware runs before the [page cache](/docs/caching) is read, on every request:

- A gate protects cached pages too, and a redirect or a `Respond` is never cached.
- Headers it sets are added to every response, a `HIT` included, and never stored with the page.
- If it loads the session or sets a cookie, the page is rendered for this request only (`x-rusty-cache: BYPASS`), so one visitor's page is never served to another.
- A rewrite is cached under the rewritten path. Picking a variant from a cookie (`/` → `/variant/b`) keeps one cached copy per variant.

## Checking it

`rusty routes` prints a `middleware:` line with the paths it runs for, and `rusty routes --json` and `/_rusty/routes.json` have a `middleware` key: `{"file": "app/middleware.rs", "matcher": ["/admin", "/admin/*rest"], "async": true}`, or `null` without one.

[← Previous

Cookies and sessions](/docs/cookies-and-sessions)
[Next →

Internationalization](/docs/i18n)

On this page

- [Gate a section](#gate-a-section)
- [What middleware returns](#what-middleware-returns)
- [Choosing paths](#choosing-paths)
- [Middleware and the page cache](#middleware-and-the-page-cache)
- [Checking it](#checking-it)

Agents: request this page with Accept: text/markdown.

[rusty](/)

A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app.

Docs

- [Getting started](/docs/getting-started)
- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)

Build and ship

- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)

For agents

- [/llms.txt](/llms.txt) every doc, as an index
- [/docs/agent-tooling](/docs/agent-tooling) AGENTS.md, routes.json, doctor
- [/docs/error-index](/docs/error-index) every RUSTY-* code

MIT or Apache-2.0 Rendered on the server · client navigation in 4 KB of JS
