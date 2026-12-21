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

# Streaming

Wrap a slow section in `<Suspense>`. The page shell (layouts, `<head>`, everything outside `<Suspense>`) is sent at once; each section follows when its data is ready.

```rust
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let id = req.param("id").unwrap_or_default().to_string();   // owned: the section outlives `req`
    view! {
        <h1>"Dashboard"</h1>
        <Suspense fallback={view! { <p class="animate-pulse">"Loading stats…"</p> }}>
            <Stats stats={load_stats(&id).await?} />           // `.await` and `?` work here
        </Suspense>
    }
}
```

## How it behaves

- The children of `<Suspense>` render in an `async move` block: use `.await`, and `?` for anything that converts into `Error`. Move owned values in (clone `String`s out of `req` first).
- Sections run concurrently, and they may nest.
- **With JavaScript**, the browser shows the `fallback`, then a tiny inline script swaps each section in as it arrives (out of order).
- **Without JavaScript**, and on a first visit, the response pauses at each section and continues in order, so the page is correct with scripts off.
- **Bots, `HEAD`, `Accept: text/markdown` and [client navigations](/docs/navigation)** (`x-rusty-nav: 1`) get the whole page at once.
- The response header `x-rusty-render` says which happened: `streamed-in-order`, `streamed-out-of-order` or `buffered`.

## Errors in a section

If a section fails (`Err` or a panic), the nearest `error.rs` renders in its place, without layouts, and the log shows `RUSTY-E050`. The status stays 200 because the shell was already sent.

## Function form

```rust
{suspense(view! { <p>"Loading…"</p> }, async move {
    let stats = load_stats(&id).await?;
    Ok(view! { <Stats stats={stats} /> })
})}
```

## On Workers

The Workers adapter streams too: a streamed page becomes a `ReadableStream` body, so the shell reaches the browser before the slow section on Cloudflare as well.

## Check it

```sh
curl -sN localhost:3000/dashboard          # the shell at once, the section later
curl -sI localhost:3000/dashboard | grep x-rusty-render
```

[← Previous

Metadata](/docs/metadata)
[Next →

Caching](/docs/caching)

On this page

- [How it behaves](#how-it-behaves)
- [Errors in a section](#errors-in-a-section)
- [Function form](#function-form)
- [On Workers](#on-workers)
- [Check it](#check-it)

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
