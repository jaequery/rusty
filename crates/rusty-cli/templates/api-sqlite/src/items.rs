//! Data access for the `items` table (migrations/0001_init.sql), shared by the
//! API routes and the page. Every query goes through `rusty::db`: SQLite natively,
//! Cloudflare D1 (`env.DB`) on Workers.

use rusty::db::{db, params};
use rusty::prelude::*;
use rusty::serde::{Deserialize, Deserializer, Serialize};

/// One row of `items`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Item {
    pub id: i64,
    pub title: String,
    /// Stored as INTEGER 0/1 (SQLite has no boolean type).
    #[serde(deserialize_with = "int_bool")]
    pub done: bool,
    pub created_at: String,
}

/// The fields a client may send (JSON body or an HTML form). All optional: POST
/// requires `title`, PUT changes only what it is given.
#[derive(Debug, Default, Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct ItemInput {
    pub title: Option<String>,
    pub done: Option<bool>,
}

const COLUMNS: &str = "id, title, done, created_at";

pub async fn list() -> Result<Vec<Item>> {
    db()?
        .query(
            &format!("SELECT {COLUMNS} FROM items ORDER BY id DESC"),
            params![],
        )
        .await
}

pub async fn get(id: i64) -> Result<Option<Item>> {
    db()?
        .query_one(
            &format!("SELECT {COLUMNS} FROM items WHERE id = ?1"),
            params![id],
        )
        .await
}

pub async fn create(input: ItemInput) -> Result<Item> {
    let title =
        valid_title(input.title)?.ok_or_else(|| Error::bad_request("`title` is required"))?;
    let done = db()?
        .execute(
            "INSERT INTO items (title, done) VALUES (?1, ?2)",
            params![title, input.done.unwrap_or(false)],
        )
        .await?;
    let id = done
        .last_insert_id
        .ok_or_else(|| Error::internal("no id for the new item"))?;
    get(id)
        .await?
        .ok_or_else(|| Error::internal("the new item disappeared"))
}

/// `None` when there is no item with this id.
pub async fn update(id: i64, input: ItemInput) -> Result<Option<Item>> {
    let title = valid_title(input.title)?;
    db()?
        .execute(
            "UPDATE items SET title = COALESCE(?1, title), done = COALESCE(?2, done) WHERE id = ?3",
            params![title, input.done, id],
        )
        .await?;
    get(id).await
}

/// `false` when there was no item with this id.
pub async fn delete(id: i64) -> Result<bool> {
    let done = db()?
        .execute("DELETE FROM items WHERE id = ?1", params![id])
        .await?;
    Ok(done.rows_affected > 0)
}

fn valid_title(title: Option<String>) -> Result<Option<String>> {
    match title.map(|t| t.trim().to_string()) {
        Some(t) if t.is_empty() => Err(Error::bad_request("`title` must not be empty")),
        Some(t) if t.chars().count() > 200 => {
            Err(Error::bad_request("`title` is longer than 200 characters"))
        }
        other => Ok(other),
    }
}

/// The `[id]` URL parameter as a number (404 when it is not one).
pub fn id_param(req: &Request) -> Result<i64> {
    req.param("id")
        .and_then(|id| id.parse().ok())
        .ok_or_else(Error::not_found)
}

/// True for a submitted HTML form (`application/x-www-form-urlencoded`).
pub fn is_form(req: &Request) -> bool {
    req.header("content-type")
        .is_some_and(|t| t.starts_with("application/x-www-form-urlencoded"))
}

/// The request body as `ItemInput`: an HTML form or JSON (400 otherwise).
pub fn input(req: &Request) -> Result<ItemInput> {
    if !is_form(req) {
        return req.json();
    }
    let mut input = ItemInput::default();
    for pair in req.text()?.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = form_decode(value);
        match key {
            "title" => input.title = Some(value),
            "done" => input.done = Some(value == "true" || value == "on" || value == "1"),
            _ => {}
        }
    }
    Ok(input)
}

/// Decodes one form value: `+` is a space, `%XX` a byte.
fn form_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(
                    std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"),
                    16,
                ) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Reads SQLite's 0/1 (or a JSON bool) as `bool`.
fn int_bool<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(crate = "rusty::serde", untagged)]
    enum IntOrBool {
        Int(i64),
        Bool(bool),
    }
    Ok(match IntOrBool::deserialize(d)? {
        IntOrBool::Int(i) => i != 0,
        IntOrBool::Bool(b) => b,
    })
}
