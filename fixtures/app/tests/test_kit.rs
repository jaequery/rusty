//! `rusty::test` against the fixture app: requests, the cookie jar across requests, forms
//! with CSRF, redirects, selectors, Markdown, snapshots and a fresh database per test.
//! Its own test binary: `rusty::test::app` sets a test RUSTY_SECRET for the process.

use rusty::test::{self, TestResponse};
use rusty_fixture_app::app;

#[tokio::test]
async fn get_with_assertions_and_selectors() {
    let app = test::app(app());
    let res = app.get("/blog/hello%20world").await;
    res.assert_status(200)
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_contains("<h2>Post hello world</h2>")
        .assert_not_contains("<script>alert");
    assert_eq!(res.select("h2").text(), "Post hello world");
    assert_eq!(res.select("section.card > p.slug").text(), "hello world");
    assert_eq!(
        res.select("[data-layout]").attrs("data-layout"),
        ["root", "blog"]
    );
    res.select("body > div[data-layout=blog] h2")
        .assert_count(1);
    assert!(res.select("table").is_empty());
    assert!(
        res.markdown().contains("## Post hello world"),
        "{}",
        res.markdown()
    );
}

#[tokio::test]
async fn json_apis_and_request_builders() {
    let app = test::app(app());
    #[derive(serde::Deserialize)]
    struct Hello {
        hello: String,
    }
    let res = app.get("/api/hello?name=agent").await;
    res.assert_status(200);
    assert_eq!(res.json::<Hello>().hello, "agent");

    let created = app
        .post("/api/hello")
        .json(&rusty::serde_json::json!({ "name": "rusty" }))
        .await;
    created.assert_status(200);
    assert_eq!(
        created.json::<rusty::serde_json::Value>(),
        rusty::serde_json::json!({ "created": "rusty" })
    );
    app.post("/api/hello")
        .body("not json")
        .await
        .assert_status(400);
    app.delete("/api/posts/42").await.assert_status(202);
    app.put("/api/posts/42").await.assert_status(405);
}

#[tokio::test]
async fn the_cookie_jar_keeps_the_session_across_requests() {
    let app = test::app(app());
    app.get("/session")
        .await
        .assert_contains("visits 1 new true");
    assert!(app
        .cookie_names()
        .iter()
        .any(|n| n.contains("rusty-session")));
    app.get("/session")
        .await
        .assert_contains("visits 2 new false");
    // Another client is another visitor, unless a request carries the cookie.
    let other = test::app(rusty_fixture_app::app());
    other
        .get("/session")
        .await
        .assert_contains("visits 1 new true");
    let name = "__Host-rusty-session";
    let value = app.cookie(name).expect("the session cookie is in the jar");
    other
        .get("/session")
        .cookie(name, &value)
        .await
        .assert_contains("visits 3 new false");
    app.clear_cookies();
    app.get("/session")
        .await
        .assert_contains("visits 1 new true");
}

#[tokio::test]
async fn forms_get_a_csrf_token_and_redirects_can_be_followed() {
    let app = test::app(app());
    // No page visit needed: the client mints the visitor's token like the page would.
    let res = app.post("/actions").form(&[("title", "Write tests")]).await;
    res.assert_redirect("/actions?created=1").assert_status(303);

    let followed = app
        .post("/actions")
        .form(&[("title", "Write tests")])
        .follow_redirects()
        .await;
    followed.assert_status(200);
    assert_eq!(followed.redirects(), ["303 /actions?created=1"]);
    assert_eq!(followed.select("h1").text(), "Items");

    // Validation errors re-render the page with the field error.
    let invalid = app.post("/actions").form(&[("title", "  ")]).await;
    invalid.assert_status(422);
    assert_eq!(
        invalid.select("[data-rusty-error=title]").text(),
        "Give it a title"
    );
    assert_eq!(
        invalid
            .select("input[name=title]")
            .attr("aria-invalid")
            .as_deref(),
        Some("true")
    );

    // Without the token the post is refused, as a cross-site one would be.
    let forged = app
        .post("/actions")
        .form(&[("title", "forged")])
        .without_csrf()
        .await;
    forged.assert_status(403);

    // A production host gets the `__Host-` cookie.
    let prod = test::app(rusty_fixture_app::app()).host("shop.example");
    prod.post("/actions")
        .form(&[("title", "x")])
        .await
        .assert_status(303);
    assert!(prod.cookie("__Host-rusty-csrf").is_some());
}

#[tokio::test]
async fn streamed_pages_are_collected_in_full() {
    let app = test::app(app());
    let res = app.get("/stream").await;
    res.assert_status(200).assert_contains("</html>");
    assert!(
        !res.text().contains("<!--rusty:suspense:"),
        "{}",
        res.text()
    );
}

#[tokio::test]
async fn snapshots_mask_tokens_and_hashes() {
    let app = test::app(app());
    let res = app.get("/actions").await;
    let text = rusty::test::Snapshot::snapshot_text(&res);
    assert!(
        text.contains("name=\"_rusty_csrf\" value=\"[csrf]\""),
        "{text}"
    );
    assert!(text.contains("/_rusty/nav.js?v=[hash]\""), "{text}");
    assert!(
        text.contains("<!--rusty-layout:app/layout.rs:[hash]-->"),
        "{text}"
    );
    // Masked values make two renders identical, so the snapshot is stable.
    assert_eq!(
        text,
        rusty::test::Snapshot::snapshot_text(&app.get("/actions").await)
    );
    rusty::assert_snapshot!(res);
    rusty::assert_snapshot!("about", app.get("/about").await);
}

#[test]
fn snapshot_mismatches_fail_with_a_diff() {
    if std::env::var_os("RUSTY_UPDATE_SNAPSHOTS").is_some() {
        return;
    }
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/snapshots/test_kit__mismatch.snap.html"
    );
    std::fs::create_dir_all(std::path::Path::new(file).parent().unwrap()).unwrap();
    std::fs::write(file, "<main>\n<h1>\nOriginal\n</h1>\n</main>\n").unwrap();
    rusty::assert_snapshot!("mismatch", "<main><h1>Original</h1></main>");
    let html = "<main><h1>Changed</h1></main>";
    let err = std::panic::catch_unwind(|| rusty::assert_snapshot!("mismatch", html))
        .expect_err("a different page must not match");
    let msg = err.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(
        msg.starts_with(
            "[RUSTY-E141] snapshot tests/snapshots/test_kit__mismatch.snap.html does not match"
        ),
        "{msg}"
    );
    assert!(msg.contains("  - Original\n  + Changed"), "{msg}");
    assert!(msg.contains("RUSTY_UPDATE_SNAPSHOTS=1"), "{msg}");
}

#[test]
fn failed_assertions_say_what_differs() {
    let failure = |f: fn(&TestResponse)| {
        let app = test::app(app());
        let res = futures_util::FutureExt::now_or_never(app.get("/nope").send())
            .expect("the fixture's 404 page resolves at once");
        let err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&res)))
            .expect_err("the assertion must fail");
        err.downcast_ref::<String>().cloned().unwrap_or_default()
    };
    let msg = failure(|r| {
        r.assert_status(200);
    });
    assert!(
        msg.starts_with("[RUSTY-E142] GET /nope: expected status 200, got 404"),
        "{msg}"
    );
    let msg = failure(|r| {
        r.assert_contains("Nothing at /nowhere");
    });
    assert!(
        msg.contains("the body has `Nothing at /no` but then differs"),
        "{msg}"
    );
    let msg = failure(|r| {
        r.select("article h1").text();
    });
    assert!(
        msg.contains("no element matches `article h1`; the page has:"),
        "{msg}"
    );
    assert!(msg.contains("h1.nf"), "{msg}");
    let msg = failure(|r| {
        r.select("h1").assert_text("Found");
    });
    assert!(msg.contains("  - Found\n  + Nothing at /nope"), "{msg}");
    let msg = failure(|r| {
        r.select("li:nth-child(2)");
    });
    assert!(msg.starts_with("[RUSTY-E143]"), "{msg}");
}

#[tokio::test]
async fn each_test_gets_a_fresh_database() {
    let db = test::db();
    let app = test::app(app());
    app.get("/api/notes").await.assert_status(200);
    assert_eq!(app.get("/api/notes").await.text(), "[]");
    app.post("/api/notes")
        .json(&rusty::serde_json::json!({ "body": "first" }))
        .await
        .assert_status(201);
    let rows: Vec<rusty::serde_json::Value> = db
        .query("SELECT body FROM notes", rusty::db::params![])
        .await
        .unwrap();
    assert_eq!(rows, [rusty::serde_json::json!({ "body": "first" })]);
    // A second database on another thread starts empty.
    let other = std::thread::spawn(|| {
        let _db = test::db();
        let app = test::app(rusty_fixture_app::app());
        futures_util::FutureExt::now_or_never(app.get("/api/notes").send())
            .unwrap()
            .text()
    })
    .join()
    .unwrap();
    assert_eq!(other, "[]");
    assert_eq!(
        app.get("/api/notes")
            .await
            .json::<Vec<rusty::serde_json::Value>>()
            .len(),
        1
    );
}
