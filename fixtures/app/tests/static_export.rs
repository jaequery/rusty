//! Static generation: `generate_static_params` (sync and async), build-time prerendering
//! into the page cache, and the static export's file tree and refusals. Its own binary: it
//! fills the process-wide page cache.

use rusty::export::{self, Content, Options};
use rusty::{Request, Response};
use rusty_fixture_app::{app, MANIFEST};

async fn get(path: &str) -> Response {
    app().handle(Request::get(path)).await
}

fn body(content: &Content) -> String {
    match content {
        Content::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        Content::Copy(p) => std::fs::read_to_string(p).unwrap(),
    }
}

#[test]
fn routes_record_static_params() {
    let route = |path: &str| MANIFEST.routes.iter().find(|r| r.path == path).unwrap();
    assert!(route("/static/:slug").static_params);
    assert!(route("/static/async/*rest").static_params);
    assert!(!route("/blog/:slug").static_params);
    let json = rusty::serde_json::to_value(route("/static/:slug")).unwrap();
    assert_eq!(json["static_params"], true);
    // Optional: absent where there is none, so the shape is otherwise unchanged.
    let json = rusty::serde_json::to_value(route("/blog/:slug")).unwrap();
    assert!(json.get("static_params").is_none());
}

#[tokio::test]
async fn listed_params_make_a_page_static() {
    // Sync: cached until revalidated, without REVALIDATE or DYNAMIC in page.rs.
    let first = get("/static/two%20words").await;
    assert_eq!(first.status_code(), 200);
    assert!(first.body_text().contains("Static two words"));
    let again = get("/static/two%20words").await;
    assert_eq!(again.header_value("x-rusty-cache"), Some("HIT"));
    assert_eq!(again.body_text(), first.body_text());
    // Async and fallible, on a catch-all.
    let res = get("/static/async/guides/intro").await;
    assert_eq!(res.status_code(), 200);
    assert!(res.body_text().contains("Async guides/intro"));
}

#[tokio::test]
async fn prerender_stores_pages_so_first_requests_hit() {
    let done = export::prerender(&app()).await;
    assert!(done.problems.is_empty(), "{:?}", done.problems);
    for url in [
        "/static/one",
        "/static/two%20words",
        "/static/async/guides/intro",
        "/static/async/faq",
        "/cache/static",
        "/fr/static/one",
    ] {
        assert!(
            done.stored.iter().any(|s| s == url),
            "{url} not in {:?}",
            done.stored
        );
    }
    let skipped = |path: &str| {
        done.skipped
            .iter()
            .find(|s| s.path == path)
            .unwrap_or_else(|| panic!("{path} not in {:?}", done.skipped))
            .reason
            .clone()
    };
    assert!(skipped("/cache/dynamic").contains("ForceDynamic"));
    assert!(skipped("/cache/personal").contains("cookie"));
    assert!(skipped("/").contains("rendered per request"));

    for url in ["/static/one", "/static/async/faq", "/cache/static"] {
        let res = get(url).await;
        assert_eq!(res.header_value("x-rusty-cache"), Some("HIT"), "{url}");
    }
    let md = app()
        .handle(Request::get("/static/one").with_header("accept", "text/markdown"))
        .await;
    assert_eq!(md.header_value("x-rusty-cache"), Some("HIT"));
    assert!(md.body_text().contains("# Static one"));
}

#[tokio::test]
async fn export_renders_the_file_tree() {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut opts = Options::new(root);
    opts.host = "example.com".into();
    let site = export::render(&app(), &opts).await;

    let file = |path: &str| {
        site.file(path)
            .unwrap_or_else(|| panic!("no {path} in {:?}", paths(&site)))
    };
    // Pages and their Markdown twins; params from both kinds of generate_static_params.
    assert!(body(&file("index.html").content).contains("<!DOCTYPE html>"));
    assert!(body(&file("index.md").content).contains('#'));
    assert!(body(&file("static/one.html").content).contains("Static one"));
    assert!(body(&file("static/two words.html").content).contains("Static two words"));
    assert!(body(&file("static/async/guides/intro.html").content).contains("Async guides/intro"));
    assert!(body(&file("static/async/faq.md").content).contains("Async faq"));
    assert!(site.pages.iter().any(|p| p == "/static/two%20words"));
    // Every page in every locale (`fr` under `fr/`; API routes once).
    assert!(body(&file("intl.html").content).contains("<h1>Hello</h1>"));
    assert!(body(&file("fr/intl.html").content).contains("<h1>Bonjour</h1>"));
    assert!(body(&file("fr/static/one.html").content).contains("lang=\"fr\""));
    assert!(body(&file("fr.html").content).contains("<html lang=\"fr\">"));
    assert!(body(&file("fr/llms.txt").content).contains("(/fr/intl)"));
    assert!(site.file("fr/api/feed.json").is_none());
    // A GET-only API route, as its body.
    assert!(body(&file("api/feed.json").content).contains("two words"));
    // 404, framework files, public/.
    let not_found = body(&file("404.html").content);
    assert!(not_found.contains("<!DOCTYPE html>"));
    assert!(file("llms.txt").path == "llms.txt");
    assert!(body(&file("_rusty/nav.js").content).contains("rusty"));
    assert!(matches!(file("robots.txt").content, Content::Copy(_)));
    // Open Graph images: a static folder's, and one per param set of a dynamic page.
    for path in [
        "images/opengraph-image",
        "static/one/opengraph-image",
        "static/two words/opengraph-image",
    ] {
        match &file(path).content {
            Content::Bytes(b) => assert!(b.starts_with(b"\x89PNG"), "{path}"),
            Content::Copy(_) => panic!("{path} is not rendered"),
        }
    }
    // No form token is ever written into a file.
    for f in &site.files {
        if let Content::Bytes(b) = &f.content {
            assert!(
                !String::from_utf8_lossy(b).contains("_rusty_csrf"),
                "{}",
                f.path
            );
        }
    }

    // Everything a file server cannot answer is listed, with why.
    let problem = |path: &str| {
        site.problems
            .iter()
            .find(|p| p.path == path)
            .unwrap_or_else(|| panic!("{path} not in {:#?}", site.problems))
    };
    let p = problem("/blog/:slug");
    assert_eq!(p.code, "RUSTY-E121");
    assert_eq!(p.file, "app/blog/[slug]/page.rs");
    assert!(p.reason.contains("generate_static_params"));
    assert!(problem("/actions").reason.contains("Server Actions"));
    assert!(problem("/cache/dynamic").reason.contains("ForceDynamic"));
    assert!(problem("/api/posts/:id").reason.contains("API route"));
    assert!(problem("/api/cache").reason.contains("POST"));
    assert!(problem("/cookies").reason.contains("cookie"));
    // Middleware that reads the request (a session gate).
    let admin = problem("/admin");
    assert!(
        admin.reason.starts_with("app/middleware.rs"),
        "{}",
        admin.reason
    );
    // A page that does not answer 200.
    assert_eq!(problem("/broken").code, "RUSTY-E123");
    // Pages whose middleware only sets a header are fine.
    assert!(site.file("mw/page.html").is_some());

    // Folders per page with --trailing-slash.
    opts.trailing_slash = true;
    let site = export::render(&app(), &opts).await;
    assert!(site.file("static/one/index.html").is_some());
    assert!(site.file("static/one/index.md").is_some());
    assert!(site.file("index.html").is_some());
    assert!(site.file("fr/index.html").is_some());
    assert!(site.file("fr/static/one/index.html").is_some());
}

#[tokio::test]
async fn export_writes_nothing_when_a_route_cannot_be_static() {
    let out = std::env::temp_dir().join(format!("rusty-export-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let problems = export::export(&app(), &Options::new(env!("CARGO_MANIFEST_DIR")), &out)
        .await
        .unwrap_err();
    assert!(problems.iter().any(|p| p.code == "RUSTY-E121"));
    assert!(!out.exists());
}

#[tokio::test]
async fn export_reports_a_public_file_that_collides_with_a_page() {
    // A project root whose public/ holds files at the paths the export writes pages to.
    let root = std::env::temp_dir().join(format!("rusty-export-collide-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for file in ["static/one.html", "static/one/index.html", "robots.txt"] {
        let path = root.join("public").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "from public/").unwrap();
    }
    let mut opts = Options::new(&root);
    for trailing_slash in [false, true] {
        opts.trailing_slash = trailing_slash;
        let dest = if trailing_slash {
            "static/one/index.html"
        } else {
            "static/one.html"
        };
        let site = export::render(&app(), &opts).await;
        let collisions: Vec<_> = site
            .problems
            .iter()
            .filter(|p| p.code == "RUSTY-E125")
            .collect();
        assert_eq!(collisions.len(), 1, "{collisions:#?}");
        let p = collisions[0];
        assert_eq!(p.path, dest);
        assert_eq!(p.file, "app/static/[slug]/page.rs");
        assert!(p.reason.contains("/static/one"), "{}", p.reason);
        assert!(p.reason.contains(&format!("public/{dest}")), "{}", p.reason);
        // The rendered page is kept, not silently replaced.
        assert!(body(&site.file(dest).unwrap().content).contains("Static one"));
        // A public/ file that collides with no route is still copied.
        assert_eq!(
            body(&site.file("robots.txt").unwrap().content),
            "from public/"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

fn paths(site: &export::Site) -> Vec<&str> {
    site.files.iter().map(|f| f.path.as_str()).collect()
}
