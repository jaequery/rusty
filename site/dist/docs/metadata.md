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

# Metadata

Export `metadata()` from a `page.rs` or `layout.rs` to set the `<title>`, description, canonical URL and social tags. Do not write `<title>` or `<meta name="description">` by hand: Rusty merges every `metadata()` in the layout chain and inserts the tags, HTML-escaped, before `</head>`.

## Defaults in the root layout

```rust
use rusty::prelude::*;

// app/layout.rs
pub fn metadata() -> Metadata {
    Metadata::new()
        .title("Acme")
        .title_template("%s · Acme")
        .description("Acme makes things")
}
```

## Per page

```rust
// app/blog/[slug]/page.rs: the title becomes "Hello · Acme"
pub async fn metadata(req: &Request) -> Result<Metadata> {
    let slug = req.param("slug").unwrap_or_default();
    Ok(Metadata {
        title: Some(slug.to_string()),
        canonical: Some(format!("https://acme.dev/blog/{slug}")),
        open_graph: Some(OpenGraph {
            kind: Some("article".into()),
            images: vec!["https://acme.dev/og.png".into()],
            ..Default::default()
        }),
        twitter: Some(Twitter { card: Some("summary_large_image".into()), ..Default::default() }),
        ..Default::default()
    })
}
```

`metadata()` may be sync or async, with or without `req`, and may return `Metadata` or `Result<Metadata>`. It runs alongside the page; an `Err` fails the page.

## Fields

| Field | Tag |
| --- | --- |
| `title`, `title_template`, `absolute_title` | `<title>`; `absolute_title` skips templates |
| `description`, `keywords`, `robots` | `<meta name=...>` |
| `canonical` | `<link rel="canonical">` |
| `open_graph` | `og:title`, `og:description`, `og:url`, `og:site_name`, `og:type`, `og:locale`, `og:image` |
| `twitter` | `twitter:card`, `twitter:title`, `twitter:description`, `twitter:site`, `twitter:creator`, `twitter:image` |
| `icons` | `<link rel="icon">`: `Icon::new("/favicon.svg").mime("image/svg+xml")` |
| `other` | any `<meta name content>`: `.meta(name, content)` |

## Merging

Merging goes from the outermost layout to the page. The deeper file wins field by field, inside `open_graph` and `twitter` too. A `title_template` applies to titles set below the file that declares it.

## Open Graph images

Static images are fine: put them in `public/og/` and reference them with an absolute URL. This site builds the URL from the request's `Host` header, so the same code is right on `localhost:3000`, under `wrangler dev` and on its public address.

[← Previous

Data loading](/docs/data-loading)
[Next →

Streaming](/docs/streaming)

On this page

- [Defaults in the root layout](#defaults-in-the-root-layout)
- [Per page](#per-page)
- [Fields](#fields)
- [Merging](#merging)
- [Open Graph images](#open-graph-images)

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
