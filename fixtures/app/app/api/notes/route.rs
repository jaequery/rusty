//! Notes over `rusty::db` (the `notes` table from migrations/), for the test kit's
//! fresh-database tests.
use rusty::db::{db, params};
use rusty::prelude::*;

#[derive(serde::Deserialize, serde::Serialize)]
pub struct Note {
    pub id: i64,
    pub body: String,
}

#[derive(serde::Deserialize)]
struct NewNote {
    body: String,
}

pub async fn GET() -> Result<Json<Vec<Note>>> {
    let notes = db()?
        .query("SELECT id, body FROM notes ORDER BY id", params![])
        .await?;
    Ok(Json(notes))
}

pub async fn POST(req: Request) -> Result<(u16, Json<Note>)> {
    let new: NewNote = req.json()?;
    let done = db()?
        .execute("INSERT INTO notes (body) VALUES (?1)", params![new.body.clone()])
        .await?;
    let id = done.last_insert_id.unwrap_or_default();
    Ok((201, Json(Note { id, body: new.body })))
}
