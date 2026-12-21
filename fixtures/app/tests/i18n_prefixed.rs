//! `prefix_default = true`: every page lives under a locale, and unprefixed page URLs
//! redirect to the detected one. Its own binary: the fixture app with another `I18n`.

use rusty::{I18n, Request, Response};

static PREFIXED: I18n = I18n::new(&["en", "fr"], "en")
    .prefix_default(true)
    .base_url("https://fixture.test");

async fn send(req: Request) -> Response {
    rusty_fixture_app::app()
        .with_i18n(&PREFIXED)
        .handle(req)
        .await
}

async fn redirect(req: Request) -> (u16, String) {
    let res = send(req).await;
    (
        res.status_code(),
        res.header_value("location").unwrap_or("").to_string(),
    )
}

#[tokio::test]
async fn unprefixed_pages_redirect_to_the_detected_locale() {
    assert_eq!(redirect(Request::get("/")).await, (307, "/en".into()));
    assert_eq!(
        redirect(Request::get("/").with_header("accept-language", "fr-FR,fr;q=0.9")).await,
        (307, "/fr".into())
    );
    assert_eq!(
        redirect(
            Request::get("/intl?n=2")
                .with_header("cookie", "rusty-locale=fr")
                .with_header("accept-language", "en")
        )
        .await,
        (307, "/fr/intl?n=2".into())
    );
    let res = send(Request::get("/")).await;
    assert_eq!(res.header_value("vary"), Some("Cookie, Accept-Language"));

    // Not redirected: API routes, framework files, other methods, prefixed URLs.
    assert_eq!(send(Request::get("/api/hello")).await.status_code(), 200);
    assert_eq!(
        send(Request::get("/_rusty/nav.js")).await.status_code(),
        200
    );
    assert_eq!(send(Request::get("/llms.txt")).await.status_code(), 200);
    assert_ne!(
        send(Request::new(rusty::Method::Post, "/intl"))
            .await
            .status_code(),
        307
    );
    assert_eq!(send(Request::get("/en/intl")).await.status_code(), 200);
}

#[tokio::test]
async fn the_default_locale_is_prefixed_in_links_and_alternates() {
    let html = send(Request::get("/en/intl")).await.body_text();
    assert!(html.contains("<p class=\"locale\">en</p>"), "{html}");
    assert!(
        html.contains("<a class=\"self\" href=\"/en/intl\">"),
        "{html}"
    );
    assert!(
        html.contains("<a class=\"to-en\" href=\"/en/intl\">"),
        "{html}"
    );
    assert!(
        html.contains("<a class=\"to-fr\" href=\"/fr/intl\">"),
        "{html}"
    );
    for tag in [
        r#"hreflang="en" href="https://fixture.test/en/intl""#,
        r#"hreflang="fr" href="https://fixture.test/fr/intl""#,
        r#"hreflang="x-default" href="https://fixture.test/en/intl""#,
    ] {
        assert!(html.contains(tag), "{tag} in {html}");
    }
}
