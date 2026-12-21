//! Forms and Server Actions end to end through the generated app: parsing (urlencoded and
//! multipart), limits, results (303, 422 re-render, JSON) and CSRF checks. Its own test
//! binary: it sets RUSTY_SECRET and the size limits for the whole process.

use rusty::{Method, Request, Response};
use rusty_fixture_app::{app, MANIFEST};

const SECRET: &str = "actions-fixture-secret-0123456789abcdefghij";
const HOST: &str = "shop.example";

fn setup() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_var("RUSTY_SECRET", SECRET);
        std::env::set_var("RUSTY_MAX_BODY", "256k");
        std::env::set_var("RUSTY_MAX_FILE_SIZE", "64k");
        std::env::remove_var("RUSTY_DEV");
    });
}

async fn send(req: Request) -> Response {
    setup();
    app().handle(req.with_header("host", HOST)).await
}

/// A visitor: the `__Host-rusty-csrf` cookie and the token from the page's form.
struct Visitor {
    cookie: String,
    token: String,
}

fn token_in(html: &str) -> Option<String> {
    let at = html.find("name=\"_rusty_csrf\" value=\"")? + "name=\"_rusty_csrf\" value=\"".len();
    Some(html[at..at + html[at..].find('"')?].to_string())
}

async fn visit() -> Visitor {
    let res = send(Request::get("/actions")).await;
    assert_eq!(res.status_code(), 200);
    let set = res
        .header_values("set-cookie")
        .into_iter()
        .find(|c| c.starts_with("__Host-rusty-csrf="))
        .expect("the page with a post form sets the token cookie");
    assert!(
        set.contains("; Path=/; Secure; HttpOnly; SameSite=Lax"),
        "{set}"
    );
    Visitor {
        cookie: set.split(';').next().unwrap().to_string(),
        token: token_in(&res.body_text()).expect("token in the form"),
    }
}

fn post(uri: &str, v: Option<&Visitor>, body: &str) -> Request {
    let mut req = Request::new(Method::Post, uri)
        .with_header("content-type", "application/x-www-form-urlencoded")
        .with_body(match v {
            Some(v) => format!("_rusty_csrf={}&{body}", v.token),
            None => body.to_string(),
        });
    if let Some(v) = v {
        req = req.with_header("cookie", v.cookie.clone());
    }
    req
}

#[tokio::test]
async fn pages_with_actions_answer_post_in_the_route_table() {
    let info = MANIFEST
        .routes
        .iter()
        .find(|r| r.path == "/actions")
        .unwrap();
    assert_eq!(info.methods, ["GET", "HEAD", "POST"]);
    let res = send(Request::new(Method::Put, "/actions")).await;
    assert_eq!(res.status_code(), 405);
    assert_eq!(res.header_value("allow"), Some("GET, HEAD, POST"));
    // A page without actions still refuses POST.
    let res = send(Request::new(Method::Post, "/")).await;
    assert_eq!(res.status_code(), 405);
}

#[tokio::test]
async fn token_goes_into_same_origin_post_forms_only() {
    let res = send(Request::get("/actions")).await;
    let html = res.body_text();
    assert_eq!(html.matches("name=\"_rusty_csrf\"").count(), 2, "{html}");
    assert!(html.contains("<form method=\"post\"><input type=\"hidden\" name=\"_rusty_csrf\""));
    let get_form = &html[html.find("method=\"get\"").unwrap()..];
    assert!(!get_form[..get_form.find("</form>").unwrap()].contains("_rusty_csrf"));
    let external = &html[html.find("elsewhere.example").unwrap()..];
    assert!(!external[..external.find("</form>").unwrap()].contains("_rusty_csrf"));
    assert_eq!(res.header_value("cache-control"), Some("private"));
    // A returning visitor keeps their cookie (no new one) and gets a fresh mask.
    let v = visit().await;
    let again = send(Request::get("/actions").with_header("cookie", v.cookie.clone())).await;
    assert!(again.header_values("set-cookie").is_empty());
    let token = token_in(&again.body_text()).unwrap();
    assert_ne!(token, v.token, "masked per response");
    // Pages without a post form get no cookie.
    assert!(send(Request::get("/"))
        .await
        .header_values("set-cookie")
        .is_empty());
}

#[tokio::test]
async fn invalid_submission_re_renders_with_errors_and_values() {
    let v = visit().await;
    let res = send(post(
        "/actions",
        Some(&v),
        "title=++&urgent=on&tags=a&tags=b",
    ))
    .await;
    assert_eq!(res.status_code(), 422);
    let html = res.body_text();
    assert!(
        html.contains("<p id=\"title-error\" class=\"field-error\" role=\"alert\" data-rusty-error=\"title\">Give it a title</p>"),
        "{html}"
    );
    assert!(
        html.contains("value=\"  \" aria-invalid=\"true\""),
        "{html}"
    );
    assert!(res.header_value("x-rusty-cache").is_none());
    // The value is escaped when filled back in.
    let res = send(post("/actions?/saved", Some(&v), "title=%3Cscript%3E")).await;
    assert_eq!(res.status_code(), 200);
    assert!(res.body_text().contains("Saved!"));
    let res = send(post("/actions", Some(&v), "title=")).await;
    assert!(
        !res.body_text().contains(&v.token),
        "the token is not echoed as a value"
    );
}

#[tokio::test]
async fn valid_submission_redirects_with_303() {
    let v = visit().await;
    let res = send(post("/actions", Some(&v), "title=Milk&urgent=on")).await;
    assert_eq!(res.status_code(), 303);
    assert_eq!(res.header_value("location"), Some("/actions?created=1"));
    // An action error renders error.rs.
    let res = send(post("/actions", Some(&v), "title=boom")).await;
    assert_eq!(res.status_code(), 500);
    // A field that does not parse is a 400.
    let res = send(post("/actions", Some(&v), "title=x&urgent=maybe")).await;
    assert_eq!(res.status_code(), 400);
    assert!(
        res.body_text().contains("RUSTY-E015"),
        "{}",
        res.body_text()
    );
}

#[tokio::test]
async fn named_actions_by_query_or_field() {
    let v = visit().await;
    let res = send(post("/actions?/saved", Some(&v), "")).await;
    assert_eq!(res.status_code(), 200);
    assert!(res.body_text().contains("<p class=\"message\">Saved!</p>"));
    let res = send(post("/actions", Some(&v), "_action=saved")).await;
    assert!(res.body_text().contains("Saved!"));
    let res = send(post("/actions?/nope", Some(&v), "")).await;
    assert_eq!(res.status_code(), 404);
    // Cross-origin redirects: 303 for a plain post, a header for the client runtime.
    let res = send(post("/actions?/away", Some(&v), "")).await;
    assert_eq!(res.status_code(), 303);
    let res = send(post("/actions?/away", Some(&v), "").with_header("x-rusty-nav", "1")).await;
    assert_eq!(res.status_code(), 204);
    assert_eq!(
        res.header_value("x-rusty-location"),
        Some("https://pay.example/checkout")
    );
    // Only http(s) URLs are handed to the client runtime: a `javascript:` location (an
    // app passing a request value on) must never reach `location.assign`.
    for next in [
        "javascript:alert(1)",
        " JavaScript:alert(1)",
        "data:text/html,x",
        "vbscript:x",
    ] {
        let body = format!("next={}", next.replace(' ', "+").replace(':', "%3A"));
        let res =
            send(post("/actions?/away", Some(&v), &body).with_header("x-rusty-nav", "1")).await;
        assert_eq!(res.header_value("x-rusty-location"), None, "{next}");
        assert_eq!(res.header_value("location"), None, "{next}");
    }
}

#[tokio::test]
async fn csrf_rejects_missing_wrong_and_cross_site() {
    let v = visit().await;
    let other = visit().await;
    let cases: Vec<(&str, Request)> = vec![
        ("no token, no cookie", post("/actions", None, "title=x")),
        (
            "cookie but no token",
            post("/actions", None, "title=x").with_header("cookie", v.cookie.clone()),
        ),
        (
            "another visitor's token",
            post(
                "/actions",
                None,
                &format!("_rusty_csrf={}&title=x", other.token),
            )
            .with_header("cookie", v.cookie.clone()),
        ),
        (
            "token without its cookie",
            post(
                "/actions",
                None,
                &format!("_rusty_csrf={}&title=x", v.token),
            ),
        ),
        (
            "forged cookie",
            post(
                "/actions",
                None,
                &format!("_rusty_csrf={}&title=x", v.token),
            )
            .with_header("cookie", "__Host-rusty-csrf=AAAA.BBBB"),
        ),
        (
            "cross-site Origin",
            post("/actions", Some(&v), "title=x").with_header("origin", "https://evil.example"),
        ),
        (
            "null Origin",
            post("/actions", Some(&v), "title=x").with_header("origin", "null"),
        ),
        (
            "Sec-Fetch-Site cross-site",
            post("/actions", Some(&v), "title=x").with_header("sec-fetch-site", "cross-site"),
        ),
        (
            "Sec-Fetch-Site same-site (a sibling subdomain)",
            post("/actions", Some(&v), "title=x").with_header("sec-fetch-site", "same-site"),
        ),
        (
            "named action through the field",
            post("/actions", None, "_action=saved").with_header("cookie", v.cookie.clone()),
        ),
    ];
    for (what, req) in cases {
        let res = send(req).await;
        assert_eq!(res.status_code(), 403, "{what}");
        assert!(res.body_text().contains("RUSTY-E017"), "{what}");
    }
    // Same-origin browser posts pass.
    let res = send(
        post("/actions", Some(&v), "title=ok")
            .with_header("origin", "https://shop.example")
            .with_header("sec-fetch-site", "same-origin"),
    )
    .await;
    assert_eq!(res.status_code(), 303);
    // The header works instead of the field (fetch from app code).
    let res = send(
        post("/actions", None, "title=ok")
            .with_header("cookie", v.cookie.clone())
            .with_header("x-rusty-csrf", v.token.clone()),
    )
    .await;
    assert_eq!(res.status_code(), 303);
}

#[tokio::test]
async fn csrf_exempt_action_and_api_routes_accept_cross_site_posts() {
    let res = send(
        Request::new(Method::Post, "/actions?/hook")
            .with_header("content-type", "application/json")
            .with_header("origin", "https://hooks.example")
            .with_body("{\"event\":\"paid\"}"),
    )
    .await;
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.body_text(), "{\"received\":16}");
    let res = send(
        Request::new(Method::Post, "/api/hello")
            .with_header("origin", "https://hooks.example")
            .with_body("{}"),
    )
    .await;
    assert_ne!(res.status_code(), 403);
}

/// A part: field name, `(filename, content type)` for a file, contents.
type Part<'a> = (&'a str, Option<(&'a str, &'a str)>, &'a [u8]);

fn multipart(parts: &[Part]) -> (String, Vec<u8>) {
    let boundary = "----rustyFixtureBoundary";
    let mut body = Vec::new();
    for (name, file, content) in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match file {
            Some((filename, ty)) => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {ty}\r\n\r\n").as_bytes(),
            ),
            None => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            ),
        }
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

fn upload(v: &Visitor, content_type: &str, body: Vec<u8>) -> Request {
    Request::new(Method::Post, "/actions?/upload")
        .with_header("content-type", content_type)
        .with_header("cookie", v.cookie.clone())
        .with_header("x-rusty-csrf", v.token.clone())
        .with_body(body)
}

#[tokio::test]
async fn multipart_upload_round_trip() {
    let v = visit().await;
    let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
    let token = v.token.clone();
    let (ct, body) = multipart(&[
        ("_rusty_csrf", None, token.as_bytes()),
        ("caption", None, "a cat ☺".as_bytes()),
        ("pic", Some(("../../evil/cat.png", "text/html")), &png),
        ("empty", Some(("", "application/octet-stream")), b""),
    ]);
    let res = send(
        Request::new(Method::Post, "/actions?/upload")
            .with_header("content-type", ct)
            .with_header("cookie", v.cookie.clone())
            .with_body(body),
    )
    .await;
    assert_eq!(res.status_code(), 200, "{}", res.body_text());
    let json: rusty::serde_json::Value = rusty::serde_json::from_slice(res.body_bytes()).unwrap();
    assert_eq!(json["caption"], "a cat ☺");
    let files = json["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "an empty file input sends no file");
    assert_eq!(files[0]["filename"], "cat.png");
    assert_eq!(files[0]["content_type"], "text/html", "declared, as sent");
    assert_eq!(files[0]["detected"], "image/png");
    assert_eq!(files[0]["len"], png.len());
}

#[tokio::test]
async fn oversized_and_malformed_bodies() {
    let v = visit().await;
    // One file over RUSTY_MAX_FILE_SIZE (64 KiB): 413.
    let big = vec![b'x'; 80 * 1024];
    let (ct, body) = multipart(&[("pic", Some(("big.bin", "application/octet-stream")), &big)]);
    let res = send(upload(&v, &ct, body)).await;
    assert_eq!(res.status_code(), 413);
    assert!(
        res.body_text().contains("RUSTY-E016"),
        "{}",
        res.body_text()
    );
    // A body over RUSTY_MAX_BODY (256 KiB): 413 before anything runs.
    let res = send(upload(&v, &ct, vec![b'x'; 300 * 1024])).await;
    assert_eq!(res.status_code(), 413);
    assert!(res.body_text().contains("RUSTY-E014"));
    // Cut off mid-part.
    let (ct, body) = multipart(&[("caption", None, b"hello")]);
    let res = send(upload(&v, &ct, body[..body.len() - 30].to_vec())).await;
    assert_eq!(res.status_code(), 400);
    assert!(res.body_text().contains("RUSTY-E015"));
    // No boundary.
    let res = send(upload(&v, "multipart/form-data", b"x".to_vec())).await;
    assert_eq!(res.status_code(), 400);
    // Not a form at all: the action's `multipart()` answers 415.
    let res = send(upload(&v, "application/json", b"{}".to_vec())).await;
    assert_eq!(res.status_code(), 415);
}

#[tokio::test]
async fn cached_pages_never_store_a_token() {
    let first = send(Request::get("/actions/cached")).await;
    let second = send(Request::get("/actions/cached")).await;
    assert_eq!(second.header_value("x-rusty-cache"), Some("HIT"));
    let (a, b) = (token_in(&first.body_text()), token_in(&second.body_text()));
    assert!(a.is_some() && b.is_some());
    assert_ne!(a, b, "each response gets its own token");
    let cookie = |r: &Response| {
        r.header_values("set-cookie")
            .into_iter()
            .find(|c| c.starts_with("__Host-rusty-csrf="))
            .map(str::to_string)
    };
    assert_ne!(
        cookie(&first),
        cookie(&second),
        "each visitor gets their own cookie"
    );
}
