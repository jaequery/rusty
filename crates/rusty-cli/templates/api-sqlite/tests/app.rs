//! Example tests. They call the app in process through `rusty::test` (no server, no
//! port), each with a fresh in-memory database that has migrations/ applied.
//! Run them with `rusty test`; see "Testing" in AGENTS.md.

use rusty::serde_json::{json, Value};
use rusty::test;
use {{crate_ident}}::app;

#[tokio::test]
async fn api_creates_and_lists_items() {
    let _db = test::db();
    let app = test::app(app());
    let seeded = app.get("/api/items").await.json::<Vec<Value>>().len();

    let created = app.post("/api/items").json(&json!({ "title": "from a test" })).await;
    created.assert_status(201);
    let id = created.json::<Value>()["id"].as_i64().unwrap();

    let items = app.get("/api/items").await.json::<Vec<Value>>();
    assert_eq!(items.len(), seeded + 1);
    assert_eq!(items[0]["title"], "from a test");

    app.delete(&format!("/api/items/{id}")).await.assert_status(204);
    app.get(&format!("/api/items/{id}")).await.assert_status(404);
}

#[tokio::test]
async fn the_form_validates_then_adds_a_row() {
    let _db = test::db();
    let app = test::app(app());
    // The client sends the CSRF token a page of the app would.
    let invalid = app.post("/").form(&[("title", "  ")]).await;
    invalid.assert_status(422).assert_contains("Give the item a title.");

    let res = app
        .post("/")
        .form(&[("title", "from the form")])
        .follow_redirects()
        .await;
    res.assert_status(200).assert_contains("from the form");
}
