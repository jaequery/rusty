//! Images: the `/_rusty/image` optimizer (formats from `Accept`, widths, allowlist, limits,
//! caching), `<Image>` in a page, and `opengraph_image.rs` (PNG, metadata, cache). Its own
//! binary: it fills the process-wide cache.

use rusty::{Request, Response};
use rusty_fixture_app::{app, MANIFEST};

async fn get(path: &str, accept: &str) -> Response {
    app()
        .handle(Request::get(path).with_header("accept", accept))
        .await
}

const AVIF_FIRST: &str = "image/avif,image/webp,image/apng,image/*,*/*;q=0.8";

#[tokio::test]
async fn formats_follow_accept() {
    let url = "/_rusty/image?url=/images/photo.jpg&w=64&q=75";
    for (accept, mime, magic) in [
        (AVIF_FIRST, "image/avif", &b"ftypavif"[..]),
        ("image/webp,*/*", "image/webp", &b"WEBP"[..]),
        ("*/*", "image/jpeg", &b"\xff\xd8\xff"[..]),
    ] {
        let res = get(url, accept).await;
        assert_eq!(res.status_code(), 200, "{accept}: {}", res.body_text());
        assert_eq!(res.header_value("content-type"), Some(mime));
        assert_eq!(res.header_value("vary"), Some("Accept"));
        let body = res.body_bytes();
        assert!(
            body.windows(magic.len()).take(16).any(|w| w == magic),
            "{mime} does not look like one"
        );
    }
    // An explicit format wins; a transparent PNG stays PNG without AVIF/WebP.
    let res = get("/_rusty/image?url=/images/photo.jpg&w=64&f=png", AVIF_FIRST).await;
    assert_eq!(res.header_value("content-type"), Some("image/png"));
    let res = get("/_rusty/image?url=/images/logo.png&w=32", "*/*").await;
    assert_eq!(res.header_value("content-type"), Some("image/png"));
}

#[tokio::test]
async fn only_allowed_widths_sources_and_values() {
    for (url, status) in [
        ("/_rusty/image?url=/images/photo.jpg&w=65", 400),
        ("/_rusty/image?url=/images/photo.jpg&w=100000", 400),
        ("/_rusty/image?url=/images/photo.jpg&w=64&q=101", 400),
        ("/_rusty/image?url=/images/photo.jpg", 400),
        ("/_rusty/image?url=https://example.com/a.jpg&w=64", 400),
        ("/_rusty/image?url=//example.com/a.jpg&w=64", 400),
        ("/_rusty/image?url=/../Cargo.toml&w=64", 400),
        ("/_rusty/image?url=/images/missing.jpg&w=64", 404),
        ("/_rusty/image?url=/robots.txt&w=64", 422),
    ] {
        let res = get(url, AVIF_FIRST).await;
        assert_eq!(res.status_code(), status, "{url}: {}", res.body_text());
        assert_eq!(res.header_value("cache-control"), Some("no-store"), "{url}");
    }
    let res = get("/_rusty/image?url=/images/photo.jpg&w=65", "*/*").await;
    assert!(res
        .body_text()
        .starts_with("[RUSTY-E150] width 65 is not allowed"));
}

#[tokio::test]
async fn cache_headers_and_reuse() {
    let hash = rusty::image::content_hash(
        &std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/public/images/photo.jpg"
        ))
        .unwrap(),
    );
    let versioned = format!("/_rusty/image?url=/images/photo.jpg&w=128&v={}", &hash[..8]);
    let res = get(&versioned, "*/*").await;
    assert_eq!(
        res.header_value("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    // Another version (the file changed since the page rendered): not forever.
    let res = get(
        "/_rusty/image?url=/images/photo.jpg&w=128&v=00000000",
        "*/*",
    )
    .await;
    assert_eq!(
        res.header_value("cache-control"),
        Some("public, max-age=3600")
    );
    // The second answer comes from the cache: the same bytes.
    let again = get(&versioned, "*/*").await;
    assert_eq!(
        again.body_bytes(),
        get(&versioned, "*/*").await.body_bytes()
    );
}

#[tokio::test]
async fn image_component_in_a_page() {
    let res = get("/images", "text/html").await;
    assert_eq!(res.status_code(), 200);
    let html = res.body_text();
    assert!(html.contains("<img src=\"/_rusty/image?url=/images/photo.jpg&amp;w=384&amp;q=75\" srcset=\"/_rusty/image?url=/images/photo.jpg&amp;w=256&amp;q=75 1x, /_rusty/image?url=/images/photo.jpg&amp;w=384&amp;q=75 2x\" alt=\"A gradient\" width=\"160\" height=\"80\" fetchpriority=\"high\" loading=\"eager\" decoding=\"async\">"), "{html}");
    assert!(html.contains(" sizes=\"64px\" alt=\"\" width=\"64\" height=\"64\" loading=\"lazy\" decoding=\"async\">"), "{html}");
}

#[tokio::test]
async fn opengraph_image_is_a_png_in_the_metadata() {
    let route = MANIFEST
        .routes
        .iter()
        .find(|r| r.path == "/images/opengraph-image")
        .unwrap();
    assert_eq!(route.file, "app/images/opengraph_image.rs");
    assert_eq!(route.methods, ["GET"]);

    let html = get("/images", "text/html").await.body_text();
    assert!(
        html.contains("<meta property=\"og:image\" content=\"/images/opengraph-image\">"),
        "{html}"
    );
    assert!(
        html.contains("<meta name=\"twitter:card\" content=\"summary_large_image\">"),
        "{html}"
    );
    assert!(
        html.contains("<meta name=\"twitter:image\" content=\"/images/opengraph-image\">"),
        "{html}"
    );
    // Pages outside the folder get none.
    assert!(!get("/", "text/html").await.body_text().contains("og:image"));

    let res = get("/images/opengraph-image", "*/*").await;
    assert_eq!(res.status_code(), 200, "{}", res.body_text());
    assert_eq!(res.header_value("content-type"), Some("image/png"));
    let png = res.body_bytes();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // IHDR: 600 x 315 (SIZE).
    assert_eq!(&png[16..24], &[0, 0, 2, 88, 0, 0, 1, 59]);
    let again = get("/images/opengraph-image", "*/*").await;
    assert_eq!(again.header_value("x-rusty-cache"), Some("HIT"));
    assert_eq!(again.body_bytes(), png);

    // A dynamic folder: params fill the URL, the default size is 1200 x 630.
    let html = get("/static/one", "text/html").await.body_text();
    assert!(
        html.contains("content=\"/static/one/opengraph-image\""),
        "{html}"
    );
    let res = get("/static/one/opengraph-image", "*/*").await;
    assert_eq!(&res.body_bytes()[16..24], &[0, 0, 4, 176, 0, 0, 2, 118]);
}
