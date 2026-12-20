//! `force-dynamic` wins over `REVALIDATE`: never cached.
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::cache::Dynamic;
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);
pub const DYNAMIC: Dynamic = Dynamic::ForceDynamic;

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn page() -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    view! { <p class="render">"render " {n}</p> }
}
