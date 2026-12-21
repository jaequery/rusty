//! A cached page with a form: the token goes in after the cache.
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

pub fn page() -> View {
    view! { <form method="post"><button>"Go"</button></form> }
}

pub fn action() -> ActionResult {
    ActionResult::ok()
}
