//! Cookies, signed cookies and sessions on the SQLite store, end to end through the
//! generated app. Its own test binary: it sets RUSTY_SECRET, RUSTY_SESSION_STORE and
//! RUSTY_DB for the whole process.

use futures_util::StreamExt;
use rusty::cookie::Keys;
use rusty::{Request, Response};
use rusty_fixture_app::app;

const NEW: &str = "fixture-secret-new-0123456789abcdefghijkl";
const OLD: &str = "fixture-secret-old-0123456789abcdefghijkl";

fn setup() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let db = std::env::temp_dir().join(format!(
            "rusty-fixture-sessions-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&db);
        std::env::set_var("RUSTY_DB", &db);
        std::env::set_var("RUSTY_SECRET", format!("{NEW},{OLD}"));
        std::env::set_var("RUSTY_SESSION_STORE", "db");
        std::env::remove_var("RUSTY_DEV");
        rusty::db::migrate(&schema_dir()).unwrap();
    });
}

fn schema_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rusty-fixture-migrations-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("0001_rusty_sessions.sql"),
        rusty::session::SCHEMA_SQL,
    )
    .unwrap();
    dir
}

async fn send(req: Request) -> Response {
    setup();
    app().handle(req).await
}

fn set_cookies(res: &Response) -> Vec<&str> {
    res.header_values("set-cookie")
}

/// The value of the `Set-Cookie` for `name`, if any.
fn set_value<'a>(res: &'a Response, name: &str) -> Option<&'a str> {
    set_cookies(res).into_iter().find_map(|c| {
        let (pair, _) = c.split_once(';').unwrap_or((c, ""));
        let (k, v) = pair.split_once('=')?;
        (k == name).then_some(v)
    })
}

#[tokio::test]
async fn parses_request_cookies() {
    let res = send(
        Request::get("/api/cookies")
            .with_header(
                "cookie",
                r#"dup=first; q="quoted value"; junk; =x; enc=a%20b%3Bc"#,
            )
            .with_header("cookie", "dup=second"),
    )
    .await;
    let body: rusty::serde_json::Value = rusty::serde_json::from_slice(res.body_bytes()).unwrap();
    assert_eq!(
        body["cookies"],
        rusty::json!([
            ["dup", "first"],
            ["q", "quoted value"],
            ["enc", "a b;c"],
            ["dup", "second"]
        ])
    );
    assert_eq!(body["first_dup"], "first");
    assert_eq!(body["signed"], rusty::serde_json::Value::Null);
}

#[tokio::test]
async fn sets_several_cookies_from_a_handler() {
    let res = send(Request::get("/api/cookies")).await;
    assert_eq!(res.status_code(), 200);
    let all = set_cookies(&res);
    assert_eq!(all.len(), 4, "{all:?}");
    assert_eq!(all[0], "one=1; Path=/; Secure; HttpOnly; SameSite=Lax");
    assert_eq!(all[1], "two=2; Path=/; Secure; HttpOnly; SameSite=Strict");
    assert!(all[2].starts_with("gone=; Path=/; Max-Age=0;"), "{all:?}");
    // From `req.set_cookie` in the handler, added after the handler's own.
    assert_eq!(
        all[3],
        "from-request=r; Path=/; Secure; HttpOnly; SameSite=Lax"
    );
    assert!(
        !all.iter().any(|c| c.contains("dropped")),
        "invalid name dropped"
    );
}

#[tokio::test]
async fn sets_cookies_from_a_page_buffered_and_streamed() {
    let res = send(Request::get("/cookies").with_header("cookie", "theme=dark")).await;
    assert!(res.body_text().contains("Theme: dark"));
    assert_eq!(
        set_cookies(&res),
        vec![
            "a=1; Path=/; Secure; HttpOnly; SameSite=Lax",
            "b=two%20words; Path=/; Max-Age=60; Secure; HttpOnly; SameSite=Lax",
        ],
        "the cookie set inside <Suspense> comes after the head and is dropped"
    );

    setup();
    let streamed = app().handle_stream(Request::get("/cookies")).await;
    assert!(streamed.is_streaming());
    let (head, body) = streamed.into_parts();
    // Without one, a streamed page also gets the form token cookie (forms may stream in).
    let set: Vec<&str> = set_cookies(&head)
        .into_iter()
        .filter(|c| !c.starts_with("__Host-rusty-csrf="))
        .collect();
    assert_eq!(set.len(), 2, "{:?}", head.headers());
    let html: Vec<Vec<u8>> = body.unwrap().collect().await;
    let html = String::from_utf8(html.concat()).unwrap();
    assert!(html.contains("late section"), "{html}");
}

#[tokio::test]
async fn signed_and_encrypted_cookies_reject_tampering_and_rotate() {
    let res = send(Request::new(
        rusty::Method::Post,
        "/api/cookies?value=cart-42",
    ))
    .await;
    assert_eq!(res.status_code(), 204);
    let signed = set_value(&res, "__Host-signed").unwrap().to_string();
    let sealed = set_value(&res, "__Host-sealed").unwrap().to_string();
    assert!(signed.starts_with("cart-42."), "{signed}");
    assert!(!sealed.contains("cart"), "encrypted values are opaque");
    // New cookies use the first (newest) secret.
    let newest = Keys::new(&[NEW]).unwrap();
    assert_eq!(
        newest.verify("__Host-signed", &signed).as_deref(),
        Some("cart-42")
    );

    let read = |cookie: String| async move {
        let res = send(Request::get("/api/cookies").with_header("cookie", cookie)).await;
        rusty::serde_json::from_slice::<rusty::serde_json::Value>(res.body_bytes()).unwrap()
    };
    let ok = read(format!("__Host-signed={signed}; __Host-sealed={sealed}")).await;
    assert_eq!(ok["signed"], "cart-42");
    assert_eq!(ok["sealed"], "cart-42");

    // Changed value, signature for another cookie, flipped ciphertext: all rejected.
    let tampered = signed.replacen("cart-42", "cart-43", 1);
    let other_name = newest.sign("other", "cart-42");
    let mut flipped = sealed.clone();
    let last = flipped.pop().unwrap();
    flipped.push(if last == 'A' { 'B' } else { 'A' });
    for cookie in [
        format!("__Host-signed={tampered}; __Host-sealed={flipped}"),
        format!("__Host-signed={other_name}; __Host-sealed=bm90LWVuY3J5cHRlZA"),
        "__Host-signed=cart-42; __Host-sealed=".to_string(),
    ] {
        let bad = read(cookie).await;
        assert_eq!(bad["signed"], rusty::serde_json::Value::Null);
        assert_eq!(bad["sealed"], rusty::serde_json::Value::Null);
    }

    // Rotation: cookies made with the old secret still verify while it is listed;
    // a secret that is not listed does not.
    let old = Keys::new(&[OLD]).unwrap();
    let from_old = old.sign("__Host-signed", "legacy");
    let sealed_old = old.encrypt("__Host-sealed", b"legacy");
    let rotated = read(format!(
        "__Host-signed={from_old}; __Host-sealed={sealed_old}"
    ))
    .await;
    assert_eq!(rotated["signed"], "legacy");
    assert_eq!(rotated["sealed"], "legacy");
    let stranger = Keys::new(&["some-other-secret-that-is-long-enough-xx"]).unwrap();
    let forged = read(format!(
        "__Host-signed={}",
        stranger.sign("__Host-signed", "legacy")
    ))
    .await;
    assert_eq!(forged["signed"], rusty::serde_json::Value::Null);
}

fn visits(res: &Response) -> String {
    let html = res.body_text();
    let start = html.find("<p class=\"visits\">").expect("visits paragraph") + 18;
    html[start..start + html[start..].find('<').unwrap()].to_string()
}

async fn visit(cookie: Option<&str>, query: &str) -> Response {
    let mut req = Request::get(&format!("/session{query}"));
    if let Some(cookie) = cookie {
        req = req.with_header("cookie", format!("__Host-rusty-session={cookie}"));
    }
    send(req).await
}

async fn stored_sessions() -> i64 {
    #[derive(rusty::serde::Deserialize)]
    #[serde(crate = "rusty::serde")]
    struct N {
        n: i64,
    }
    let n: Option<N> = rusty::db::db()
        .unwrap()
        .query_one(
            "SELECT COUNT(*) AS n FROM rusty_sessions",
            rusty::db::params![],
        )
        .await
        .unwrap();
    n.unwrap().n
}

#[tokio::test]
async fn sessions_on_the_sqlite_store() {
    // Create: the first visit sets a signed ID cookie and stores a hashed row.
    let first = visit(None, "").await;
    assert_eq!(visits(&first), "visits 1 new true");
    assert_eq!(
        first.header_value("x-rusty-cache"),
        Some("BYPASS"),
        "never cached"
    );
    let set = set_cookies(&first);
    assert_eq!(set.len(), 1, "{set:?}");
    assert!(set[0].starts_with("__Host-rusty-session="), "{set:?}");
    assert!(set[0].contains("; Path=/; Max-Age=2592000; Secure; HttpOnly; SameSite=Lax"));
    let cookie = set_value(&first, "__Host-rusty-session")
        .unwrap()
        .to_string();
    let id = Keys::new(&[NEW])
        .unwrap()
        .verify("__Host-rusty-session", &cookie)
        .unwrap();
    assert_eq!(id.len(), 43, "256-bit random ID, base64url");
    #[derive(rusty::serde::Deserialize)]
    #[serde(crate = "rusty::serde")]
    struct Row {
        id: String,
        data: String,
    }
    let rows: Vec<Row> = rusty::db::db()
        .unwrap()
        .query("SELECT id, data FROM rusty_sessions", rusty::db::params![])
        .await
        .unwrap();
    assert!(
        rows.iter().all(|r| r.id != id),
        "the raw ID is never stored"
    );
    assert!(rows.iter().any(|r| r.data == r#"{"visits":1}"#));

    // Read: the same cookie continues the session; nothing new to set.
    let second = visit(Some(&cookie), "").await;
    assert_eq!(visits(&second), "visits 2 new false");
    assert_eq!(second.header_value("x-rusty-cache"), Some("BYPASS"));
    assert!(
        set_cookies(&second).is_empty(),
        "{:?}",
        set_cookies(&second)
    );

    // A forged or tampered cookie starts a new session instead.
    let forged = visit(Some(&cookie.replacen(&id[..4], "AAAA", 1)), "").await;
    assert_eq!(visits(&forged), "visits 1 new true");

    // Regenerate: same data, new ID; the old ID stops working.
    let regen = visit(Some(&cookie), "?regenerate=1").await;
    assert_eq!(visits(&regen), "visits 3 new false");
    let renewed = set_value(&regen, "__Host-rusty-session")
        .unwrap()
        .to_string();
    assert_ne!(renewed, cookie);
    let stale = visit(Some(&cookie), "").await;
    assert_eq!(visits(&stale), "visits 1 new true", "old ID is gone");
    let kept = visit(Some(&renewed), "").await;
    assert_eq!(visits(&kept), "visits 4 new false");

    // Expire: past its absolute expiry the session starts again and the row is deleted.
    let before = stored_sessions().await;
    rusty::db::db()
        .unwrap()
        .execute(
            "UPDATE rusty_sessions SET expires_at = 1 WHERE data = ?1",
            rusty::db::params![r#"{"visits":4}"#],
        )
        .await
        .unwrap();
    let expired = visit(Some(&renewed), "").await;
    assert_eq!(visits(&expired), "visits 1 new true");
    assert_eq!(
        stored_sessions().await,
        before,
        "expired row deleted, new row stored"
    );

    // Clear: drops the stored session and the cookie.
    let fresh = set_value(&expired, "__Host-rusty-session")
        .unwrap()
        .to_string();
    let before = stored_sessions().await;
    let cleared = visit(Some(&fresh), "?clear=1").await;
    assert_eq!(visits(&cleared), "cleared");
    assert!(set_cookies(&cleared)[0].starts_with("__Host-rusty-session=; Path=/; Max-Age=0"));
    assert_eq!(stored_sessions().await, before - 1);
    assert_eq!(visits(&visit(Some(&fresh), "").await), "visits 1 new true");
}

#[tokio::test]
async fn a_request_in_flight_cannot_undo_a_sign_out() {
    use rusty_fixture_app::components::SESSION_GATE;
    use std::sync::atomic::Ordering;

    let first = visit(None, "").await;
    let cookie = set_value(&first, "__Host-rusty-session")
        .unwrap()
        .to_string();
    let header = format!("__Host-rusty-session={cookie}");
    // A (someone else holding the cookie) loads the session and waits; B signs out.
    let a = send(Request::get("/session/slow").with_header("cookie", header.clone()));
    let b = async {
        let cleared = visit(Some(&cookie), "?clear=1").await;
        assert_eq!(visits(&cleared), "cleared");
        SESSION_GATE.store(true, Ordering::SeqCst);
    };
    let (a, ()) = tokio::join!(a, b);
    assert_eq!(visits(&a), "visits 2");
    assert!(
        set_cookies(&a).iter().all(|c| c.contains("Max-Age=0")),
        "a revoked session is not re-issued: {:?}",
        set_cookies(&a)
    );
    // The signed-out ID stays dead.
    assert_eq!(visits(&visit(Some(&cookie), "").await), "visits 1 new true");
}
