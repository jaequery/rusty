use crate::items::{self, Item};
use rusty::prelude::*;

/// GET /api/items/:id → the item, or 404.
pub async fn GET(req: Request) -> Result<Json<Item>> {
    let item = items::get(items::id_param(&req)?).await?;
    item.map(Json).ok_or_else(Error::not_found)
}

/// PUT /api/items/:id with {"title"?: "...", "done"?: true} → the updated item, or 404.
pub async fn PUT(req: Request) -> Result<Json<Item>> {
    let item = items::update(items::id_param(&req)?, items::input(&req)?).await?;
    item.map(Json).ok_or_else(Error::not_found)
}

/// DELETE /api/items/:id → 204, or 404.
pub async fn DELETE(req: Request) -> Result<()> {
    if items::delete(items::id_param(&req)?).await? {
        Ok(())
    } else {
        Err(Error::not_found())
    }
}
