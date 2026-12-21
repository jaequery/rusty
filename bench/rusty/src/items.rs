//! The `items` table (bench/seed.sql).

use rusty::db::{db, params};
use rusty::prelude::*;
use rusty::serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub price_cents: i64,
    pub stock: i64,
}

impl Item {
    pub fn price(&self) -> String {
        format!("${}.{:02}", self.price_cents / 100, self.price_cents % 100)
    }
}

const COLUMNS: &str = "id, name, description, price_cents, stock";

pub async fn list() -> Result<Vec<Item>> {
    db()?
        .query(
            &format!("SELECT {COLUMNS} FROM items ORDER BY id"),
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
