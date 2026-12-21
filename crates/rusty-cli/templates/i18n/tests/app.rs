//! Example tests. They call the app in process through `rusty::test` (no server, no
//! port): every request goes through the real routes, layouts and middleware.
//! Run them with `rusty test`; see "Testing" and "Internationalization (i18n)" in AGENTS.md.

use rusty::test;
use {{crate_ident}}::app;

#[tokio::test]
async fn home_is_english_at_root_and_french_under_fr() {
    let app = test::app(app());
    let en = app.get("/").await;
    en.assert_status(200);
    assert_eq!(en.select("html").attr("lang").as_deref(), Some("en"));
    assert!(en.select("h1").text().starts_with("Hello"));

    let fr = app.get("/fr").await;
    fr.assert_status(200);
    assert_eq!(fr.select("html").attr("lang").as_deref(), Some("fr"));
    assert!(fr.select("h1").text().starts_with("Bonjour"));
    // Search engines learn about both versions.
    let alternates = fr.select("link[rel=alternate]").attrs("hreflang");
    assert!(alternates.contains(&"en".to_string()), "{alternates:?}");
}

#[tokio::test]
async fn links_keep_the_locale_and_the_switcher_changes_it() {
    let app = test::app(app());
    let fr = app.get("/fr/about").await;
    let links = fr.select("header nav a").attrs("href");
    // Home and About stay French; the last link switches this page to English.
    assert_eq!(links, ["/fr", "/fr/about", "/about"]);
}

#[tokio::test]
async fn the_locale_cookie_and_accept_language_pick_french() {
    let app = test::app(app());
    let res = app.get("/about").header("accept-language", "fr-FR,fr;q=0.9").await;
    assert_eq!(res.select("html").attr("lang").as_deref(), Some("fr"));
    let res = app.get("/").cookie("rusty-locale", "fr").await;
    assert!(res.select("h1").text().starts_with("Bonjour"));
}
