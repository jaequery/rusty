//! A catch-all page whose params come from an async, fallible `generate_static_params`.
use rusty::prelude::*;

pub async fn generate_static_params() -> Result<Vec<Params>> {
    let rests = async { vec!["guides/intro", "faq"] }.await;
    Ok(rests
        .into_iter()
        .map(|rest| Params::from([("rest", rest)]))
        .collect())
}

pub fn page(req: &Request) -> View {
    let rest = req.param("rest").unwrap_or_default().to_string();
    view! { <h1>"Async " {rest}</h1> }
}
