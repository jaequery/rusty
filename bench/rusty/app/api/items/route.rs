//! `GET /api/items`: the 100 rows as JSON.

use crate::items::{self, Item};
use rusty::prelude::*;

pub async fn GET() -> Result<Json<Vec<Item>>> {
    Ok(Json(items::list().await?))
}
