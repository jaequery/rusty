//! Example tests. They call the app in process through `rusty::test` (no server, no
//! port): every request goes through the real routes, layouts and middleware.
//! Run them with `rusty test`; see "Testing" in AGENTS.md.

use rusty::test;
use {{crate_ident}}::app;

#[tokio::test]
async fn index_links_every_post() {
    let app = test::app(app());
    let res = app.get("/").await;
    res.assert_status(200);
    let links = res.select("a[href^='/blog/']").attrs("href");
    assert!(links.contains(&"/blog/hello-world".to_string()), "{links:?}");
}

#[tokio::test]
async fn a_post_renders_with_its_title() {
    let app = test::app(app());
    let res = app.get("/blog/hello-world").await;
    res.assert_status(200);
    assert_eq!(res.select("main h1").text(), "Hello, world");
    assert!(res.select("title").text().starts_with("Hello, world"));
    // What an agent gets with `Accept: text/markdown`.
    assert!(res.markdown().contains("# Hello, world"));
}

#[tokio::test]
async fn unknown_posts_are_404() {
    let app = test::app(app());
    app.get("/blog/no-such-post").await.assert_status(404);
}
