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

// ---------------------------------------------------------------- metadata

#[tokio::test]
async fn metadata_merges_through_the_layout_chain() {
    let html = get("/blog/hello").await.body_text();
    // The root layout's template wraps the page's title; the literal <title> is replaced.
    assert!(html.contains("<title>hello · Fixture</title>"), "{html}");
    assert_eq!(html.matches("<title>").count(), 1, "{html}");
    // Root layout default, blog layout's Open Graph, the page's overrides.
    assert!(
        html.contains("<meta name=\"description\" content=\"A fixture app\">"),
        "{html}"
    );
    assert!(
        html.contains("<link rel=\"canonical\" href=\"/blog/hello\">"),
        "{html}"
    );
    assert!(
        html.contains("<meta property=\"og:title\" content=\"Post hello\">"),
        "{html}"
    );
    assert!(
        html.contains("<meta property=\"og:site_name\" content=\"Fixture Blog\">"),
        "{html}"
    );
    assert!(
        html.contains("<meta property=\"og:type\" content=\"article\">"),
        "{html}"
    );
    assert!(!html.contains("content=\"website\""), "{html}");
    // Tags go inside <head>.
    let head_end = html.find("</head>").unwrap();
    assert!(html.find("og:title").unwrap() < head_end, "{html}");
}

#[tokio::test]
async fn metadata_layout_default_title_is_not_templated() {
    let html = get("/").await.body_text();
    assert!(
        html.starts_with("<!DOCTYPE html><html lang=\"en\"><head><title>Fixture</title><meta name=\"description\""),
        "{html}"
    );
    // Pages outside /blog do not get the blog layout's Open Graph tags.
    assert!(!html.contains("og:site_name"), "{html}");
}

#[tokio::test]
async fn metadata_is_escaped() {
    let html = get("/blog/%3Cscript%3E%22x").await.body_text();
    assert!(
        html.contains("<title>&lt;script&gt;&quot;x · Fixture</title>"),
        "{html}"
    );
    assert!(
        html.contains("<link rel=\"canonical\" href=\"/blog/&lt;script&gt;&quot;x\">"),
        "{html}"
    );
    assert!(!html.contains("<script>"), "{html}");
}

// ---------------------------------------------------------------- streaming

use futures_util::StreamExt;

/// The body of a streamed response, chunk by chunk.
async fn chunks(req: Request) -> (rusty::Response, Vec<String>) {
    let res = app().handle_stream(req).await;
    assert!(res.is_streaming(), "expected a streamed body");
    let (head, body) = res.into_parts();
    let chunks: Vec<String> = body
        .unwrap()
        .map(|c| String::from_utf8(c).unwrap())
        .collect()
        .await;
    (head, chunks)
}

fn order(html: &str, needles: &[&str]) {
    let mut at = 0;
    for n in needles {
        let i = html[at..]
            .find(n)
            .unwrap_or_else(|| panic!("`{n}` missing or out of order in {html}"));
        at += i + n.len();
    }
}

#[tokio::test]
async fn stream_buffered_handle_places_sections_in_order() {
    let res = get("/stream?who=%3Cb%3E").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.header_value("x-rusty-render"), Some("buffered"));
    let html = res.body_text();
    order(
        &html,
        &[
            "<title>Stream · Fixture</title>",
            "<h1>Streaming</h1>",
            "<p class=\"slow\">Slow: &lt;b&gt;</p>",
            "<p class=\"nested\">nested</p>",
            "<p class=\"fast\">fast</p>",
            "<p class=\"section-err\">Section failed: feed is down</p>",
            "<footer>end</footer></body></html>",
        ],
    );
    assert!(!html.contains("Loading"), "{html}");
    assert!(!html.contains("<template"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("rusty:suspense"), "{html}");
}

#[tokio::test]
async fn stream_in_order_without_js() {
    let (head, chunks) = chunks(Request::get("/stream")).await;
    assert_eq!(head.status_code(), 200);
    assert_eq!(
        head.header_value("x-rusty-render"),
        Some("streamed-in-order")
    );
    // The shell (head, layout, everything before the first section) comes first, alone.
    assert!(chunks[0].contains("<h1>Streaming</h1>"), "{chunks:?}");
    assert!(chunks[0].contains("<title>Stream · Fixture</title>"));
    assert!(!chunks[0].contains("Slow:"), "{chunks:?}");
    assert!(chunks[0].contains("rusty-js=1"), "the JS cookie script");
    assert_eq!(chunks.last().unwrap(), "</body></html>");
    let html = chunks.concat();
    order(
        &html,
        &[
            "<p class=\"slow\">Slow: world</p>",
            "<p class=\"nested\">nested</p>",
            "<p class=\"fast\">fast</p>",
            "Section failed: feed is down",
            "<footer>end</footer>",
        ],
    );
    // No fallbacks, no swapping: correct with JavaScript off.
    assert!(!html.contains("Loading"), "{html}");
    assert!(!html.contains("<template"), "{html}");
}

#[tokio::test]
async fn stream_out_of_order_with_js_cookie() {
    let (head, chunks) =
        chunks(Request::get("/stream").with_header("cookie", "theme=dark; rusty-js=1")).await;
    assert_eq!(
        head.header_value("x-rusty-render"),
        Some("streamed-out-of-order")
    );
    // The whole shell, with fallbacks in place, comes first.
    order(
        &chunks[0],
        &[
            "<h1>Streaming</h1>",
            "<template data-rs=\"0\"></template><p class=\"loading\">Loading slow…</p><!--/rs:0-->",
            "Loading fast…",
            "Loading feed…",
            "<footer>end</footer>",
        ],
    );
    assert!(!chunks[0].contains("</body>"), "suffix held back");
    // The fast section resolves first and is sent first, then swapped in by script.
    let pos = |needle: &str| chunks.iter().position(|c| c.contains(needle)).unwrap();
    assert!(
        pos("<p class=\"fast\">") < pos("<p class=\"slow\">"),
        "{chunks:?}"
    );
    assert!(chunks[pos("<p class=\"fast\">")].contains("window.$rs="));
    assert!(
        chunks[pos("<p class=\"slow\">")]
            .contains("<template data-rs=\"3\"></template>Loading nested…"),
        "{chunks:?}"
    );
    assert!(
        pos("<p class=\"slow\">") < pos("<p class=\"nested\">"),
        "{chunks:?}"
    );
    assert!(chunks
        .iter()
        .any(|c| c.contains("Section failed: feed is down")));
    assert_eq!(chunks.last().unwrap(), "</body></html>");
}

#[tokio::test]
async fn stream_bots_markdown_and_head_are_buffered() {
    for req in [
        Request::get("/stream")
            .with_header("user-agent", "Mozilla/5.0 (compatible; Googlebot/2.1)"),
        Request::get("/stream").with_header("accept", "text/markdown"),
    ] {
        let res = app().handle_stream(req).await;
        assert!(!res.is_streaming());
        let html = res.collect().await.body_text();
        assert!(html.contains("<p class=\"slow\">Slow: world</p>"), "{html}");
        assert!(!html.contains("<script"), "{html}");
    }
    let head = app()
        .handle_stream(Request::new(rusty::Method::Head, "/stream"))
        .await;
    assert!(!head.is_streaming());
    assert!(head.collect().await.body_bytes().is_empty());
}

#[tokio::test]
async fn stream_pages_without_sections_are_not_streamed() {
    let res = app().handle_stream(Request::get("/about")).await;
    assert!(!res.is_streaming());
    assert_eq!(res.header_value("x-rusty-render"), None);
}

#[tokio::test]
async fn nested_error_rs_handles_failed_pages_below_it() {
    let res = get("/stream/broken").await;
    assert_eq!(res.status_code(), 500);
    let html = res.body_text();
    assert!(
        html.contains("<body data-layout=\"root\"><p class=\"section-err\">Section failed: stream page broke</p></body>"),
        "{html}"
    );
}
