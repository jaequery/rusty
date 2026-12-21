//! Where middleware sends logged-out visitors of `/admin`.
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let next = req.query_param("next").unwrap_or_else(|| "/".into());
    view! { <h1>"Log in"</h1><p class="next">{next}</p> }
}
