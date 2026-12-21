//! A dynamic page that lists its params (sync `generate_static_params`), so it is static:
//! prerendered by `rusty build`, written by `rusty build --static` (tests/static_export.rs).
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::prelude::*;

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn generate_static_params() -> Vec<Params> {
    vec![
        Params::from([("slug", "one")]),
        Params::new().set("slug", "two words"),
    ]
}

pub fn page(req: &Request) -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    let slug = req.param("slug").unwrap_or_default().to_string();
    view! { <h1>"Static " {slug}</h1><p class="render">"render " {n}</p> }
}
