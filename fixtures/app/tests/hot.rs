//! Hot-patched `view!` markup end to end: `rusty_build::view::diff` (what `rusty dev`
//! runs on an edited file) finds the template keys the macro compiled into this debug
//! build, `POST /_rusty/dev/templates` applies them, and the page renders the new text.
//! Its own test binary: it sets RUSTY_DEV and RUSTY_DEV_TOKEN for the process.

use rusty::{Method, Request, Response};
use rusty_fixture_app::app;

const TOKEN: &str = "hot-test-token";

fn setup() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_var("RUSTY_DEV", "1");
        std::env::set_var("RUSTY_DEV_TOKEN", TOKEN);
        std::env::remove_var("RUSTY_CACHE");
    });
}

async fn send(req: Request) -> Response {
    setup();
    app().handle(req).await
}

fn page_file() -> (std::path::PathBuf, String) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("app/page.rs");
    let path = std::fs::canonicalize(&path).unwrap();
    let src = std::fs::read_to_string(&path).unwrap();
    (path, src)
}

fn post(token: &str, body: serde_json::Value) -> Request {
    Request::new(Method::Post, "/_rusty/dev/templates")
        .with_header("x-rusty-dev-token", token)
        .with_header("content-type", "application/json")
        .with_body(body.to_string())
}

fn patch_body(patches: &[rusty_build::view::Patch]) -> serde_json::Value {
    let templates: Vec<_> = patches
        .iter()
        .map(|p| serde_json::json!({"key": p.key, "hash": p.hash, "statics": p.statics}))
        .collect();
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "templates": templates,
        "change": "Edited app/page.rs",
        "file": "app/page.rs",
        "ms": 3,
    })
}

#[tokio::test]
async fn hot_patch_rewrites_markup_of_the_running_app() {
    let (path, src) = page_file();
    let res = send(Request::get("/")).await;
    assert!(res.body_text().contains("<h1>Home</h1>"));

    // A text-only edit: one patch, keyed like the macro keyed it.
    let edited = src.replace("\"Home\"", "\"Hot <home>\"");
    assert_ne!(edited, src);
    let patches = rusty_build::view::diff(&path, &src, &edited).unwrap();
    assert_eq!(patches.len(), 1);

    // Without the token: refused, nothing applied.
    let res = send(post("wrong", patch_body(&patches))).await;
    assert_eq!(res.status_code(), 403);
    assert!(send(Request::get("/"))
        .await
        .body_text()
        .contains("<h1>Home</h1>"));

    // Another rusty version: refused.
    let mut other = patch_body(&patches);
    other["version"] = "0.0.0-other".into();
    assert_eq!(send(post(TOKEN, other)).await.status_code(), 409);

    let res = send(post(TOKEN, patch_body(&patches))).await;
    assert_eq!(res.status_code(), 200, "{}", res.body_text());
    assert!(res.body_text().contains("\"applied\":1"));
    let html = send(Request::get("/")).await.body_text();
    // Escaped by the same lowering as compiled markup; the dynamic list still renders.
    assert!(html.contains("<h1>Hot &lt;home&gt;</h1>"), "{html}");
    assert!(html.contains("<li>/</li>"), "{html}");
    let status = rusty::dev_status().unwrap();
    assert_eq!(status.last_change.as_deref(), Some("Edited app/page.rs"));

    // A patch made for other compiled markup (wrong hash) is never used.
    let mut stale = patches.clone();
    stale[0].hash ^= 1;
    stale[0].statics[0] = "<h1>stale".into();
    let res = send(post(TOKEN, patch_body(&stale))).await;
    assert_eq!(res.status_code(), 200);
    let html = send(Request::get("/")).await.body_text();
    assert!(html.contains("<h1>Home</h1>"), "{html}");
    assert!(!html.contains("stale"));
}

#[test]
fn code_edits_are_not_patchable() {
    let (path, src) = page_file();
    let code = src.replace("{route.path}", "{route.file}");
    assert!(rusty_build::view::diff(&path, &src, &code).is_err());
    let outside = src.replace("let routes", "let _unused = 1;\n    let routes");
    assert!(rusty_build::view::diff(&path, &src, &outside).is_err());
    let unchanged = src.replace("view! {", "view! {   ");
    assert_eq!(
        rusty_build::view::diff(&path, &src, &unchanged).unwrap(),
        vec![]
    );
}
