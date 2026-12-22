# Images: `<Image>`, `/_rusty/image`, build-time copies, Open Graph images

New apps have none of this: `og` and `images` are off. Copy `bench/hero.jpg` to `public/images/`, add `app/images/page.rs`
(an `<Image>` with `width=1600 height=1000 sizes=.. priority`) and `app/opengraph_image.rs` as `add_images` in
`scripts/check-templates.sh` does, then turn the features on ("Optional features" in the template AGENTS.md).

| Check | Expect |
|---|---|
| `curl -s $URL/images \| grep -o '<img[^>]*>'` under `rusty dev` | `srcset` of `/_rusty/image?url=/images/hero.jpg&w=…&q=75&v=<hash8>` with `w` descriptors, `sizes`, `width="1600" height="1000"`, `fetchpriority="high"`, a `style` with the blurred preview |
| `curl -s -o /dev/null -w '%{content_type} %{size_download}\n' -H 'Accept: image/avif,image/webp' "$URL/_rusty/image?url=/images/hero.jpg&w=640"` | `image/webp` under `rusty dev` (it prefers WebP), `image/avif` after `rusty build` + `rusty start`; far smaller than the 371 KiB original |
| the same with `-H 'Accept: */*'` | `image/jpeg` |
| `w=641`, `url=https://evil.example/a.jpg`, `url=/../Cargo.toml` | `400` with `[RUSTY-E160] …`, `Cache-Control: no-store` |
| `rusty build` output | `rusty: resized 1 image in public/ → .rusty/images/ (…)`; `ls .rusty/images` shows `hero.<hash>.<w>.{avif,webp,jpg}` |
| `curl -s $URL/images` after `rusty build` + `rusty start` | a `<picture>` with `image/avif` and `image/webp` `<source>`s of `/_rusty/images/…` files; those answer `Cache-Control: public, max-age=31536000, immutable` |
| `curl -s -o og.png -w '%{content_type}\n' $URL/opengraph-image; file og.png` | `image/png`, `PNG image data, 1200 x 630`; a second request has `x-rusty-cache: HIT` |
| `curl -s $URL/ \| grep -o '<meta[^>]*image[^>]*>'` | `og:image` and `twitter:image` = `/opengraph-image`, `twitter:card` = `summary_large_image` |
| A real browser on `/images` (headless Chromium screenshot) | the photo renders; the request for it is one `/_rusty/image` (dev) or `/_rusty/images/*.avif` (build) URL |
