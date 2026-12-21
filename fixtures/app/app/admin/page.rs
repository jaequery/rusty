//! Only for sessions with `admin = true` (checked by app/middleware.rs). Asks to be
//! cached: middleware loads the session, so a render is never stored.
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

pub fn page() -> View {
    view! { <h1>"Admin"</h1><p class="admin">"Welcome back"</p> }
}
