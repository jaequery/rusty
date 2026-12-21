[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

[Docs index](/docs)

Start

- [Getting started](/docs/getting-started)

Core

- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)
- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)
- [Navigation](/docs/navigation)
- [Islands](/docs/islands)
- [JS islands and npm](/docs/js-islands)

Build

- [Images](/docs/images)
- [Styling with Tailwind](/docs/styling)
- [Database](/docs/database)
- [Testing](/docs/testing)
- [Static generation](/docs/static-export)
- [Deploying](/docs/deploying)

Agents

- [Agent tooling](/docs/agent-tooling)
- [Error index](/docs/error-index)

Project

- [Benchmarks](/docs/benchmarks)

Docs · Build

# Testing

Rusty ships its own test kit. `rusty::test` sends requests to your app in process: no server, no port, no browser. Each request goes through the real routes, layouts, middleware, Server Actions and page cache, and takes microseconds. Every template comes with an example test in `tests/app.rs`, and `rusty test` runs them all.

## Run the tests

```sh
rusty test                  # cargo test, failures as coded diagnostics
rusty test home_page        # only tests whose name contains `home_page`
rusty test --json           # one JSON event per line, for agents and CI
RUSTY_UPDATE_SNAPSHOTS=1 rusty test   # accept changed snapshots
```

Arguments go to `cargo test`, so `rusty test --test app -- --nocapture` works too. A compile error is reported like in `rusty dev` (`RUSTY-E070` with the file and line). A failed test becomes `RUSTY-E140`, or the code its message starts with: `RUSTY-E141` for a snapshot, `RUSTY-E142` for a response assertion. Each carries the file and line of the failing assertion.

## Set up

New projects are ready. In an older project, add the dev-dependencies to `Cargo.toml`:

```toml
[dev-dependencies]
rusty = { version = "0.1", features = ["test"] }
tokio = { version = "1", features = ["macros", "rt"] }
```

The kit doesn't need an async runtime of its own. `#[tokio::test]` is just the easiest way to `.await` in a test.

## Requests

```rust
// tests/app.rs
use rusty::test;
use my_app::app;

#[tokio::test]
async fn post_page_renders() {
    let app = test::app(app());
    let res = app.get("/blog/hello-world").await;
    res.assert_status(200)
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_contains("Hello, world");
    assert_eq!(res.select("main h1").text(), "Hello, world");
}
```

`test::app(app())` wraps the generated `app()` in a client. `get`, `post`, `put`, `patch`, `delete`, `head` and `request(method, uri)` return a request you can refine before you `.await` it:

| Method | What it does |
| --- | --- |
| `.json(&value)` | a JSON body (`content-type: application/json`) |
| `.form(&[("title", "x")])` | an urlencoded form, as a browser posts it |
| `.body(bytes)` | a raw body |
| `.header(name, value)` | adds a header |
| `.cookie(name, value)` | sends a cookie with this request only |
| `.follow_redirects()` | follows `3xx` to this site (up to 10); `303` continues as `GET` |
| `.without_csrf()` | leaves out the CSRF token, to test that a forged post is refused |

Streamed pages (`<Suspense>`) are collected in full, so a test sees the whole document.

## Cookies, sessions and forms

The client keeps a cookie jar. `Set-Cookie` headers from one response are sent with the next request, so a session or a login survives across requests, as it would in a browser. `app.cookie(name)`, `app.set_cookie(name, value)` and `app.clear_cookies()` read and change the jar. Clones of a client share the jar. A new `test::app(..)` is a new visitor.

`POST`, `PUT`, `PATCH` and `DELETE` requests carry a valid CSRF token: a form gets the `_rusty_csrf` field its page would render, and other bodies get the `x-rusty-csrf` header. That makes Server Actions testable without loading the page first:

```rust
#[tokio::test]
async fn the_form_validates() {
    let app = test::app(app());
    let res = app.post("/").form(&[("title", "  ")]).await;
    res.assert_status(422);
    assert_eq!(res.select("[data-rusty-error=title]").text(), "Give the item a title.");

    app.post("/").form(&[("title", "Ship it")]).await.assert_redirect("/");
    app.post("/").form(&[("title", "forged")]).without_csrf().await.assert_status(403);
}
```

If the process has no `RUSTY_SECRET`, `test::app` sets a fixed test secret so signed cookies, sessions and tokens work. Requests carry `Host: localhost` by default. Use `test::app(app()).host("shop.example")` to get production cookie names (`__Host-rusty-csrf`).

## Assertions and selectors

`TestResponse` derefs to `Response` (`status_code`, `header_value`, `body_text`, ...) and adds:

| Method | What it does |
| --- | --- |
| `assert_status(200)` | the status, or a failure showing the page's text |
| `assert_header(name, value)` | one of the header's values |
| `assert_contains(text)` / `assert_not_contains(text)` | the body; a failure shows where it comes closest |
| `assert_redirect(location)` | a `3xx` with that `Location` |
| `json::<T>()` | the body as JSON |
| `markdown()` | the page as Markdown, the same as `Accept: text/markdown` |
| `select(css)` | the matching elements |
| `redirects()` | the redirects `.follow_redirects()` followed |

The assertions return `&Self`, so you can chain them. `select` supports tags, `*`, `#id`, `.class`, `[attr]`, `[attr=value]` (also `~=`, `^=`, `$=`, `*=`), `:first-child`, `:last-child`, descendant ``, child `>`, sibling `+` and `~`, and lists `a, b`. Anything else fails with `RUSTY-E143`. A selection has `text()` (whitespace collapsed), `texts()`, `attr(name)`, `attrs(name)`, `html()`, `inner_html()`, `len()`, `exists()`, `assert_count(n)` and `assert_text(expected)`. If nothing matches, `text()` fails with an outline of the page's elements.

## Snapshots

```rust
#[tokio::test]
async fn about_page() {
    let app = test::app(app());
    rusty::assert_snapshot!(app.get("/about").await);
}
```

The first run writes `tests/snapshots/app__about_page.snap.html`. Commit it. After that, each run compares against it, and a difference fails with `RUSTY-E141` and a line diff. Before comparing, the HTML is normalized: one tag per line, with CSRF tokens, hashed asset names under `/_rusty/`, the `nav.js` version, layout boundary hashes and the build id masked. Only real changes show up. `assert_snapshot!("name", value)` sets the file name yourself, and the value can be a response, a `View` or a string. Under `CI`, a missing snapshot fails instead of being written. Run `RUSTY_UPDATE_SNAPSHOTS=1 rusty test` to accept changes.

## A fresh database per test

With the `db` feature, `test::db()` gives the test its own in-memory SQLite database with `migrations/` applied. While it's alive, `rusty::db::db()` returns it on the test's thread, so your pages and handlers use it and tests never see each other's rows:

```rust
#[tokio::test]
async fn creates_an_item() {
    let db = test::db();
    let app = test::app(app());
    app.post("/api/items").json(&json!({ "title": "x" })).await.assert_status(201);
    let rows: Vec<Value> = db.query("SELECT title FROM items", params![]).await.unwrap();
    assert_eq!(rows.last().unwrap()["title"], "x");
}
```

`#[tokio::test]` runs each test on its own thread with a current-thread runtime, which is what the per-thread database needs. Work you `tokio::spawn` onto other threads uses the app's real database. `test::db_with_migrations(path)` applies migrations from another directory.

[← Previous

Database](/docs/database)
[Next →

Static generation](/docs/static-export)

On this page

- [Run the tests](#run-the-tests)
- [Set up](#set-up)
- [Requests](#requests)
- [Cookies, sessions and forms](#cookies-sessions-and-forms)
- [Assertions and selectors](#assertions-and-selectors)
- [Snapshots](#snapshots)
- [A fresh database per test](#a-fresh-database-per-test)

Agents: request this page with Accept: text/markdown.

[rusty](/)

A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app.

Docs

- [Getting started](/docs/getting-started)
- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)

Build and ship

- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)

For agents

- [/llms.txt](/llms.txt) every doc, as an index
- [/docs/agent-tooling](/docs/agent-tooling) AGENTS.md, routes.json, doctor
- [/docs/error-index](/docs/error-index) every RUSTY-* code

MIT or Apache-2.0 Rendered on the server · client navigation in 4 KB of JS
