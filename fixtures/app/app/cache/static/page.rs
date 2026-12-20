//! Cached until revalidated on demand (`force-static`).
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::cache::Dynamic;
use rusty::prelude::*;

pub const DYNAMIC: Dynamic = Dynamic::ForceStatic;

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn page(req: &Request) -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    let page = req.query_param("page").unwrap_or_default();
    view! { <h1>"Static"</h1><p class="render">"render " {n} " page " {page}</p> }
}
