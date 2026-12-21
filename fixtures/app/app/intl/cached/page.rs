//! A cached page that shows the detected locale: one cached copy per locale.
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(3600);

static RENDERS: AtomicU64 = AtomicU64::new(0);

pub fn page(req: &Request) -> View {
    let n = RENDERS.fetch_add(1, Ordering::SeqCst) + 1;
    view! { <h1>{t!("intl.title")}</h1><p class="render">{req.locale()} " " {n}</p> }
}
