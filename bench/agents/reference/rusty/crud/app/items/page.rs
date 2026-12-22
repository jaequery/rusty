use crate::{items, routes};
use rusty::prelude::*;

pub async fn page() -> Result<View> {
    let items = items::list().await?;
    Ok(view! {
        <main>
            <h1>"Inventory"</h1>
            <a href={href!("/items/new")}>"New item"</a>
            if items.is_empty() {
                <p>"No items yet"</p>
            }
            for item in items.iter() {
                <div data-testid="item">
                    <b>{&item.name}</b>" "<span>{item.quantity}</span>" "<span>{&item.note}</span>" "
                    <a href={routes::items::id::edit(item.id)}>"Edit"</a>
                    <form method="post" action="?/delete">
                        <input type="hidden" name="id" value={item.id} />
                        <button>"Delete"</button>
                    </form>
                </div>
            }
        </main>
    })
}

#[action]
pub async fn delete(req: &Request) -> Result<ActionResult> {
    let fields = req.form_fields()?;
    let id = fields.iter().find(|(name, _)| name == "id");
    if let Some(id) = id.and_then(|(_, id)| id.parse().ok()) {
        items::remove(id).await?;
    }
    Ok(ActionResult::redirect("/items"))
}
