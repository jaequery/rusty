//! Locales (`fixtures/app/rusty.toml`: `en` unprefixed, `fr` under `/fr/`): prefixed routing,
//! the detection order, `t!`, locale-keeping links, `<html lang>` / `hreflang` / `og:locale`,
//! the page cache keyed by locale, sections, `/llms.txt` and Markdown. Its own binary: it
//! fills the process-wide page cache.

use rusty::{Request, Response};
use rusty_fixture_app::app;

async fn send(req: Request) -> Response {
    app().handle(req).await
}

async fn get(path: &str) -> Response {
    send(Request::get(path)).await
}

/// The text of the first element with `class="{class}"`.
fn class_text(html: &str, class: &str) -> String {
    let open = format!("class=\"{class}\"");
    let at = html
        .find(&open)
        .unwrap_or_else(|| panic!("no {open} in {html}"));
    let start = at + html[at..].find('>').unwrap() + 1;
    let end = start + html[start..].find('<').unwrap();
    html[start..end].to_string()
}

/// The `href` of the link with `class="{class}"`.
fn link(html: &str, class: &str) -> String {
    let open = format!("<a class=\"{class}\" href=\"");
    let at = html
        .find(&open)
        .unwrap_or_else(|| panic!("no {open} in {html}"))
        + open.len();
    html[at..at + html[at..].find('"').unwrap()].to_string()
}

#[tokio::test]
async fn every_page_is_served_under_each_locale() {
    let fr = get("/fr/intl").await;
    assert_eq!(fr.status_code(), 200);
    let html = fr.body_text();
    assert_eq!(class_text(&html, "locale"), "fr");
    assert!(html.contains("<h1>Bonjour</h1>"), "{html}");
    // Values are escaped like any `view!` text; plurals follow the locale (fr: 0 and 1 are `one`).
    assert_eq!(class_text(&html, "greeting"), "Bienvenue, &lt;Ann&gt; !");
    assert_eq!(class_text(&html, "items"), "1 article");
    let zero = get("/fr/intl?n=0").await.body_text();
    assert_eq!(class_text(&zero, "items"), "0 article");

    let en = get("/intl?n=2").await.body_text();
    assert_eq!(class_text(&en, "locale"), "en");
    assert!(en.contains("<h1>Hello</h1>"), "{en}");
    assert_eq!(class_text(&en, "items"), "2 items");
    assert_eq!(
        class_text(&get("/intl?n=0").await.body_text(), "items"),
        "0 items"
    );

    // The root, dynamic routes and trailing slashes work under a prefix too.
    assert_eq!(get("/fr").await.status_code(), 200);
    assert_eq!(get("/fr/").await.status_code(), 200);
    assert_eq!(get("/fr/blog/hello").await.status_code(), 200);
    // API routes have no locale; unknown locales are plain unknown paths.
    assert_eq!(get("/api/hello").await.status_code(), 200);
    assert_eq!(get("/fr/api/hello").await.status_code(), 404);
    assert_eq!(get("/de/intl").await.status_code(), 404);
    // The 404 page of a locale says so.
    let missing = get("/fr/nope").await;
    assert_eq!(missing.status_code(), 404);
}

#[tokio::test]
async fn detection_goes_path_cookie_accept_language_default() {
    let locale = |req: Request| async move { class_text(&send(req).await.body_text(), "locale") };
    // Nothing: the default.
    assert_eq!(locale(Request::get("/intl")).await, "en");
    // Accept-Language, by quality and language.
    assert_eq!(
        locale(Request::get("/intl").with_header("accept-language", "de, fr-CH;q=0.8, en;q=0.5"))
            .await,
        "fr"
    );
    // The cookie beats Accept-Language.
    assert_eq!(
        locale(
            Request::get("/intl")
                .with_header("cookie", "rusty-locale=fr")
                .with_header("accept-language", "en")
        )
        .await,
        "fr"
    );
    // An unknown cookie value is ignored.
    assert_eq!(
        locale(
            Request::get("/intl")
                .with_header("cookie", "rusty-locale=xx")
                .with_header("accept-language", "fr")
        )
        .await,
        "fr"
    );
    // The path beats everything.
    assert_eq!(
        locale(
            Request::get("/fr/intl")
                .with_header("cookie", "rusty-locale=en")
                .with_header("accept-language", "en")
        )
        .await,
        "fr"
    );
    // Unprefixed pages vary on what detection reads; prefixed ones do not.
    let detected = get("/intl").await;
    assert_eq!(
        detected.header_value("vary"),
        Some("Accept, Cookie, Accept-Language")
    );
    assert_eq!(get("/fr/intl").await.header_value("vary"), Some("Accept"));
}

#[tokio::test]
async fn links_keep_the_current_locale() {
    let fr = get("/fr/intl").await.body_text();
    assert_eq!(link(&fr, "self"), "/fr/intl");
    assert_eq!(link(&fr, "post"), "/fr/blog/hi");
    assert_eq!(link(&fr, "to-fr"), "/fr/intl");
    assert_eq!(link(&fr, "to-en"), "/intl");
    assert_eq!(link(&fr, "api"), "/api/hello");

    let en = get("/intl").await.body_text();
    assert_eq!(link(&en, "self"), "/intl");
    assert_eq!(link(&en, "to-fr"), "/fr/intl");
    // A detected locale is kept too.
    let cookie = send(Request::get("/intl").with_header("cookie", "rusty-locale=fr")).await;
    assert_eq!(link(&cookie.body_text(), "self"), "/fr/intl");

    // Outside a request, links have no prefix; `.locale()` adds one.
    let _ = app();
    assert_eq!(rusty_fixture_app::routes::intl(), "/intl");
    assert_eq!(rusty_fixture_app::routes::intl().locale("fr"), "/fr/intl");
    assert_eq!(rusty_fixture_app::routes::home().locale("fr"), "/fr");
    assert_eq!(
        rusty_fixture_app::routes::intl()
            .query("n", 2)
            .locale("fr")
            .locale("en"),
        "/intl?n=2"
    );
}

#[tokio::test]
async fn pages_get_lang_hreflang_and_og_locale() {
    let html = get("/fr/intl?n=2").await.body_text();
    assert!(
        html.starts_with("<!DOCTYPE html><html lang=\"fr\">"),
        "{html}"
    );
    assert!(html.contains("<title>Intl · Fixture</title>"), "{html}");
    for tag in [
        r#"<link rel="alternate" hreflang="en" href="/intl?n=2">"#,
        r#"<link rel="alternate" hreflang="fr" href="/fr/intl?n=2">"#,
        r#"<link rel="alternate" hreflang="x-default" href="/intl?n=2">"#,
        r#"<meta property="og:locale" content="fr">"#,
        r#"<meta property="og:locale:alternate" content="en">"#,
    ] {
        assert!(html.contains(tag), "{tag} in {html}");
    }
    let head_end = html.find("</head>").unwrap();
    assert!(html.find("hreflang").unwrap() < head_end, "{html}");

    let en = get("/").await.body_text();
    assert!(en.starts_with("<!DOCTYPE html><html lang=\"en\">"), "{en}");
    assert!(en.contains(r#"hreflang="fr" href="/fr">"#), "{en}");
}

#[tokio::test]
async fn the_page_cache_keeps_one_copy_per_locale() {
    let get_with = |path: &'static str, headers: &'static [(&'static str, &'static str)]| async move {
        let mut req = Request::get(path);
        for (k, v) in headers {
            req = req.with_header(*k, *v);
        }
        let res = send(req).await;
        (
            res.header_value("x-rusty-cache").unwrap_or("").to_string(),
            class_text(&res.body_text(), "render"),
        )
    };
    let (status, fr) = get_with("/intl/cached", &[("cookie", "rusty-locale=fr")]).await;
    assert_eq!(status, "MISS");
    assert!(fr.starts_with("fr "), "{fr}");
    // Detection never makes the page personal: the French copy is shared.
    assert_eq!(
        get_with("/intl/cached", &[("cookie", "rusty-locale=fr")]).await,
        ("HIT".to_string(), fr.clone())
    );
    assert_eq!(
        get_with("/intl/cached", &[("accept-language", "fr")]).await,
        ("HIT".to_string(), fr.clone())
    );
    assert_eq!(
        get_with("/fr/intl/cached", &[]).await,
        ("HIT".to_string(), fr.clone())
    );
    // English is another copy.
    let (status, en) = get_with("/intl/cached", &[]).await;
    assert_eq!(status, "MISS");
    assert!(en.starts_with("en "), "{en}");
    assert_eq!(get_with("/intl/cached", &[]).await.0, "HIT");

    // `revalidate_path` drops every locale, prefixed or not.
    rusty::cache::revalidate_path("/fr/intl/cached").await;
    assert_eq!(get_with("/intl/cached", &[]).await.0, "MISS");
    assert_eq!(get_with("/fr/intl/cached", &[]).await.0, "MISS");
}

#[tokio::test]
async fn suspense_sections_keep_the_locale() {
    let html = get("/fr/intl/stream").await.body_text();
    assert_eq!(class_text(&html, "late"), "late Bonjour /fr/intl");
    let streamed = app()
        .handle_stream(Request::get("/fr/intl/stream"))
        .await
        .collect()
        .await
        .body_text();
    assert!(streamed.contains("late Bonjour /fr/intl"), "{streamed}");
}

#[tokio::test]
async fn llms_txt_and_markdown_per_locale() {
    let index = get("/llms.txt").await.body_text();
    assert!(index.contains("## Locales"), "{index}");
    assert!(index.contains("[/intl](/intl)"), "{index}");
    let fr = get("/fr/llms.txt").await;
    assert_eq!(fr.status_code(), 200);
    let fr = fr.body_text();
    assert!(fr.contains("[/intl](/fr/intl)"), "{fr}");
    assert!(fr.contains("(/AGENTS.md)"), "{fr}");

    let md = send(Request::get("/fr/intl").with_header("accept", "text/markdown")).await;
    assert_eq!(
        md.header_value("content-type"),
        Some("text/markdown; charset=utf-8")
    );
    assert!(
        md.body_text().starts_with("# Bonjour"),
        "{}",
        md.body_text()
    );
}
