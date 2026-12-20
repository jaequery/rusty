# Caching

> **Status: in progress for v1.** This page describes the decided design. The API is not in a released build yet; until it lands, every request renders fresh. This page will be updated with the final API when it ships.

Rusty renders on the server on every request by default. Caching and revalidation, in the style of Next.js incremental static regeneration (ISR), let a page be rendered once and served from a cache until it goes stale.

## The decided design

- **Per-route revalidation.** A page declares how long its rendered HTML stays fresh. Stale pages are served once more while a fresh copy renders in the background.
- **On the native server** the cache lives in memory.
- **On Cloudflare Workers** the cache uses the Cache API or KV, so cached pages are shared across requests to the same location.
- **On demand.** A route handler can mark a path stale after a write (for example after a `POST` that changes a post).

## Today

Until caching lands:

- Pages render on every request. Rendering is fast: a page is a Rust function.
- Put a CDN rule or a `cache-control` header from an API route (`Response::new(200).header("cache-control", "public, max-age=60")`) in front of data that changes rarely.
- Use [streaming](/docs/streaming) so slow data never holds up the rest of the page.
