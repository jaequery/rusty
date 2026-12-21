//! A dynamic Open Graph image: one per param set of the page beside it (exported by
//! `rusty build --static`).
use rusty::prelude::*;

pub async fn image(req: &Request) -> View {
    let slug = req.param("slug").unwrap_or_default().to_string();
    view! { <text x="20" y="100" font-size="40" fill="#fff">{slug}</text> }
}
