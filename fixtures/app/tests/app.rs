//! End-to-end tests of the generated route table: routing, layouts, handlers, errors.

use rusty::{Method, Request, Response};
use rusty_fixture_app::{app, MANIFEST};

async fn send(req: Request) -> Response {
    app().handle(req).await
}

async fn get(path: &str) -> Response {
    send(Request::get(path)).await
}

#[tokio::test]
async fn static_route_renders_inside_root_layout() {
    let res = get("/").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(
        res.header_value("content-type"),
        Some("text/html; charset=utf-8")
    );
    let html = res.body_text();
    assert!(
        html.starts_with("<!DOCTYPE html><html lang=\"en\">"),
        "{html}"
    );
    assert!(
        html.contains("<body data-layout=\"root\"><h1>Home</h1>"),
        "{html}"
    );
    // The page renders the real route table.
    assert!(html.contains("<li>/blog/:slug</li>"), "{html}");
    assert!(html.contains("<li>/api/hello</li>"), "{html}");
}

#[tokio::test]
async fn dynamic_route_gets_params_and_nested_layouts() {
    let html = get("/blog/hello%20world").await.body_text();
    assert!(
        html.contains(
            "<body data-layout=\"root\"><div data-layout=\"blog\"><section class=\"card\"><h2>Post hello world</h2><p class=\"slug\">hello world</p></section></div></body>"
        ),
        "{html}"
    );
}

#[tokio::test]
async fn params_are_escaped() {
    let html = get("/blog/%3Cscript%3E").await.body_text();
    assert!(
        html.contains("<p class=\"slug\">&lt;script&gt;</p>"),
        "{html}"
    );
    assert!(!html.contains("<script>"), "{html}");
}

#[tokio::test]
async fn static_segment_beats_dynamic_and_trailing_slash_matches() {
    let html = get("/blog/").await.body_text();
    assert!(
        html.contains("<div data-layout=\"blog\"><h1>Blog index</h1></div>"),
        "{html}"
    );
}

#[tokio::test]
async fn catch_all_and_route_groups() {
    let html = get("/docs/a/b").await.body_text();
    assert!(html.contains("<p>docs: a/b</p>"), "{html}");
    let about = get("/about").await;
    assert_eq!(about.status_code(), 200);
    assert!(about.body_text().contains("<h1>About</h1>"));
}

#[tokio::test]
async fn not_found_page_uses_root_layout() {
    let res = get("/nope").await;
    assert_eq!(res.status_code(), 404);
    let html = res.body_text();
    assert!(
        html.contains("<body data-layout=\"root\"><h1 class=\"nf\">Nothing at /nope</h1>"),
        "{html}"
    );

    // A page returning Error::not_found() renders the same page.
    let res = get("/blog/missing").await;
    assert_eq!(res.status_code(), 404);
    assert!(res.body_text().contains("class=\"nf\""));
}

#[tokio::test]
async fn error_page_renders_failed_pages() {
    let res = get("/broken").await;
    assert_eq!(res.status_code(), 500);
    assert!(res
        .body_text()
        .contains("<h1 class=\"err\">Failed: database is down</h1>"));
}

#[tokio::test]
async fn api_get_returns_json() {
    let res = get("/api/hello?name=agent").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.header_value("content-type"), Some("application/json"));
    assert_eq!(res.body_text(), r#"{"hello":"agent"}"#);
}

#[tokio::test]
async fn api_post_parses_json_and_reports_bad_input() {
    let ok = send(Request::new(Method::Post, "/api/hello").with_body(r#"{"name":"rusty"}"#)).await;
    assert_eq!(ok.status_code(), 200);
    assert_eq!(ok.body_text(), r#"{"created":"rusty"}"#);

    let bad = send(Request::new(Method::Post, "/api/hello").with_body("not json")).await;
    assert_eq!(bad.status_code(), 400);
    assert!(
        bad.body_text().contains("\"status\":400"),
        "{}",
        bad.body_text()
    );
}

#[tokio::test]
async fn api_methods_params_and_405() {
    let res = get("/api/posts/42").await;
    assert_eq!(res.body_text(), "post 42");
    assert_eq!(
        res.header_value("content-type"),
        Some("text/plain; charset=utf-8")
    );

    let del = send(Request::new(Method::Delete, "/api/posts/42")).await;
    assert_eq!(del.status_code(), 202);

    let put = send(Request::new(Method::Put, "/api/posts/42")).await;
    assert_eq!(put.status_code(), 405);
    assert_eq!(put.header_value("allow"), Some("GET, DELETE"));

    let head = send(Request::new(Method::Head, "/api/posts/42")).await;
    assert_eq!(head.status_code(), 200);
    assert!(head.body_bytes().is_empty());

    let post_page = send(Request::new(Method::Post, "/")).await;
    assert_eq!(post_page.status_code(), 405);
}

#[test]
fn manifest_lists_routes_layouts_and_files() {
    let blog = MANIFEST.route_for_file("app/blog/[slug]/page.rs").unwrap();
    assert_eq!(blog.path, "/blog/:slug");
    assert_eq!(blog.params, ["slug"]);
    assert_eq!(blog.layouts, ["app/layout.rs", "app/blog/layout.rs"]);
    assert!(blog.is_async);
    let api = MANIFEST.route_for_file("app/api/hello/route.rs").unwrap();
    assert_eq!(api.methods, ["GET", "POST"]);
    assert_eq!(MANIFEST.public, ["public/robots.txt"]);
    assert!(MANIFEST.files.contains(&"app/not_found.rs"));
}
