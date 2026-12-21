//! An A/B variant, chosen by middleware from a cookie (`/mw/ab`); cached per variant.
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

pub fn page(req: &Request) -> View {
    let bucket = req.param("bucket").unwrap_or_default().to_string();
    view! { <p class="variant">"variant " {bucket}</p> }
}
