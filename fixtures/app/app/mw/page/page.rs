//! The target of `/mw/old` (redirect) and `/mw/renamed` (rewrite).
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let from = req.query_param("from").unwrap_or_else(|| "direct".into());
    let path = req.path().to_string();
    view! { <p class="mw">"path " {path} " from " {from}</p> }
}
