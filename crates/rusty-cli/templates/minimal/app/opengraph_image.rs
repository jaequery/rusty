//! The image shown when a link to this app is shared (Open Graph and Twitter cards): SVG
//! written with `view!`, rendered to a PNG at /opengraph-image. Every page below app/ gets
//! the `og:image` and `twitter:image` tags unless its metadata sets its own images.

use rusty::prelude::*;

/// The image size in pixels (1200 x 630 is what most sites show).
pub const SIZE: (u32, u32) = (1200, 630);

pub fn image() -> View {
    view! {
        <svg width="1200" height="630" viewBox="0 0 1200 630">
            <rect width="1200" height="630" fill="#0b0b0c" />
            <rect x="0" y="606" width="1200" height="24" fill="#e8553a" />
            <text x="80" y="140" font-family="monospace" font-size="28" fill="#e8553a">"BUILT WITH RUSTY"</text>
            <text x="80" y="330" font-size="96" font-weight="700" fill="#f4f1ea">"{{name}}"</text>
            <text x="80" y="410" font-size="36" fill="#9a968e">"Server-rendered Rust, with islands where it counts."</text>
        </svg>
    }
}
