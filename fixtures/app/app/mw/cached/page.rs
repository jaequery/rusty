//! A cached page behind middleware that adds a header (and a cookie on `?greet`).
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn page() -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    view! { <p class="render">"render " {n}</p> }
}
