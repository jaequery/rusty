use crate::items;
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    view! { <main><h1>"New item"</h1>{items::form(req, None)}</main> }
}

pub async fn action(req: &Request) -> Result<ActionResult> {
    items::save(req, None).await
}
