//! Loads and changes the session, then waits for `SESSION_GATE` before finishing:
//! lets a test run another request (a sign-out) in between.
use std::sync::atomic::Ordering;

use crate::components::{tick, SESSION_GATE};
use rusty::prelude::*;

pub async fn page(req: &Request) -> Result<View> {
    let session = req.session().await?;
    let visits = session.get::<u64>("visits").unwrap_or(0) + 1;
    session.insert("visits", &visits)?;
    while !SESSION_GATE.load(Ordering::SeqCst) {
        tick(1, ()).await;
    }
    Ok(view! { <p class="visits">"visits " {visits}</p> })
}
