use crate::items::{self, Item};
use rusty::prelude::*;

/// GET /api/items → every item, newest first.
pub async fn GET() -> Result<Json<Vec<Item>>> {
    Ok(Json(items::list().await?))
}

/// POST /api/items with {"title": "..."} → 201 and the new item.
/// From the HTML form on `/`, it redirects back to `/` instead.
pub async fn POST(req: Request) -> Result<Response> {
    let item = items::create(items::input(&req)?).await?;
    if items::is_form(&req) {
        return Ok(Response::new(303).header("location", "/"));
    }
    Ok(Response::json(&item).status(201))
}
