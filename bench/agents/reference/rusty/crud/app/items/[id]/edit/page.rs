use crate::items;
use rusty::prelude::*;

pub async fn page(req: &Request) -> Result<View> {
    let item = items::find(req).await?;
    Ok(view! { <main><h1>"Edit item"</h1>{items::form(req, Some(&item))}</main> })
}

pub async fn action(req: &Request) -> Result<ActionResult> {
    let item = items::find(req).await?;
    items::save(req, Some(item.id)).await
}
