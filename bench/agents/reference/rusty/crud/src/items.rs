//! The `items` table, and the form that the new and edit pages share.
use rusty::db::{db, params};
use rusty::form::{field_error, value};
use rusty::prelude::*;

#[derive(rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub quantity: i64,
    pub note: String,
}

#[derive(rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
struct Input {
    #[serde(default)]
    name: String,
    #[serde(default)]
    quantity: String,
    #[serde(default)]
    note: String,
}

pub async fn list() -> Result<Vec<Item>> {
    let sql = "SELECT id, name, quantity, note FROM items ORDER BY id DESC";
    db()?.query(sql, params![]).await
}

/// The item named by the route's `[id]`, or a 404.
pub async fn find(req: &Request) -> Result<Item> {
    let id: i64 = req.param("id").unwrap_or_default().parse().unwrap_or(0);
    let sql = "SELECT id, name, quantity, note FROM items WHERE id = ?1";
    let found = db()?.query_one(sql, params![id]).await?;
    found.ok_or_else(Error::not_found)
}

pub async fn remove(id: i64) -> Result<()> {
    let sql = "DELETE FROM items WHERE id = ?1";
    db()?.execute(sql, params![id]).await?;
    Ok(())
}

/// Validates the submitted form, then creates an item or changes the one with this id.
pub async fn save(req: &Request, id: Option<i64>) -> Result<ActionResult> {
    let input: Input = req.form()?;
    let name = input.name.trim().to_string();
    let quantity = input.quantity.trim();
    let digits = !quantity.is_empty() && quantity.chars().all(|c| c.is_ascii_digit());
    let quantity = quantity
        .parse::<i64>()
        .ok()
        .filter(|n| digits && *n <= 10000);
    let mut errors = FieldErrors::new();
    errors.check("name", !name.is_empty(), "Name is required");
    errors.check(
        "name",
        name.chars().count() <= 60,
        "Name must be at most 60 characters",
    );
    errors.check(
        "quantity",
        quantity.is_some(),
        "Quantity must be a whole number from 0 to 10000",
    );
    if !errors.is_empty() {
        return Ok(ActionResult::invalid(errors));
    }
    let done = match id {
        None => {
            let sql = "INSERT INTO items (name, quantity, note) VALUES (?1, ?2, ?3)";
            db()?
                .execute(sql, params![name, quantity, input.note])
                .await
        }
        Some(id) => {
            let sql = "UPDATE items SET name = ?1, quantity = ?2, note = ?3 WHERE id = ?4";
            db()?
                .execute(sql, params![name, quantity, input.note, id])
                .await
        }
    };
    done?;
    Ok(ActionResult::redirect("/items"))
}

pub fn form(req: &Request, item: Option<&Item>) -> View {
    let data = req.action_data();
    let filled = |name: &str, current: Option<String>| match data {
        Some(_) => value(data, name).to_string(),
        None => current.unwrap_or_default(),
    };
    view! {
        <form method="post">
            <label>"Name "<input name="name" value={filled("name", item.map(|i| i.name.clone()))} /></label>
            {field_error(data, "name")}
            <label>"Quantity "<input name="quantity" value={filled("quantity", item.map(|i| i.quantity.to_string()))} /></label>
            {field_error(data, "quantity")}
            <label>"Note "<input name="note" value={filled("note", item.map(|i| i.note.clone()))} /></label>
            <button>"Save"</button>
        </form>
    }
}
