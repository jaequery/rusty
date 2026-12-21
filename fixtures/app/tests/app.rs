//! End-to-end tests of the generated route table: routing, layouts, handlers, errors.

use rusty::{Method, Request, Response};
use rusty_fixture_app::{app, MANIFEST};

async fn send(req: Request) -> Response {
    app().handle(req).await
}

async fn get(path: &str) -> Response {
    send(Request::get(path)).await
}

/// `html` without what client navigation adds to every page: the layout boundary
/// markers and the `/_rusty/nav.js` script (both checked in the `nav_*` tests).
fn plain(html: &str) -> String {
    let mut out = html.to_string();
    for (open, close) in [
        ("<!--rusty-layout:", "-->"),
        ("<!--/rusty-layout:", "-->"),
        ("<script type=\"module\" src=\"/_rusty/nav.js", "</script>"),
    ] {
        while let Some(i) = out.find(open) {
            let end = out[i..]
                .find(close)
                .map_or(out.len(), |j| i + j + close.len());
            out.replace_range(i..end, "");
        }
    }
    out
}

// The tests below use `rusty::test` (the in-process client, selectors and assertions);
// the rest of the file drives `App::handle` directly.

fn client() -> rusty::test::TestApp {
    rusty::test::app(app())
}

#[tokio::test]
async fn static_route_renders_inside_root_layout() {
    let res = client().get("/").await;
    res.assert_status(200)
        .assert_header("content-type", "text/html; charset=utf-8");
    let html = plain(&res.text());
    assert!(
        html.starts_with("<!DOCTYPE html><html lang=\"en\">"),
        "{html}"
    );
    assert_eq!(
        res.select("body").attr("data-layout").as_deref(),
        Some("root")
    );
    res.select("body > h1:first-child").assert_text("Home");
    // The page renders the real route table.
    let routes = res.select("li").texts();
    assert!(routes.contains(&"/blog/:slug".to_string()), "{routes:?}");
    assert!(routes.contains(&"/api/hello".to_string()), "{routes:?}");
}

#[tokio::test]
async fn dynamic_route_gets_params_and_nested_layouts() {
    let res = client().get("/blog/hello%20world").await;
    let card = res.select("body[data-layout=root] > div[data-layout=blog] > section.card");
    card.assert_count(1);
    assert_eq!(
        card.html(),
        "<section class=\"card\"><h2>Post hello world</h2><p class=\"slug\">hello world</p></section>"
    );
}

#[tokio::test]
async fn params_are_escaped() {
    let res = client().get("/blog/%3Cscript%3E").await;
    res.assert_contains("<p class=\"slug\">&lt;script&gt;</p>")
        .assert_not_contains("<script>");
    assert_eq!(res.select("p.slug").text(), "<script>");
}

#[tokio::test]
async fn static_segment_beats_dynamic_and_trailing_slash_matches() {
    let res = client().get("/blog/").await;
    res.select("div[data-layout=blog] > h1")
        .assert_text("Blog index");
    // The blog layout's nav follows the heading.
    res.select("div[data-layout=blog] > h1 + nav")
        .assert_count(1);
}

#[tokio::test]
async fn catch_all_and_route_groups() {
    let app = client();
    app.get("/docs/a/b")
        .await
        .assert_contains("<p>docs: a/b</p>");
    app.get("/about")
        .await
        .assert_status(200)
        .select("h1")
        .assert_text("About");
}

#[test]
fn generated_routes_build_encoded_links() {
    use rusty_fixture_app::routes;
    // Static, route group (`app/(info)/about`), dynamic, catch-all and API routes.
    assert_eq!(routes::home(), "/");
    assert_eq!(routes::about(), "/about");
    assert_eq!(routes::blog(), "/blog");
    assert_eq!(routes::blog::slug("hello world"), "/blog/hello%20world");
    assert_eq!(routes::blog::slug("a/b?c#d"), "/blog/a%2Fb%3Fc%23d");
    assert_eq!(routes::docs::rest(["a", "b c"]), "/docs/a/b%20c");
    let parts = vec!["x".to_string()];
    assert_eq!(routes::docs::rest(&parts), "/docs/x");
    assert_eq!(parts.len(), 1);
    assert_eq!(routes::api::posts::id(7), "/api/posts/7");
    assert_eq!(routes::mw::variant::bucket("b"), "/mw/variant/b");
    assert_eq!(
        routes::blog::slug("x").query("page", 2).fragment("top"),
        "/blog/x?page=2#top"
    );
    let params = routes::blog::SlugParams { slug: "x y".into() };
    assert_eq!(params.href(), "/blog/x%20y");
    // A link converts into the String a redirect takes.
    let target: String = routes::about().into();
    assert_eq!(target, "/about");
}

#[test]
fn href_macro_checks_and_encodes() {
    use rusty::href;
    let slug = "hello world";
    assert_eq!(href!("/"), "/");
    assert_eq!(href!("/about"), "/about");
    assert_eq!(href!("/about#team"), "/about#team");
    assert_eq!(href!("/blog/[slug]", slug = slug), "/blog/hello%20world");
    assert_eq!(href!("/blog/[slug]", slug), "/blog/hello%20world");
    assert_eq!(href!("/blog/first-post"), "/blog/first-post");
    assert_eq!(
        href!("/docs/[...rest]", rest = &["guide", "a/b"]),
        "/docs/guide/a%2Fb"
    );
    assert_eq!(href!("/api/posts/[id]", id = 42), "/api/posts/42");
    assert_eq!(
        href!(
            "/blog/[slug]",
            slug = 1,
            query = [("q", "a b"), ("n", "1")],
            fragment = "c"
        ),
        "/blog/1?q=a%20b&n=1#c"
    );
    assert_eq!(
        href!("/blog?sort=new#top", query = [("page", 2)]),
        "/blog?sort=new&page=2#top"
    );
}

#[tokio::test]
async fn typed_links_resolve_and_typed_params_reach_pages() {
    // Every link the blog index renders (static, group, dynamic, catch-all, query) is served.
    let html = get("/blog").await.body_text();
    let mut links = Vec::new();
    let mut rest = html.as_str();
    while let Some(i) = rest.find("<a href=\"") {
        rest = &rest[i + 9..];
        let end = rest.find('"').unwrap();
        links.push(rest[..end].replace("&amp;", "&"));
    }
    assert_eq!(
        links,
        [
            "/blog/hello%20world",
            "/blog/a&b%2Fc",
            "/blog/first-post#comments",
            "/about",
            "/docs/guide/two%20words",
            "/?q=x%20y&page=2#top",
            "/api/posts/7",
        ]
    );
    for link in &links {
        let path = link.split('#').next().unwrap();
        let res = get(path).await;
        assert_eq!(res.status_code(), 200, "{link}: {}", res.body_text());
    }
    // The page and its metadata took `SlugParams` (decoded), the catch-all `RestParams`.
    let html = get("/blog/a&b%2Fc").await.body_text();
    assert!(html.contains("<p class=\"slug\">a&amp;b/c</p>"), "{html}");
    assert!(
        html.contains("<title>a&amp;b/c · Fixture</title>"),
        "{html}"
    );
    let html = get("/docs/guide/two%20words").await.body_text();
    assert!(html.contains("<p>docs: guide/two words</p>"), "{html}");
    assert!(
        html.contains("<a class=\"self\" href=\"/docs/guide/two%20words\">"),
        "{html}"
    );
}

#[tokio::test]
async fn not_found_page_uses_root_layout() {
    let app = client();
    let res = app.get("/nope").await;
    res.assert_status(404);
    res.select("body[data-layout=root] > h1.nf")
        .assert_text("Nothing at /nope");

    // A page returning Error::not_found() renders the same page.
    app.get("/blog/missing")
        .await
        .assert_status(404)
        .assert_contains("class=\"nf\"");
}

#[tokio::test]
async fn error_page_renders_failed_pages() {
    client()
        .get("/broken")
        .await
        .assert_status(500)
        .select("h1.err")
        .assert_text("Failed: database is down");
}

#[tokio::test]
async fn api_get_returns_json() {
    let res = client().get("/api/hello?name=agent").await;
    res.assert_status(200)
        .assert_header("content-type", "application/json");
    assert_eq!(
        res.json::<rusty::serde_json::Value>(),
        rusty::json!({ "hello": "agent" })
    );
}

#[tokio::test]
async fn api_post_parses_json_and_reports_bad_input() {
    let app = client();
    let ok = app
        .post("/api/hello")
        .json(&rusty::json!({ "name": "rusty" }))
        .await;
    ok.assert_status(200);
    assert_eq!(ok.text(), r#"{"created":"rusty"}"#);

    let bad = app.post("/api/hello").body("not json").await;
    bad.assert_status(400).assert_contains("\"status\":400");
}

#[tokio::test]
async fn api_methods_params_and_405() {
    let app = client();
    app.get("/api/posts/42")
        .await
        .assert_header("content-type", "text/plain; charset=utf-8")
        .assert_contains("post 42");
    app.delete("/api/posts/42").await.assert_status(202);
    app.put("/api/posts/42")
        .await
        .assert_status(405)
        .assert_header("allow", "GET, DELETE");
    let head = app.head("/api/posts/42").await;
    head.assert_status(200);
    assert!(head.body_bytes().is_empty());
    app.post("/").await.assert_status(405);
}

/// GitHub #1: an explicit `HEAD` handler runs instead of `GET`; without one, `HEAD`
/// falls back to `GET`. The body is empty either way, buffered or streamed.
#[tokio::test]
async fn api_head_handlers() {
    let app = client();
    for (path, handler) in [
        ("/api/hello", Some("explicit-head")),
        ("/api/head-only", Some("head-only")),
        ("/api/posts/42", None),
    ] {
        let res = app.head(path).await;
        res.assert_status(200);
        assert_eq!(res.header("x-handler"), handler, "{path}");
        assert!(res.body_bytes().is_empty(), "{path}");

        let res = send(Request::new(Method::Head, path)).await;
        assert_eq!(res.status_code(), 200, "{path}");
        assert_eq!(res.header_value("x-handler"), handler, "{path}");
        assert!(res.body_bytes().is_empty(), "{path}");
    }
    // `GET` still goes to the `GET` handler.
    let get = app.get("/api/hello").await;
    assert_eq!(get.header("x-handler"), None);
    assert_eq!(get.text(), r#"{"hello":"world"}"#);
    // A HEAD-only route has no `GET` fallback the other way.
    app.get("/api/head-only")
        .await
        .assert_status(405)
        .assert_header("allow", "HEAD");
}

#[test]
fn manifest_lists_routes_layouts_and_files() {
    let blog = MANIFEST.route_for_file("app/blog/[slug]/page.rs").unwrap();
    assert_eq!(blog.path, "/blog/:slug");
    assert_eq!(blog.params, ["slug"]);
    assert_eq!(blog.layouts, ["app/layout.rs", "app/blog/layout.rs"]);
    assert!(blog.is_async);
    let api = MANIFEST.route_for_file("app/api/hello/route.rs").unwrap();
    assert_eq!(api.methods, ["GET", "POST", "HEAD"]);
    assert_eq!(
        MANIFEST.public,
        [
            "public/images/logo.png",
            "public/images/photo.jpg",
            "public/robots.txt"
        ]
    );
    assert!(MANIFEST.files.contains(&"app/not_found.rs"));
}

#[tokio::test]
async fn llms_txt_indexes_pages_and_appends_app_llms_txt() {
    let res = get("/llms.txt").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(
        res.header_value("content-type"),
        Some("text/plain; charset=utf-8")
    );
    let text = res.body_text();
    assert!(text.starts_with("# rusty-fixture-app\n\n> "), "{text}");
    assert!(text.contains("- [AGENTS.md](/AGENTS.md)"), "{text}");
    assert!(text.contains("\n## Pages\n"), "{text}");
    assert!(
        text.contains("- [/about](/about): app/(info)/about/page.rs"),
        "{text}"
    );
    assert!(
        text.contains("- `/blog/:slug`: app/blog/[slug]/page.rs (dynamic: replace `slug`)"),
        "{text}"
    );
    assert!(
        text.contains("- `GET, POST, HEAD /api/hello`: app/api/hello/route.rs"),
        "{text}"
    );
    // app/llms.txt is appended last.
    assert!(
        text.ends_with(
            "## Optional\n\n- [Fixture notes](/about): extra context added through app/llms.txt\n"
        ),
        "{text}"
    );
    let head = send(Request::new(Method::Head, "/llms.txt")).await;
    assert_eq!(head.status_code(), 200);
    assert!(head.body_bytes().is_empty());
}

#[tokio::test]
async fn routes_json_is_gated_and_lists_every_route() {
    // The only test that touches RUSTY_EXPOSE_ROUTES.
    std::env::remove_var("RUSTY_EXPOSE_ROUTES");
    assert_eq!(get("/_rusty/routes.json").await.status_code(), 404);

    std::env::set_var("RUSTY_EXPOSE_ROUTES", "1");
    let res = get("/_rusty/routes.json").await;
    std::env::remove_var("RUSTY_EXPOSE_ROUTES");
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.header_value("content-type"), Some("application/json"));
    let table: rusty::serde_json::Value = rusty::serde_json::from_slice(res.body_bytes()).unwrap();
    assert_eq!(table["app"], "rusty-fixture-app");
    let routes = table["routes"].as_array().unwrap();
    // Every page and API route from the manifest is listed, plus every layout.
    for info in MANIFEST.routes {
        assert!(
            routes
                .iter()
                .any(|r| r["path"] == info.path && r["file"] == info.file),
            "{} missing",
            info.path
        );
    }
    let blog = routes
        .iter()
        .find(|r| r["file"] == "app/blog/[slug]/page.rs")
        .unwrap();
    assert_eq!(blog["kind"], "page");
    assert_eq!(blog["path"], "/blog/:slug");
    assert_eq!(blog["params"], rusty::json!(["slug"]));
    assert_eq!(blog["methods"], rusty::json!(["GET", "HEAD"]));
    assert_eq!(
        blog["layouts"],
        rusty::json!(["app/layout.rs", "app/blog/layout.rs"])
    );
    let layout = routes
        .iter()
        .find(|r| r["file"] == "app/blog/layout.rs")
        .unwrap();
    assert_eq!(layout["kind"], "layout");
    assert_eq!(layout["path"], "/blog");
    assert_eq!(layout["layouts"], rusty::json!(["app/layout.rs"]));
    let api = routes.iter().find(|r| r["path"] == "/api/hello").unwrap();
    assert_eq!(api["kind"], "route");
    assert_eq!(api["methods"], rusty::json!(["GET", "POST", "HEAD"]));
    assert_eq!(table["not_found"], "app/not_found.rs");
    assert_eq!(table["error"], "app/error.rs");
}

#[tokio::test]
async fn pages_answer_markdown_when_asked() {
    let res = send(Request::get("/").with_header("Accept", "text/markdown")).await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(
        res.header_value("content-type"),
        Some("text/markdown; charset=utf-8")
    );
    // The fixture has locales: an unprefixed page also varies on its locale's sources.
    assert_eq!(
        res.header_value("vary"),
        Some("Accept, Cookie, Accept-Language")
    );
    let md = res.body_text();
    assert!(md.starts_with("# Home\n\n- /\n"), "{md}");
    assert!(md.contains("\n- /blog/:slug\n"), "{md}");
    assert!(!md.contains('<'), "{md}");

    // HTML stays the default, and says it varies on Accept.
    let html = get("/").await;
    assert_eq!(
        html.header_value("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        html.header_value("vary"),
        Some("Accept, Cookie, Accept-Language")
    );
    let browser = send(Request::get("/").with_header(
        "accept",
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
    ))
    .await;
    assert!(browser.body_text().starts_with("<!DOCTYPE html>"));
    let lower =
        send(Request::get("/").with_header("accept", "text/html, text/markdown;q=0.5")).await;
    assert!(lower.body_text().starts_with("<!DOCTYPE html>"));

    // The 404 page too; API routes are left alone.
    let missing = send(Request::get("/nope").with_header("accept", "text/markdown")).await;
    assert_eq!(missing.status_code(), 404);
    assert_eq!(
        missing.header_value("content-type"),
        Some("text/markdown; charset=utf-8")
    );
    let api = send(Request::get("/api/hello").with_header("accept", "text/markdown")).await;
    assert_eq!(api.header_value("content-type"), Some("application/json"));
    assert_eq!(api.header_value("vary"), None);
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
    let html = plain(&res.body_text());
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
        let markdown = req.header("accept") == Some("text/markdown");
        let res = app().handle_stream(req).await;
        assert!(!res.is_streaming());
        let body = plain(&res.collect().await.body_text());
        if markdown {
            // Buffered, every section resolved, then converted to Markdown.
            assert!(body.contains("\nSlow: world\n"), "{body}");
            assert!(!body.contains('<'), "{body}");
        } else {
            assert!(body.contains("<p class=\"slow\">Slow: world</p>"), "{body}");
            assert!(!body.contains("<script"), "{body}");
        }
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
    let html = plain(&res.body_text());
    assert!(
        html.contains("<body data-layout=\"root\"><p class=\"section-err\">Section failed: stream page broke</p></body>"),
        "{html}"
    );
}

// Caching (ISR). Each test uses its own page: the cache is shared by the whole process.

fn cache_status(res: &Response) -> Option<&str> {
    res.header_value(rusty::cache::HEADER)
}

#[tokio::test]
async fn cache_miss_then_hit_serves_the_stored_copy() {
    let first = get("/cache/static?page=1").await;
    assert_eq!(first.status_code(), 200);
    assert_eq!(cache_status(&first), Some("MISS"));
    let second = get("/cache/static?page=1").await;
    assert_eq!(cache_status(&second), Some("HIT"));
    assert_eq!(second.body_text(), first.body_text());
    assert_eq!(
        second.header_value("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        second.header_value("vary"),
        Some("Accept, Cookie, Accept-Language")
    );

    // The query string is part of the key.
    let other = get("/cache/static?page=2").await;
    assert_eq!(cache_status(&other), Some("MISS"));
    assert!(other.body_text().contains("page 2"));

    // HEAD reads the same entry and sends no body.
    let head = send(Request::new(Method::Head, "/cache/static?page=1")).await;
    assert_eq!(cache_status(&head), Some("HIT"));
    assert!(head.body_bytes().is_empty());

    // Markdown is its own variant.
    let md =
        send(Request::get("/cache/static?page=1").with_header("accept", "text/markdown")).await;
    assert_eq!(cache_status(&md), Some("MISS"));
    assert_eq!(
        md.header_value("content-type"),
        Some("text/markdown; charset=utf-8")
    );
    let md2 =
        send(Request::get("/cache/static?page=1").with_header("accept", "text/markdown")).await;
    assert_eq!(cache_status(&md2), Some("HIT"));
    assert_eq!(md2.body_text(), md.body_text());
    assert!(!md2.body_text().contains('<'));

    // revalidate_path drops every variant of the path; the next request renders again.
    let res = send(Request::new(Method::Post, "/api/cache?path=/cache/static/")).await;
    assert_eq!(res.status_code(), 200);
    let after = get("/cache/static?page=1").await;
    assert_eq!(cache_status(&after), Some("MISS"));
    assert_ne!(after.body_text(), first.body_text());
    let md3 =
        send(Request::get("/cache/static?page=1").with_header("accept", "text/markdown")).await;
    assert_eq!(cache_status(&md3), Some("MISS"));
    assert_eq!(
        cache_status(&get("/cache/static?page=1").await),
        Some("HIT")
    );
}

#[tokio::test]
async fn cache_serves_stale_then_the_refreshed_copy() {
    let first = get("/cache/swr").await;
    assert_eq!(cache_status(&first), Some("MISS"));
    let hit = get("/cache/swr").await;
    assert_eq!(cache_status(&hit), Some("HIT"));
    assert_eq!(hit.body_text(), first.body_text());

    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    // Past the window: the old copy, while the page re-renders (inline here: no server).
    let stale = get("/cache/swr").await;
    assert_eq!(cache_status(&stale), Some("STALE"));
    assert_eq!(stale.body_text(), first.body_text());
    // Then the new copy.
    let fresh = get("/cache/swr").await;
    assert_eq!(cache_status(&fresh), Some("HIT"));
    assert_ne!(fresh.body_text(), first.body_text());
}

#[tokio::test]
async fn cache_revalidate_tag_drops_tagged_pages_and_data() {
    let first = get("/cache/tagged").await;
    assert_eq!(cache_status(&first), Some("MISS"));
    assert!(
        first.body_text().contains("<li>post load "),
        "{}",
        first.body_text()
    );
    let hit = get("/cache/tagged").await;
    assert_eq!(cache_status(&hit), Some("HIT"));
    assert_eq!(hit.body_text(), first.body_text());

    // Another tag leaves it alone.
    send(Request::new(Method::Post, "/api/cache?tag=comments")).await;
    assert_eq!(cache_status(&get("/cache/tagged").await), Some("HIT"));

    // The page read data tagged "posts": dropping the tag drops both.
    send(Request::new(Method::Post, "/api/cache?tag=posts")).await;
    let after = get("/cache/tagged").await;
    assert_eq!(cache_status(&after), Some("MISS"));
    assert_ne!(
        after.body_text(),
        first.body_text(),
        "the data was loaded again"
    );
    assert_eq!(cache_status(&get("/cache/tagged").await), Some("HIT"));
}

#[tokio::test]
async fn cache_never_stores_personalized_responses() {
    // The page reads a cookie: every request renders, nothing is stored.
    let alice = send(Request::get("/cache/personal").with_header("cookie", "user=alice")).await;
    assert_eq!(cache_status(&alice), Some("BYPASS"));
    assert!(alice.body_text().contains("for user=alice"));
    let bob = send(Request::get("/cache/personal").with_header("cookie", "user=bob")).await;
    assert_eq!(cache_status(&bob), Some("BYPASS"));
    assert!(bob.body_text().contains("for user=bob"));
    let again = send(Request::get("/cache/personal").with_header("cookie", "user=alice")).await;
    assert_eq!(cache_status(&again), Some("BYPASS"));
    assert_ne!(again.body_text(), alice.body_text(), "rendered again");

    // A request with credentials neither reads nor writes the cache.
    let warm = get("/cache/sections").await;
    assert!(matches!(cache_status(&warm), Some("MISS" | "HIT")));
    let authed =
        send(Request::get("/cache/sections").with_header("authorization", "Bearer x")).await;
    assert_eq!(cache_status(&authed), Some("BYPASS"));

    // Other methods never touch the cache (a page answers 405).
    let post = send(Request::new(Method::Post, "/cache/static")).await;
    assert_eq!(post.status_code(), 405);
    assert_eq!(cache_status(&post), None);
}

#[tokio::test]
async fn cache_skips_force_dynamic_and_failed_sections() {
    let a = get("/cache/dynamic").await;
    let b = get("/cache/dynamic").await;
    assert_eq!(cache_status(&a), None);
    assert_ne!(a.body_text(), b.body_text());

    // Sections are resolved before storing; a stored page is never streamed.
    let res = app()
        .handle_stream(Request::get("/cache/sections?x=1"))
        .await;
    assert!(!res.is_streaming());
    let res = res.collect().await;
    assert!(
        res.body_text().contains("<p class=\"slow\">Slow done</p>"),
        "{}",
        res.body_text()
    );
    assert_eq!(cache_status(&get("/cache/sections?x=1").await), Some("HIT"));

    // A failed section is rendered with error.rs but not stored.
    let failed = get("/cache/sections?fail=1").await;
    assert_eq!(cache_status(&failed), Some("BYPASS"));
    assert_eq!(
        cache_status(&get("/cache/sections?fail=1").await),
        Some("BYPASS")
    );
}

static JS_MODULES: &[rusty::JsModule] = &[
    rusty::JsModule {
        name: "chart",
        url: "/_rusty/js/chart-0a1b2c3d.js",
        css: None,
    },
    rusty::JsModule {
        name: "map",
        url: "/_rusty/js/map-4e5f6a7b.js",
        css: Some("/_rusty/js/map-4e5f6a7b.css"),
    },
];

#[tokio::test]
async fn js_island_pages_get_the_js_loader_and_others_do_not() {
    let app = app().with_js_modules(JS_MODULES);
    assert_eq!(app.js_modules(), JS_MODULES);
    let res = app
        .handle(Request::get("/js?title=%3C%2Fscript%3E%22"))
        .await;
    assert_eq!(res.status_code(), 200);
    let html = res.body_text();
    // The element, its escaped props, its class and the server-rendered fallback.
    assert!(
        html.contains(
            "<rusty-js data-module=\"chart\" data-props=\"{&quot;title&quot;:&quot;&lt;/script&gt;\\&quot;&quot;,&quot;values&quot;:[3,1,2]}\" class=\"h-64\" style=\"display:block\"><p class=\"fallback\">Loading the chart…</p></rusty-js>"
        ),
        "{html}"
    );
    // One loader, before </body>, mapping every bundled module to its URL (and stylesheet).
    assert_eq!(html.matches("data-rusty-js").count(), 1, "{html}");
    order(
        &html,
        &[
            "</rusty-js>",
            "<script type=\"module\" data-rusty-js>",
            "{\"chart\":[\"/_rusty/js/chart-0a1b2c3d.js\",null],\"map\":[\"/_rusty/js/map-4e5f6a7b.js\",\"/_rusty/js/map-4e5f6a7b.css\"]}",
            "R.mount();</script>",
            "</body>",
        ],
    );
    // Pages without a JS island ship no JS island code (only the navigation runtime).
    let home = app.handle(Request::get("/")).await.body_text();
    assert!(!home.contains("data-rusty-js"), "{home}");
    assert!(!home.contains("/_rusty/js/"), "{home}");
}

#[tokio::test]
async fn js_island_in_a_streamed_section_gets_the_loader_at_the_end() {
    let app = app().with_js_modules(JS_MODULES);
    let res = app.handle_stream(Request::get("/js/streamed")).await;
    let (_, body) = res.into_parts();
    let chunks: Vec<String> = body
        .unwrap()
        .map(|c| String::from_utf8(c).unwrap())
        .collect()
        .await;
    let html = chunks.concat();
    order(
        &html,
        &[
            "<rusty-js data-module=\"map\" data-props=\"null\" style=\"display:block\"></rusty-js>",
            "<script type=\"module\" data-rusty-js>",
            "</body></html>",
        ],
    );
    assert_eq!(html.matches("data-rusty-js").count(), 1, "{html}");
    // The shell alone did not have it: the loader came with the last chunks.
    assert!(!chunks[0].contains("data-rusty-js"), "{}", chunks[0]);
}

// Client navigation (`crates/rusty/src/nav.rs`).

/// The layout boundary start markers of a page, outermost first.
fn boundaries(html: &str) -> Vec<String> {
    html.match_indices("<!--rusty-layout:")
        .map(|(i, _)| {
            let end = i + html[i..].find("-->").unwrap();
            html[i + 4..end].to_string()
        })
        .collect()
}

#[tokio::test]
async fn nav_layout_boundaries_wrap_each_layouts_children() {
    let a = get("/blog/a").await.body_text();
    let b = get("/blog/b").await.body_text();
    let home = get("/").await.body_text();
    let (ba, bb, bh) = (boundaries(&a), boundaries(&b), boundaries(&home));
    assert_eq!(ba.len(), 2, "{a}");
    assert!(ba[0].starts_with("rusty-layout:app/layout.rs:"), "{ba:?}");
    assert!(
        ba[1].starts_with("rusty-layout:app/blog/layout.rs:"),
        "{ba:?}"
    );
    // Same layout markup on both posts: the client keeps both layouts and swaps the page.
    assert_eq!(ba, bb);
    // The root layout renders the same markup on `/`; the blog layout is not there.
    assert_eq!(bh, ba[..1]);
    // The markers sit directly around the children, and close in reverse order.
    let root = &ba[0];
    let blog = &ba[1];
    assert!(a.contains(&format!("<body data-layout=\"root\"><!--{root}--><div data-layout=\"blog\"><!--{blog}--><section class=\"card\"><h2>Post a</h2>")), "{a}");
    assert!(
        a.contains(&format!(
            "</section><!--/{blog}--></div><!--/{root}--><script"
        )),
        "{a}"
    );
    // Error and 404 pages are wrapped in the same layouts.
    let nf = get("/nope").await.body_text();
    assert_eq!(boundaries(&nf), ba[..1], "{nf}");
}

#[tokio::test]
async fn nav_script_is_on_every_page_and_served() {
    let tag = "<script type=\"module\" src=\"/_rusty/nav.js?v=";
    for path in ["/", "/about", "/blog/x", "/nope", "/stream"] {
        let html = get(path).await.body_text();
        assert_eq!(html.matches(tag).count(), 1, "{path}: {html}");
        assert!(
            html.ends_with("data-rusty-nav></script></body></html>"),
            "{path}: {html}"
        );
    }
    // Streamed pages get it right before the held-back `</body></html>`.
    let (_, chunks) = chunks(Request::get("/stream")).await;
    assert!(chunks[chunks.len() - 2].contains(tag), "{chunks:?}");
    assert_eq!(chunks.last().unwrap(), "</body></html>");
    // Not in Markdown, not in API responses.
    let md = send(Request::get("/about").with_header("accept", "text/markdown")).await;
    assert!(!md.body_text().contains("nav.js"), "{}", md.body_text());
    assert!(!get("/api/hello").await.body_text().contains("nav.js"));

    let html = get("/").await.body_text();
    let src = &html[html.find(tag).unwrap() + "<script type=\"module\" src=\"".len()..];
    let src = &src[..src.find('"').unwrap()];
    let js = get(src).await;
    assert_eq!(js.status_code(), 200);
    assert_eq!(
        js.header_value("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(
        js.header_value("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    assert!(js.body_text().contains("x-rusty-nav"));
    assert_eq!(
        get("/_rusty/nav.js").await.header_value("cache-control"),
        Some("no-cache")
    );

    // `App::spa(false)`: no script.
    let off = app()
        .spa(false)
        .handle(Request::get("/about"))
        .await
        .body_text();
    assert!(!off.contains("nav.js"), "{off}");
}

#[tokio::test]
async fn nav_requests_are_buffered_with_full_head() {
    let req = Request::get("/stream").with_header("x-rusty-nav", "1");
    let res = app().handle_stream(req).await;
    assert!(
        !res.is_streaming(),
        "a navigation gets the whole page at once"
    );
    let res = res.collect().await;
    assert_eq!(res.header_value("x-rusty-render"), Some("buffered"));
    let html = plain(&res.body_text());
    order(
        &html,
        &[
            "<title>Stream · Fixture</title>",
            "<p class=\"slow\">Slow: world</p>",
            "<p class=\"fast\">fast</p>",
            "<footer>end</footer></body></html>",
        ],
    );
    assert!(!html.contains("<template"), "{html}");
    assert!(!html.contains("<script"), "{html}");

    // The `<head>` the client syncs: title, description and canonical from `metadata()`.
    let req = Request::get("/blog/%3Cscript%3E%22x").with_header("x-rusty-nav", "1");
    let html = send(req).await.body_text();
    let head = &html[..html.find("</head>").unwrap()];
    assert!(
        head.contains("<title>&lt;script&gt;&quot;x · Fixture</title>"),
        "{head}"
    );
    assert!(head.contains("<meta name=\"description\""), "{head}");
    assert!(
        head.contains("<link rel=\"canonical\" href=\"/blog/&lt;script&gt;&quot;x\">"),
        "{head}"
    );
}
