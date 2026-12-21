//! Example tests. They call the app in process through `rusty::test` (no server, no
//! port): every request goes through the real routes, layouts and middleware.
//! Run them with `rusty test`; see "Testing" in AGENTS.md.

use rusty::test;
use {{crate_ident}}::app;

#[tokio::test]
async fn home_page_renders_the_route_table() {
    let app = test::app(app());
    let res = app.get("/").await;
    res.assert_status(200)
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_contains("/api/hello");
    assert!(res.select("h1").exists());
}

#[tokio::test]
async fn hello_api_answers_json() {
    let app = test::app(app());
    let res = app.get("/api/hello?name=agent").await;
    res.assert_status(200)
        .assert_header("content-type", "application/json");
    assert_eq!(res.json::<rusty::serde_json::Value>()["hello"], "agent");
}

#[tokio::test]
async fn unknown_urls_are_404() {
    let app = test::app(app());
    app.get("/no-such-page").await.assert_status(404);
}
