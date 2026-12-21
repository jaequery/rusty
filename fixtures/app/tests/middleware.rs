//! `app/middleware.rs` end to end: continue, redirect, rewrite, respond, the matcher,
//! headers and cookies on continue, the page cache, streaming and framework files.
//! Its own test binary: it sets RUSTY_SECRET (the `/admin` gate reads the session).

use futures_util::StreamExt;
use rusty::{Method, Request, Response};
use rusty_fixture_app::app;

fn setup() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_var("RUSTY_SECRET", "middleware-secret-0123456789abcdefghijkl");
        std::env::remove_var("RUSTY_SESSION_STORE");
        std::env::remove_var("RUSTY_DEV");
        std::env::remove_var("RUSTY_CACHE");
    });
}

async fn send(req: Request) -> Response {
    setup();
    app().handle(req).await
}

async fn get(path: &str) -> Response {
    send(Request::get(path)).await
}

/// The `name=value` pair of the `Set-Cookie` for `name`.
fn cookie_pair(res: &Response, name: &str) -> Option<String> {
    res.header_values("set-cookie").into_iter().find_map(|c| {
        let pair = c.split(';').next()?;
        pair.starts_with(&format!("{name}="))
            .then(|| pair.to_string())
    })
}

#[tokio::test]
async fn continue_adds_headers_and_cookies() {
    let res = get("/mw/page").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.header_value("x-middleware"), Some("seen"));
    assert!(res.body_text().contains("path /mw/page from direct"));
    assert!(res.header_values("set-cookie").is_empty());

    let res = get("/mw/page?greet").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(
        cookie_pair(&res, "mw-greeted").as_deref(),
        Some("mw-greeted=1")
    );
    assert_eq!(res.header_value("x-middleware"), Some("seen"));

    // Also for URLs with no route: the 404 page still passes through middleware.
    let res = get("/mw/nothing-here").await;
    assert_eq!(res.status_code(), 404);
    assert_eq!(res.header_value("x-middleware"), Some("seen"));

    // HEAD gets the same head, no body.
    let res = send(Request::new(Method::Head, "/mw/page")).await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.header_value("x-middleware"), Some("seen"));
    assert!(res.body_bytes().is_empty());
}

#[tokio::test]
async fn redirect_and_respond_skip_the_route() {
    let res = get("/mw/old").await;
    assert_eq!(res.status_code(), 307);
    assert_eq!(res.header_value("location"), Some("/mw/page"));
    assert!(res.body_bytes().is_empty());

    let res = get("/mw/teapot").await;
    assert_eq!(res.status_code(), 418);
    assert_eq!(res.body_text(), "short and stout");
    // Any method: middleware runs before the route decides what it allows.
    let res = send(Request::new(Method::Post, "/mw/teapot")).await;
    assert_eq!(res.status_code(), 418);
    let res = send(Request::new(Method::Head, "/mw/teapot")).await;
    assert_eq!(res.status_code(), 418);
    assert!(res.body_bytes().is_empty());
}

#[tokio::test]
async fn rewrite_serves_another_route_under_the_same_url() {
    let res = get("/mw/renamed").await;
    assert_eq!(res.status_code(), 200);
    assert!(
        res.body_text().contains("path /mw/page from renamed"),
        "{}",
        res.body_text()
    );
    assert_eq!(res.header_value("x-middleware"), Some("rewrote"));

    // The rewritten path is matched like any URL: params come from it.
    let html = get("/mw/post").await.body_text();
    assert!(html.contains("<h2>Post from middleware</h2>"), "{html}");

    // Not a path on this site: RUSTY-E113, a 500 from error.rs.
    let res = get("/mw/escape").await;
    assert_eq!(res.status_code(), 500);
    assert!(!res.body_text().contains("evil.example"));
}

#[tokio::test]
async fn errors_and_panics_render_error_pages() {
    let res = get("/mw/forbidden").await;
    assert_eq!(res.status_code(), 403);
    assert!(res.body_text().contains("no entry"), "{}", res.body_text());
    let res = get("/mw/panic").await;
    assert_eq!(res.status_code(), 500);
}

#[tokio::test]
async fn matcher_includes_and_excludes() {
    // Outside MATCHER: middleware does not run.
    let res = get("/about").await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.header_value("x-middleware"), None);
    let res = get("/login?next=/admin").await;
    assert_eq!(res.status_code(), 200);
    // `/mw/*rest` needs at least one segment: `/mw` itself is not matched (404, no header).
    let res = get("/mw").await;
    assert_eq!(res.status_code(), 404);
    assert_eq!(res.header_value("x-middleware"), None);
    // `/admin` and `/admin/*rest` both are.
    assert_eq!(get("/admin").await.status_code(), 307);
    assert_eq!(get("/admin/users/7").await.status_code(), 307);
}

#[tokio::test]
async fn framework_files_are_skipped() {
    // MATCHER lists `/_rusty/*rest`, and the middleware would answer 500 there.
    let res = get(rusty::NAV_SCRIPT_PATH).await;
    assert_eq!(res.status_code(), 200);
    assert!(res
        .header_value("content-type")
        .unwrap()
        .contains("javascript"));
    std::env::set_var("RUSTY_EXPOSE_ROUTES", "1");
    let res = get("/_rusty/routes.json").await;
    std::env::remove_var("RUSTY_EXPOSE_ROUTES");
    assert_eq!(res.status_code(), 200);
    let table: rusty::serde_json::Value = rusty::serde_json::from_slice(res.body_bytes()).unwrap();
    assert_eq!(
        table["middleware"],
        rusty::json!({
            "file": "app/middleware.rs",
            "matcher": ["/admin", "/admin/*rest", "/mw/*rest", "/stream", "/api/posts/*rest", "/_rusty/*rest"],
            "async": true,
        })
    );
    assert_eq!(get("/llms.txt").await.status_code(), 200);
}

#[tokio::test]
async fn admin_is_gated_by_a_session_flag() {
    // Logged out: redirected to the login page, never cached.
    for _ in 0..2 {
        let res = get("/admin").await;
        assert_eq!(res.status_code(), 307);
        assert_eq!(res.header_value("location"), Some("/login?next=/admin"));
        assert_eq!(res.header_value("x-rusty-cache"), None);
    }

    let login = send(Request::new(Method::Post, "/api/login")).await;
    assert_eq!(login.status_code(), 204);
    let session = cookie_pair(&login, "__Host-rusty-session").expect("session cookie");

    // Logged in: the page renders. Middleware loaded the session, so the render is
    // personal: BYPASS, never stored for the logged-out visitors above.
    for _ in 0..2 {
        let res = send(Request::get("/admin").with_header("cookie", session.as_str())).await;
        assert_eq!(res.status_code(), 200, "{}", res.body_text());
        assert!(res.body_text().contains("Welcome back"));
        assert_eq!(res.header_value("x-admin"), Some("yes"));
        assert_eq!(res.header_value("x-rusty-cache"), Some("BYPASS"));
    }
    // Still a redirect without the session, however the path is spelled.
    for path in [
        "/admin",
        "/admin/",
        "//admin",
        "/%61dmin",
        "/admin//",
        "//admin//x",
    ] {
        assert_eq!(get(path).await.status_code(), 307, "{path}");
    }
    // A section under /admin with no page: the gate runs, then the 404.
    let res = send(Request::get("/admin/missing").with_header("cookie", session.as_str())).await;
    assert_eq!(res.status_code(), 404);

    // Logged out again.
    let logout =
        send(Request::new(Method::Delete, "/api/login").with_header("cookie", session.as_str()))
            .await;
    let cleared = cookie_pair(&logout, "__Host-rusty-session").expect("cleared cookie");
    let res = send(Request::get("/admin").with_header("cookie", cleared.as_str())).await;
    assert_eq!(res.status_code(), 307);
}

#[tokio::test]
async fn middleware_runs_before_the_page_cache() {
    let first = get("/mw/cached").await;
    assert_eq!(first.header_value("x-rusty-cache"), Some("MISS"));
    assert_eq!(first.header_value("x-middleware"), Some("seen"));
    let render = |res: &Response| {
        let html = res.body_text();
        let i = html.find("render ").unwrap();
        html[i..i + 8].to_string()
    };
    // A HIT still went through middleware: its header is added to every response,
    // never stored with the page.
    let hit = get("/mw/cached").await;
    assert_eq!(hit.header_value("x-rusty-cache"), Some("HIT"));
    assert_eq!(hit.header_value("x-middleware"), Some("seen"));
    assert_eq!(render(&hit), render(&first));
    // A cookie set by middleware is added to the cached response, and is not stored.
    let greeted = get("/mw/cached?greet").await;
    assert_eq!(
        cookie_pair(&greeted, "mw-greeted").as_deref(),
        Some("mw-greeted=1")
    );
    assert_eq!(greeted.header_value("x-rusty-cache"), Some("BYPASS"));
    let again = get("/mw/cached?greet").await;
    assert_eq!(again.header_value("x-rusty-cache"), Some("BYPASS"));
    assert!(get("/mw/cached")
        .await
        .header_values("set-cookie")
        .is_empty());

    // A rewrite chosen from a cookie: each variant is cached under its own path, so
    // one visitor's variant is never a HIT for another.
    let b = send(Request::get("/mw/ab").with_header("cookie", "bucket=b")).await;
    assert!(b.body_text().contains("variant b"));
    let a = get("/mw/ab").await;
    assert!(a.body_text().contains("variant a"), "{}", a.body_text());
    let b2 = send(Request::get("/mw/ab").with_header("cookie", "bucket=b")).await;
    assert!(b2.body_text().contains("variant b"));
    assert_eq!(b2.header_value("x-rusty-cache"), Some("HIT"));
    let a2 = get("/mw/ab").await;
    assert!(a2.body_text().contains("variant a"));
    assert_eq!(a2.header_value("x-rusty-cache"), Some("HIT"));
}

#[tokio::test]
async fn streamed_pages_get_middleware_headers() {
    setup();
    let res = app()
        .handle_stream(Request::get("/stream").with_header("user-agent", "Mozilla/5.0"))
        .await;
    let (head, body) = res.into_parts();
    assert!(body.is_some(), "the page streams");
    assert_eq!(head.header_value("x-middleware"), Some("seen"));
    assert_eq!(
        head.header_value("x-rusty-render"),
        Some("streamed-in-order")
    );
    let mut body = body.unwrap();
    let mut html = String::new();
    while let Some(chunk) = body.next().await {
        html.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(html.contains("<footer>end</footer>"), "{html}");
}

#[tokio::test]
async fn unsafe_response_headers_are_dropped_and_vary_is_merged() {
    // No page there: the 404 still goes through middleware.
    let res = get("/mw/badheader").await;
    assert_eq!(res.status_code(), 404);
    assert_eq!(res.header_value("x-bad"), None);
    assert!(res.header_values("set-cookie").is_empty());

    // `Vary: Accept` (Markdown negotiation) survives a middleware `vary` (`Cookie`, merged
    // without a duplicate into the locale sources the fixture's unprefixed pages vary on).
    let res = get("/mw/vary").await;
    assert_eq!(
        res.header_value("vary"),
        Some("Accept, Cookie, Accept-Language")
    );
}

#[tokio::test]
async fn errors_on_api_routes_are_json() {
    let res = get("/api/posts/7?deny").await;
    assert_eq!(res.status_code(), 401);
    assert_eq!(res.header_value("content-type"), Some("application/json"));
    assert!(res.body_text().contains("sign in first"));
    assert_eq!(get("/api/posts/7").await.status_code(), 200);
}
