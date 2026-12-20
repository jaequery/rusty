//! Wants caching, but reads a cookie: its output is personal and must never be stored.
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn page(req: &Request) -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    let who = req.header("cookie").unwrap_or("nobody").to_string();
    view! { <p class="render">"render " {n} " for " {who}</p> }
}
