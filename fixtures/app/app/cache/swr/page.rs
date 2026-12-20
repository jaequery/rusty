//! Cached for one second, then stale-while-revalidate.
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(1);

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn page() -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    view! { <p class="render">"render " {n}</p> }
}
