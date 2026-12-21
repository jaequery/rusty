//! Counts visits in the session. Asks to be cached, but reads the session: never stored.
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

pub async fn page(req: &Request) -> Result<View> {
    let session = req.session().await?;
    if req.query_param("clear").is_some() {
        session.clear()?;
        return Ok(view! { <p class="visits">"cleared"</p> });
    }
    if req.query_param("regenerate").is_some() {
        session.regenerate_id()?;
    }
    let visits = session.get::<u64>("visits").unwrap_or(0) + 1;
    session.insert("visits", &visits)?;
    let new = session.is_new().to_string();
    Ok(view! { <p class="visits">"visits " {visits} " new " {new}</p> })
}
