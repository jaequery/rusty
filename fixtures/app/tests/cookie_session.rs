//! Sessions on the default cookie store (encrypted, no database). Its own test binary:
//! it sets RUSTY_SECRET for the whole process.

use rusty::{Request, Response};
use rusty_fixture_app::app;

async fn visit(cookie: Option<&str>) -> Response {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_var("RUSTY_SECRET", "cookie-store-secret-0123456789abcdefghij");
        std::env::remove_var("RUSTY_SESSION_STORE");
        std::env::remove_var("RUSTY_DEV");
    });
    let mut req = Request::get("/session");
    if let Some(cookie) = cookie {
        req = req.with_header("cookie", format!("__Host-rusty-session={cookie}"));
    }
    app().handle(req).await
}

fn session_cookie(res: &Response) -> String {
    let set = res.header_values("set-cookie");
    assert_eq!(set.len(), 1, "{set:?}");
    let value = set[0].strip_prefix("__Host-rusty-session=").unwrap();
    value.split(';').next().unwrap().to_string()
}

#[tokio::test]
async fn sessions_in_an_encrypted_cookie() {
    let first = visit(None).await;
    assert!(first.body_text().contains("visits 1 new true"));
    let cookie = session_cookie(&first);
    assert!(!cookie.contains("visits"), "the data is encrypted");
    let second = visit(Some(&cookie)).await;
    assert!(second.body_text().contains("visits 2 new false"));
    // Every change re-seals the cookie.
    let third = visit(Some(&session_cookie(&second))).await;
    assert!(third.body_text().contains("visits 3 new false"));
    // A changed cookie is ignored: a new session starts.
    let mut bad = cookie.clone();
    bad.replace_range(10..11, if &bad[10..11] == "A" { "B" } else { "A" });
    assert!(visit(Some(&bad))
        .await
        .body_text()
        .contains("visits 1 new true"));
    // Without RUSTY_SECRET nothing would be readable; with it, the old copy still
    // decrypts (a cookie store cannot revoke copies: use the db store for logins).
    assert!(visit(Some(&cookie))
        .await
        .body_text()
        .contains("visits 2 new false"));
}
