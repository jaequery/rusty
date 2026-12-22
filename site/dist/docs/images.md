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

Docs · Build

# Images

Images are the heaviest bytes on most pages. Rusty has the image tools Next.js has (`next/image` and `next/og`), built in: an `<Image>` component that sends each browser a copy sized for its screen in the best format it reads, an optimizer behind it, copies made at build time so a static host or a Worker never resizes anything, and Open Graph images drawn with `view!`.

## Turning the features on

`<Image>` and its build-time copies work in every app. Two features of the `rusty` dependency are off in a new one, because they compile large crates:

| Feature | What it adds | While it is off |
| --- | --- | --- |
| `images` | the optimizer in the native server | `/_rusty/image` answers `307` to the original file; `rusty build` still writes the copies |
| `og` | `opengraph_image.rs`, natively and on Workers | the image's URL answers `501` `RUSTY-E165` |

To turn one on, edit `Cargo.toml`: add it to the features of `rusty` (`features = ["workers", "og"]`), and uncomment the `[profile.dev.package]` header at the end of the file with the lines marked for that feature. Those lines optimize the image crates in dev builds too, where they would otherwise be slow:

```toml
[profile.dev.package]
tiny-skia.opt-level = 3       # og
image.opt-level = 3           # images
zune-jpeg.opt-level = 3       # images
png.opt-level = 3             # images
fdeflate.opt-level = 3        # images
rav1e.opt-level = 3           # images
libwebp-sys.opt-level = 3     # images
```

## `<Image>`

```rust
use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <Image
            src="/images/hero.jpg"
            alt="Dark mountains under a red evening sky"
            width=1600
            height=1000
            sizes="(max-width: 720px) 100vw, 672px"
            priority
            class="h-auto w-full rounded-lg"
        />
    }
}
```

It renders an `<img>` that:

- **never shifts the layout**: `width` and `height` are set. Give one of them for a file in `public/` and the other follows from the file's aspect ratio. Give neither and the file's own size is used.
- **loads lazily**: `loading="lazy" decoding="async"`. `priority` loads it eagerly with `fetchpriority="high"` instead. Use it for the largest image above the fold.
- **shows a blurred preview** while it loads: an 8-pixel copy, made at build time and inlined as a CSS background under an SVG blur. Images with transparency get none. Turn it off with `placeholder=false`.
- **lists resized copies** in `srcset`. With `sizes`, every allowed width up to the image's own width is listed, with `w` descriptors. Without it, the copies that cover `width` at 1x and 2x are listed.

| Prop |  |
| --- | --- |
| `src` | required: a file in `public/` (`/images/hero.jpg`), or an `https://` URL allowed by `RUSTY_IMAGE_REMOTE_PATTERNS` |
| `alt` | required (`RUSTY-V030` without it): what the image shows. Use `alt=""` only for a decorative image |
| `width`, `height` | the rendered size in CSS pixels |
| `sizes` | how wide it is displayed at each viewport |
| `priority` | eager loading with `fetchpriority="high"` |
| `quality` | 1–100, default 75 |
| `class` | the `<img>`'s class |
| `placeholder` | `false` for no blurred preview |

SVG and GIF files are not resized. They render as a plain `<img>` with the same loading attributes. Outside `view!`, build one with `Image::new(src, alt).width(800).sizes("100vw")`.

## The optimizer: `/_rusty/image`

In `rusty dev`, each `srcset` candidate is a URL like `/_rusty/image?url=/images/hero.jpg&w=640&q=75&v=93ed9bd2`. The optimizer (the rusty feature `images`, [off in a new app](#turning-the-features-on)) does the following:

- It reads the file from `public/`, or fetches an allowed remote URL. It never follows redirects and times out after 15 s.
- It resizes the image to `w` with a Catmull-Rom filter, and never upscales.
- It encodes **AVIF** when the request's `Accept` lists `image/avif`, else **WebP** when it lists `image/webp`, else **PNG** for images with transparency and **JPEG** for the rest. `f=avif|webp|jpeg|png` forces a format. Under `rusty dev`, WebP wins over AVIF because AVIF encodes slowly.
- It answers with `Content-Type`, `Vary: Accept`, and `Cache-Control: public, max-age=31536000, immutable` when `v` matches the file's content hash (`<Image>` adds it). Without a matching `v` it sends `public, max-age=3600`, and `no-cache` under `rusty dev`.
- It keeps each result in the [cache](/docs/caching): in memory, plus on disk under `RUSTY_CACHE_DISK` (which `rusty start` sets).

It refuses anything else:

| Request | Answer |
| --- | --- |
| a width not in `RUSTY_IMAGE_SIZES` (default: 16, 32, 48, 64, 96, 128, 256, 384, 640, 750, 828, 1080, 1200, 1920, 2048, 3840) | `400` `RUSTY-E160` |
| a path outside `public/` (`..`, `//host`, `/_rusty/*`), a remote URL no pattern allows, a quality outside 1–100 | `400` `RUSTY-E160` |
| a file that is missing | `404` |
| a file that is not a JPEG, PNG, WebP or GIF | `422` `RUSTY-E161` |
| more than `RUSTY_IMAGE_MAX_BYTES` (default 20 MiB) or `RUSTY_IMAGE_MAX_PIXELS` (default 40 megapixels) | `413` `RUSTY-E162` |
| more resizes at once than `RUSTY_IMAGE_CONCURRENCY` (default: the number of CPUs) | `503` `RUSTY-E163` with `Retry-After: 1` |

A fixed list of widths means a visitor cannot make the server resize to thousands of sizes. Remote images need an explicit allowlist:

```sh
RUSTY_IMAGE_REMOTE_PATTERNS="https://images.example.com/photos/**, https://*.cdn.example.net"
```

A pattern is `[scheme://]host[:port][/path]`. The scheme defaults to `https`. `*.example.net` matches any subdomain, but not the bare domain. A path ending in `*` or `/**` is a prefix, and a pattern without a path allows any path.

The codecs are Rust crates: `image` for decoding and resizing, rav1e for AVIF, and the JPEG and PNG encoders. WebP uses libwebp, compiled from its bundled C source like SQLite for `db`. Nothing needs to be installed.

## Copies at build time

`rusty build`, `rusty build --static` and `rusty build --target workers` write every JPEG, PNG and WebP in `public/` to `.rusty/images/` before compiling. Each image gets every allowed width below its own width, plus its own width, in AVIF, WebP and JPEG (PNG when it has transparency). The files are named `<name>.<hash>.<width>.<ext>`. Unchanged images are skipped on the next build, and copies of removed images are deleted. The build prints what it did:

```
rusty: resized 1 image in public/ → .rusty/images/ (42 files, 16.2s; originals 371 KiB, AVIF at full size 214 KiB)
```

The app is compiled with that table. For those images, `<Image>` renders a `<picture>` whose AVIF and WebP `<source>`s and `<img>` point at the static files under `/_rusty/images/`:

```html
<picture>
  <source type="image/avif" srcset="/_rusty/images/hero.93ed9bd2.640.avif 640w, …" sizes="…">
  <source type="image/webp" srcset="/_rusty/images/hero.93ed9bd2.640.webp 640w, …" sizes="…">
  <img src="/_rusty/images/hero.93ed9bd2.1600.jpg" srcset="…" sizes="…" alt="…" width="1600" height="1000" …>
</picture>
```

The browser picks the format, so nothing is resized at request time and every file is cached forever. That is what makes images work in a static export (the copies are written to `dist/_rusty/images/`) and on Workers (they ship as static assets). An `<Image>` with another `quality`, or with a remote `src`, still uses the optimizer, so in a static export (which has no server) give it the default quality and a local file.

`rusty dev` records only sizes and previews (`.rusty/images/manifest.dev.json`), so editing an image does not wait for encoders. An image added while `rusty dev` runs is served through the optimizer at once, and gets its preview at the next rebuild.

## On Cloudflare Workers

The build-time copies cover every local image. For the optimizer itself (remote images, other qualities), a Worker has no codecs. With `RUSTY_IMAGE_RESIZING=cloudflare` (a var in `wrangler.jsonc`), it fetches the source through [Cloudflare Image Resizing](https://developers.cloudflare.com/images/transform-images/transform-via-workers/) (`cf.image`: the width, `scale-down`, the negotiated format and a quality level). It needs Image Transformations enabled on the zone. Without it, or when resizing fails, the optimizer answers `307` to the original file, which is then served as it is.

## Open Graph images

Put an `opengraph_image.rs` in any route folder:

```rust
// app/blog/[slug]/opengraph_image.rs
use rusty::prelude::*;

/// Optional; the default is 1200 x 630.
pub const SIZE: (u32, u32) = (1200, 630);

pub async fn image(req: &Request) -> Result<View> {
    let post = crate::posts::find(req.param("slug").unwrap_or_default())?;
    Ok(view! {
        <svg viewBox="0 0 1200 630">
            <rect width="1200" height="630" fill="#0b0b0c" />
            <text x="80" y="330" font-size="80" font-weight="700" fill="#f4f1ea">{post.title}</text>
        </svg>
    })
}
```

- It is served at the folder's URL plus `/opengraph-image` (here `/blog/:slug/opengraph-image`), as a PNG rendered with [resvg](https://github.com/linebender/resvg).
- `image` returns SVG markup written with `view!`. Markup that is not an `<svg>` is placed in one of `SIZE`, and an `<svg>` of another size is scaled to fill it.
- Text uses the bundled Inter (Regular and Bold, Latin). Every generic family (`sans-serif`, `monospace`, …) maps to it.
- It takes the same signatures as a page: sync or `async`, with or without `req`, returning `View` or `Result<View>`.
- **Metadata.** Every page in that folder and below gets `og:image` and `twitter:image` (plus `twitter:card` `summary_large_image`), unless its own metadata sets images. Set `RUSTY_SITE_URL=https://example.com` to make the URLs absolute, which most crawlers expect.
- **Caching.** Rendered once and cached like a page (`x-rusty-cache: HIT`), until [`revalidate_path`](/docs/caching) of the page it belongs to. It answers `Cache-Control: public, max-age=3600`.
- **Static export.** A static folder's image is written as `opengraph-image`. A dynamic folder's (`[slug]`) is written once per param set of the `page.rs` beside it, from its `generate_static_params()`. The file has no extension, so configure your host to serve it as `image/png` if it guesses types from names.

It needs the rusty feature `og`, [off in a new app](#turning-the-features-on). Without it the route answers `501` `RUSTY-E165`. A missing `image` fn is `RUSTY-E166`, and an `opengraph_image.rs` in a catch-all folder is `RUSTY-E167`.

## Errors

| Code | Meaning |
| --- | --- |
| `RUSTY-V030` | `<Image>` without `src` or `alt`, or with an unknown prop |
| `RUSTY-E160` | a bad or refused optimizer request |
| `RUSTY-E161` | the image could not be fetched, decoded or encoded |
| `RUSTY-E162` | the image is over the byte or pixel limit |
| `RUSTY-E163` | too many resizes at once |
| `RUSTY-E164` | `opengraph_image.rs` failed or returned invalid SVG |
| `RUSTY-E165` | `opengraph_image.rs` without the `og` feature |
| `RUSTY-E166` | `opengraph_image.rs` has no `pub fn image` |
| `RUSTY-E167` | `opengraph_image.rs` in a catch-all folder |
| `RUSTY-E168` | `rusty build` could not make the copies of an image (it is served through the optimizer instead) |

[← Previous

JS islands and npm](/docs/js-islands)
[Next →

Styling with Tailwind](/docs/styling)

On this page

- [Turning the features on](#turning-the-features-on)
- [<Image>](#image)
- [The optimizer: /_rusty/image](#the-optimizer-rusty-image)
- [Copies at build time](#copies-at-build-time)
- [On Cloudflare Workers](#on-cloudflare-workers)
- [Open Graph images](#open-graph-images)
- [Errors](#errors)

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
