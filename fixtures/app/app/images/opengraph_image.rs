//! The Open Graph image of /images: SVG from `view!`, rendered to a PNG.
use rusty::prelude::*;

pub const SIZE: (u32, u32) = (600, 315);

pub fn image() -> View {
    view! {
        <svg viewBox="0 0 600 315">
            <rect width="600" height="315" fill="#1b1b1f" />
            <text x="40" y="170" font-size="56" font-weight="700" fill="#e8553a">"Images"</text>
        </svg>
    }
}
