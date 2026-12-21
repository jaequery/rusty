//! Images: the [`Image`] component, the `/_rusty/image` optimizer and Open Graph images.
//!
//! `<Image src="/hero.jpg" alt="A hero" width=1200 height=600 sizes="100vw" />` renders an
//! `<img>` that never shifts the layout (`width`/`height`), loads lazily
//! (`loading="lazy" decoding="async"`, or eagerly with `fetchpriority="high"` when
//! `priority`), shows a blurred preview while it loads, and lists resized copies in
//! `srcset`:
//!
//! * Under `rusty dev` (and whenever the build did not pre-generate variants), each copy is
//!   a `/_rusty/image?url=/hero.jpg&w=640&q=75` URL. The optimizer behind it (feature
//!   `images`, native) resizes the file from `public/` and encodes AVIF, WebP or JPEG/PNG
//!   from the request's `Accept`. Only the widths in [`allowed_widths`] are accepted, local
//!   files must be in `public/`, and remote URLs must match `RUSTY_IMAGE_REMOTE_PATTERNS`.
//! * After `rusty build` (native, `--static` and `--target workers`), every image in
//!   `public/` has AVIF, WebP and JPEG/PNG copies in `.rusty/images/`. `<Image>` then renders
//!   a `<picture>` whose sources point at those static files under `/_rusty/images/`, so
//!   nothing is resized while serving and a static host can serve them.
//!
//! The intrinsic size and the blurred preview (a tiny PNG) come from `.rusty/images/manifest.json`,
//! written by `rusty dev` and `rusty build` and compiled into the app (see [`ImageInfo`]).
//!
//! `opengraph_image.rs` (feature `og`): a route folder may export `pub fn image(req: &Request)
//! -> View` returning SVG markup (written with `view!`) and `pub const SIZE: (u32, u32)`.
//! It is served as `<folder>/opengraph-image` (a PNG rendered with resvg and a bundled
//! Inter font), and the pages in and below that folder get `og:image` and `twitter:image`.

#[cfg(all(feature = "images", not(target_arch = "wasm32")))]
mod codec;
#[cfg(feature = "og")]
mod og;
mod serve;

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::view::{escape_into, Component, IntoView, View};

#[cfg(all(feature = "images", not(target_arch = "wasm32")))]
pub use codec::{optimize, probe, variants, Optimized, Probe};
#[cfg(feature = "og")]
pub use og::render_png;
pub(crate) use serve::serve;
#[doc(hidden)]
pub use serve::{og_image_response, og_metadata};

/// The optimizer endpoint: `/_rusty/image?url=/hero.jpg&w=640&q=75`.
pub const IMAGE_PATH: &str = "/_rusty/image";
/// URL prefix of the build-time variants (from `.rusty/images/`).
pub const IMAGES_URL_PREFIX: &str = "/_rusty/images/";
/// The widths the optimizer accepts unless `RUSTY_IMAGE_SIZES` sets others (the device and
/// image sizes Next.js uses).
pub const DEFAULT_SIZES: &[u32] = &[
    16, 32, 48, 64, 96, 128, 256, 384, 640, 750, 828, 1080, 1200, 1920, 2048, 3840,
];
/// The quality used when `<Image>` sets none (and the one build-time variants use).
pub const DEFAULT_QUALITY: u8 = 75;
/// The size of an Open Graph image when `opengraph_image.rs` exports no `SIZE`.
pub const OG_SIZE: (u32, u32) = (1200, 630);

/// An output format of the optimizer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// `image/avif`.
    Avif,
    /// `image/webp`.
    Webp,
    /// `image/jpeg`.
    Jpeg,
    /// `image/png`.
    Png,
}

impl Format {
    /// The `Content-Type`.
    pub fn mime(self) -> &'static str {
        match self {
            Format::Avif => "image/avif",
            Format::Webp => "image/webp",
            Format::Jpeg => "image/jpeg",
            Format::Png => "image/png",
        }
    }

    /// The file extension.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Avif => "avif",
            Format::Webp => "webp",
            Format::Jpeg => "jpg",
            Format::Png => "png",
        }
    }

    /// `avif`, `webp`, `jpeg`/`jpg` or `png`.
    pub fn parse(s: &str) -> Option<Format> {
        match s.to_ascii_lowercase().as_str() {
            "avif" => Some(Format::Avif),
            "webp" => Some(Format::Webp),
            "jpeg" | "jpg" => Some(Format::Jpeg),
            "png" => Some(Format::Png),
            _ => None,
        }
    }
}

/// The formats a client accepts besides JPEG and PNG (from its `Accept` header).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accepts {
    /// `image/avif`.
    pub avif: bool,
    /// `image/webp`.
    pub webp: bool,
}

impl Accepts {
    /// Reads an `Accept` header (`image/avif,image/webp,*/*`); `q=0` excludes a type.
    pub fn from_header(accept: &str) -> Accepts {
        let mut out = Accepts::default();
        for part in accept.split(',') {
            let mut fields = part.split(';');
            let mime = fields.next().unwrap_or("").trim().to_ascii_lowercase();
            let refused = fields.any(|p| {
                let p = p.trim();
                p.strip_prefix("q=")
                    .and_then(|q| q.trim().parse::<f32>().ok())
                    .is_some_and(|q| q <= 0.0)
            });
            if refused {
                continue;
            }
            match mime.as_str() {
                "image/avif" => out.avif = true,
                "image/webp" => out.webp = true,
                _ => {}
            }
        }
        out
    }
}

/// What the build knows about one image in `public/`: generated from
/// `.rusty/images/manifest.json` and registered by the generated `app()`
/// ([`App::with_images`](crate::App::with_images)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    /// Its URL: `/hero.jpg`.
    pub src: &'static str,
    /// Intrinsic width in pixels.
    pub width: u32,
    /// Intrinsic height in pixels.
    pub height: u32,
    /// The blurred preview: a `data:image/png;base64,…` URL of a few pixels, or `""` (images
    /// with transparency get none).
    pub blur: &'static str,
    /// A hash of the file's bytes ([`content_hash`]): the `v` of optimizer URLs.
    pub hash: &'static str,
    /// Pre-generated copies (after `rusty build`), sorted by format then width.
    pub variants: &'static [Variant],
}

/// One pre-generated copy of an image, served from `/_rusty/images/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variant {
    /// Its width in pixels.
    pub width: u32,
    /// Its format.
    pub format: Format,
    /// Its URL: `/_rusty/images/hero.1a2b3c4d.640.avif`.
    pub url: &'static str,
}

static TABLE: OnceLock<&'static [ImageInfo]> = OnceLock::new();

/// Registers the build's image table (the first registration wins).
pub(crate) fn register(table: &'static [ImageInfo]) {
    let _ = TABLE.set(table);
}

/// What the build recorded about the `public/` image at `src` (`/hero.jpg`).
pub fn image_info(src: &str) -> Option<&'static ImageInfo> {
    let table = TABLE.get()?;
    table
        .binary_search_by(|i| i.src.cmp(src))
        .ok()
        .map(|i| &table[i])
}

/// The widths the optimizer accepts, ascending: `RUSTY_IMAGE_SIZES` (comma-separated
/// pixels), else [`DEFAULT_SIZES`]. `srcset` only uses these, so a visitor cannot ask for
/// arbitrary sizes.
pub fn allowed_widths() -> &'static [u32] {
    static WIDTHS: OnceLock<Vec<u32>> = OnceLock::new();
    WIDTHS.get_or_init(|| {
        crate::config::config_var("RUSTY_IMAGE_SIZES")
            .map(|v| parse_widths(&v))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| DEFAULT_SIZES.to_vec())
    })
}

/// Parses `RUSTY_IMAGE_SIZES`: comma- or space-separated widths from 1 to 8192 pixels.
pub fn parse_widths(value: &str) -> Vec<u32> {
    let mut widths: Vec<u32> = value
        .split([',', ' '])
        .filter_map(|w| w.trim().parse().ok())
        .filter(|w| (1..=8192).contains(w))
        .collect();
    widths.sort_unstable();
    widths.dedup();
    widths
}

/// The widths the build pre-generates for an image `intrinsic` pixels wide: every allowed
/// width below it, plus the intrinsic width (images are never upscaled).
pub fn variant_widths(intrinsic: u32, allowed: &[u32]) -> Vec<u32> {
    let mut widths: Vec<u32> = allowed.iter().copied().filter(|&w| w < intrinsic).collect();
    widths.push(intrinsic);
    widths
}

/// A short hash of a file's bytes (64-bit FNV-1a, 16 hex digits): the `v` of optimizer
/// URLs and part of the variant file names.
pub fn content_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The optimizer URL for `src` at `width` and `quality`.
pub fn image_url(src: &str, width: u32, quality: u8) -> String {
    let mut url = format!("{IMAGE_PATH}?url={}&w={width}&q={quality}", encode(src));
    if let Some(info) = image_info(src) {
        url.push_str("&v=");
        url.push_str(&info.hash[..8.min(info.hash.len())]);
    }
    url
}

/// Percent-encodes a URL for a query value (keeps `/` and the unreserved characters).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// An optimized image: `<img>` with `srcset`, intrinsic size, lazy loading and a blurred
/// preview. Write it in `view!` (`alt` is required, `RUSTY-V030`):
///
/// ```ignore
/// <Image src="/hero.jpg" alt="Mountains at dawn" width=1200 height=600 sizes="100vw" priority />
/// ```
///
/// * `src`: a file in `public/` (`/hero.jpg`) or an `https://` URL allowed by
///   `RUSTY_IMAGE_REMOTE_PATTERNS`. SVG and GIF files are not resized.
/// * `width`/`height`: the rendered size in CSS pixels. Either may be left out for a
///   `public/` file: the other follows from its intrinsic size.
/// * `sizes`: how wide it is displayed (`"(max-width: 768px) 100vw, 50vw"`). With `sizes`,
///   `srcset` lists every allowed width; without, the 1x and 2x copies of `width`.
/// * `priority`: for the largest image above the fold (eager, `fetchpriority="high"`).
/// * `quality` (1–100, default 75), `class`, `placeholder=false` (no blurred preview).
///
/// Without `alt` it does not compile (`RUSTY-V030`):
///
/// ```compile_fail
/// use rusty::prelude::*;
/// let _ = view! { <Image src="/hero.jpg" width=1200 /> };
/// ```
#[derive(Clone, Debug)]
pub struct Image {
    src: String,
    alt: String,
    width: Option<u32>,
    height: Option<u32>,
    sizes: Option<String>,
    priority: bool,
    quality: Option<u8>,
    class: Option<String>,
    placeholder: bool,
}

impl Image {
    /// An image of `src` described by `alt` (`""` for a decorative image).
    pub fn new(src: impl Into<String>, alt: impl Into<String>) -> Self {
        Image {
            src: src.into(),
            alt: alt.into(),
            width: None,
            height: None,
            sizes: None,
            priority: false,
            quality: None,
            class: None,
            placeholder: true,
        }
    }

    /// The rendered width in CSS pixels.
    pub fn width(mut self, width: u32) -> Self {
        self.width = Some(width);
        self
    }

    /// The rendered height in CSS pixels.
    pub fn height(mut self, height: u32) -> Self {
        self.height = Some(height);
        self
    }

    /// The `sizes` attribute: how wide the image is displayed at each viewport.
    pub fn sizes(mut self, sizes: impl Into<String>) -> Self {
        self.sizes = Some(sizes.into());
        self
    }

    /// Loads it eagerly with `fetchpriority="high"` (the main image above the fold).
    pub fn priority(mut self, priority: bool) -> Self {
        self.priority = priority;
        self
    }

    /// Encoder quality, 1–100 (default 75).
    pub fn quality(mut self, quality: u8) -> Self {
        self.quality = Some(quality.clamp(1, 100));
        self
    }

    /// The `class` attribute of the `<img>`.
    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = Some(class.into());
        self
    }

    /// Whether to show the blurred preview while it loads (default `true`).
    pub fn placeholder(mut self, placeholder: bool) -> Self {
        self.placeholder = placeholder;
        self
    }
}

/// How `srcset` describes its candidates.
#[derive(Debug, PartialEq, Eq)]
enum Descriptor {
    /// `640w`, with `sizes`.
    Width,
    /// `1x`, `2x`.
    Density,
}

/// The widths `srcset` lists (each one an allowed width) and how they are described. Like
/// Next.js: every allowed width with `sizes` (or without a width), else the allowed widths
/// covering 1x and 2x. Widths past the intrinsic one stop at the first that covers it.
fn srcset_widths(
    width: Option<u32>,
    sizes: Option<&str>,
    intrinsic: Option<u32>,
    allowed: &[u32],
) -> (Vec<u32>, Descriptor) {
    let cover = |x: u32| {
        allowed
            .iter()
            .copied()
            .find(|&a| a >= x)
            .or_else(|| allowed.last().copied())
    };
    match width {
        Some(w) if sizes.is_none() => {
            let mut out = Vec::new();
            for x in [w, w.saturating_mul(2)] {
                let x = intrinsic.map_or(x, |i| x.min(i));
                if let Some(a) = cover(x) {
                    if !out.contains(&a) {
                        out.push(a);
                    }
                }
            }
            (out, Descriptor::Density)
        }
        _ => {
            let out = match intrinsic.and_then(cover) {
                Some(limit) => allowed.iter().copied().filter(|&a| a <= limit).collect(),
                None => allowed.to_vec(),
            };
            (out, Descriptor::Width)
        }
    }
}

/// `width`/`height` from the props, completed from the intrinsic size.
fn dimensions(
    width: Option<u32>,
    height: Option<u32>,
    info: Option<&ImageInfo>,
) -> (Option<u32>, Option<u32>) {
    let scale = |a: u32, b: u32, c: u32| {
        if b == 0 {
            0
        } else {
            ((u64::from(a) * u64::from(c) + u64::from(b) / 2) / u64::from(b)) as u32
        }
    };
    match (width, height, info) {
        (Some(w), Some(h), _) => (Some(w), Some(h)),
        (Some(w), None, Some(i)) => (Some(w), Some(scale(w, i.width, i.height))),
        (None, Some(h), Some(i)) => (Some(scale(h, i.height, i.width)), Some(h)),
        (None, None, Some(i)) => (Some(i.width), Some(i.height)),
        (w, h, None) => (w, h),
    }
}

/// The blurred preview as a CSS background: the tiny PNG under an SVG blur filter (the
/// same technique as Next.js), so it looks smooth at any size.
fn blur_style(blur: &str, width: u32, height: u32) -> String {
    let (bw, bh) = if width >= height {
        (40 * 8, (40 * 8 * height / width.max(1)).max(1))
    } else {
        ((40 * 8 * width / height.max(1)).max(1), 40 * 8)
    };
    format!(
        "color:transparent;background-size:cover;background-position:50% 50%;background-repeat:no-repeat;\
background-image:url(\"data:image/svg+xml;charset=utf-8,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {bw} {bh}'%3E\
%3Cfilter id='b' color-interpolation-filters='sRGB'%3E%3CfeGaussianBlur stdDeviation='20'/%3E\
%3CfeColorMatrix values='1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 0 0 0 100 -1' result='s'/%3E\
%3CfeFlood x='0' y='0' width='100%25' height='100%25'/%3E%3CfeComposite operator='out' in='s'/%3E\
%3CfeComposite in2='SourceGraphic'/%3E%3CfeGaussianBlur stdDeviation='20'/%3E%3C/filter%3E\
%3Cimage width='100%25' height='100%25' x='0' y='0' preserveAspectRatio='none' style='filter: url(%23b);' href='{blur}'/%3E%3C/svg%3E\")"
    )
}

fn attr(buf: &mut String, name: &str, value: &str) {
    buf.push(' ');
    buf.push_str(name);
    buf.push_str("=\"");
    escape_into(value, buf);
    buf.push('"');
}

/// Whether `src` is resized at all: SVG and GIF files (animations) are served as they are.
fn optimizable(src: &str) -> bool {
    let path = src
        .split(['?', '#'])
        .next()
        .unwrap_or(src)
        .to_ascii_lowercase();
    !(path.ends_with(".svg") || path.ends_with(".gif") || path.starts_with("data:"))
}

impl Component for Image {
    fn render(self) -> View {
        let local = self.src.starts_with('/') && !self.src.starts_with("//");
        let info = if local { image_info(&self.src) } else { None };
        let (width, height) = dimensions(self.width, self.height, info);
        let quality = self.quality.unwrap_or(DEFAULT_QUALITY);
        let mut buf = String::with_capacity(512);

        // The `<img>` attributes every variant shares.
        let mut common = String::new();
        attr(&mut common, "alt", &self.alt);
        if let Some(w) = width {
            attr(&mut common, "width", &w.to_string());
        }
        if let Some(h) = height {
            attr(&mut common, "height", &h.to_string());
        }
        if self.priority {
            common.push_str(" fetchpriority=\"high\" loading=\"eager\"");
        } else {
            common.push_str(" loading=\"lazy\"");
        }
        common.push_str(" decoding=\"async\"");
        if let Some(class) = &self.class {
            attr(&mut common, "class", class);
        }
        if let (true, Some(info), Some(w), Some(h)) = (self.placeholder, info, width, height) {
            if !info.blur.is_empty() && optimizable(&self.src) {
                attr(&mut common, "style", &blur_style(info.blur, w, h));
            }
        }

        if !optimizable(&self.src) {
            buf.push_str("<img");
            attr(&mut buf, "src", &self.src);
            buf.push_str(&common);
            buf.push('>');
            return View::from_trusted_html(buf);
        }

        // Pre-generated variants (after `rusty build`): a `<picture>` of static files.
        if let Some(info) = info.filter(|i| !i.variants.is_empty() && quality == DEFAULT_QUALITY) {
            let sizes = match (&self.sizes, width) {
                (Some(s), _) => s.clone(),
                (None, Some(w)) => format!("{w}px"),
                (None, None) => "100vw".into(),
            };
            let have: Vec<u32> = {
                let mut w: Vec<u32> = info.variants.iter().map(|v| v.width).collect();
                w.sort_unstable();
                w.dedup();
                w
            };
            // Without `sizes`, only the copies covering 1x and 2x.
            let wanted: Vec<u32> = match (self.sizes.is_none(), width) {
                (true, Some(_)) => srcset_widths(width, None, Some(info.width), &have).0,
                _ => have,
            };
            let srcset = |format: Format| -> String {
                info.variants
                    .iter()
                    .filter(|v| v.format == format && wanted.contains(&v.width))
                    .map(|v| format!("{} {}w", v.url, v.width))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let fallback = if info.variants.iter().any(|v| v.format == Format::Png) {
                Format::Png
            } else {
                Format::Jpeg
            };
            buf.push_str("<picture>");
            for format in [Format::Avif, Format::Webp] {
                let set = srcset(format);
                if !set.is_empty() {
                    buf.push_str("<source");
                    attr(&mut buf, "type", format.mime());
                    attr(&mut buf, "srcset", &set);
                    attr(&mut buf, "sizes", &sizes);
                    buf.push('>');
                }
            }
            let set = srcset(fallback);
            let src = info
                .variants
                .iter()
                .filter(|v| v.format == fallback && wanted.contains(&v.width))
                .map(|v| v.url)
                .next_back()
                .unwrap_or(info.src);
            buf.push_str("<img");
            attr(&mut buf, "src", src);
            if !set.is_empty() {
                attr(&mut buf, "srcset", &set);
                attr(&mut buf, "sizes", &sizes);
            }
            buf.push_str(&common);
            buf.push_str("></picture>");
            return View::from_trusted_html(buf);
        }

        // Resized on request by the optimizer.
        let (widths, descriptor) = srcset_widths(
            width,
            self.sizes.as_deref(),
            info.map(|i| i.width),
            allowed_widths(),
        );
        let srcset: Vec<String> = widths
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                let d = match descriptor {
                    Descriptor::Width => format!("{w}w"),
                    Descriptor::Density => format!("{}x", i + 1),
                };
                format!("{} {d}", image_url(&self.src, w, quality))
            })
            .collect();
        let src = widths
            .last()
            .map(|&w| image_url(&self.src, w, quality))
            .unwrap_or_else(|| self.src.clone());
        buf.push_str("<img");
        attr(&mut buf, "src", &src);
        if !srcset.is_empty() {
            attr(&mut buf, "srcset", &srcset.join(", "));
        }
        if descriptor == Descriptor::Width {
            attr(&mut buf, "sizes", self.sizes.as_deref().unwrap_or("100vw"));
        }
        buf.push_str(&common);
        buf.push('>');
        View::from_trusted_html(buf)
    }
}

impl IntoView for Image {
    fn render_to(self, buf: &mut String) {
        buf.push_str(self.render().as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_widths_cover_1x_and_2x() {
        let (w, d) = srcset_widths(Some(300), None, None, DEFAULT_SIZES);
        assert_eq!(w, vec![384, 640]);
        assert_eq!(d, Descriptor::Density);
        // Never past the intrinsic width.
        let (w, _) = srcset_widths(Some(300), None, Some(400), DEFAULT_SIZES);
        assert_eq!(w, vec![384, 640]);
        let (w, _) = srcset_widths(Some(300), None, Some(300), DEFAULT_SIZES);
        assert_eq!(w, vec![384]);
    }

    #[test]
    fn sizes_lists_every_width_up_to_the_intrinsic_one() {
        let (w, d) = srcset_widths(Some(800), Some("100vw"), Some(1000), DEFAULT_SIZES);
        assert_eq!(d, Descriptor::Width);
        assert_eq!(w.last(), Some(&1080));
        assert_eq!(w.first(), Some(&16));
        let (w, _) = srcset_widths(None, None, None, DEFAULT_SIZES);
        assert_eq!(w.len(), DEFAULT_SIZES.len());
    }

    #[test]
    fn dimensions_follow_the_aspect_ratio() {
        let info = ImageInfo {
            src: "/a.jpg",
            width: 2000,
            height: 1000,
            blur: "",
            hash: "0",
            variants: &[],
        };
        assert_eq!(
            dimensions(Some(600), None, Some(&info)),
            (Some(600), Some(300))
        );
        assert_eq!(
            dimensions(None, Some(100), Some(&info)),
            (Some(200), Some(100))
        );
        assert_eq!(
            dimensions(None, None, Some(&info)),
            (Some(2000), Some(1000))
        );
        assert_eq!(dimensions(Some(5), None, None), (Some(5), None));
    }

    #[test]
    fn widths_and_hashes() {
        assert_eq!(parse_widths("640, 32 x 99999,640"), vec![32, 640]);
        assert_eq!(variant_widths(700, DEFAULT_SIZES).last(), Some(&700));
        assert_eq!(content_hash(b""), "cbf29ce484222325");
        assert_eq!(encode("/a b?.jpg"), "/a%20b%3F.jpg");
    }
}
