//! Runs before the routes in `MATCHER` (see tests/middleware.rs): gates `/admin` on a
//! session flag, and exercises every `Next` under `/mw/*`.
use rusty::prelude::*;

/// `/_rusty/*rest` is listed to prove framework files are skipped anyway.
pub const MATCHER: &[&str] = &[
    "/admin",
    "/admin/*rest",
    "/mw/*rest",
    "/stream",
    "/api/posts/*rest",
    "/_rusty/*rest",
];

pub async fn middleware(req: &Request) -> Result<Next> {
    // Branch with `req.matches` (how the router sees the path), never by comparing
    // `req.path()`: `//admin` and `/%61dmin` reach the `/admin` route too.
    if req.matches("/admin") || req.matches("/admin/*rest") {
        let path = req.path();
        let session = req.session().await?;
        if session.get::<bool>("admin") != Some(true) {
            return Ok(Next::Redirect(format!("/login?next={path}")));
        }
        req.set_response_header("x-admin", "yes");
        return Ok(Next::Continue);
    }
    if req.matches("/api/posts/:id") {
        if req.query_param("deny").is_some() {
            return Err(Error::new(401, "sign in first"));
        }
        return Ok(Next::Continue);
    }
    let path = req.path().to_string();
    match path.as_str() {
        "/mw/teapot" => Ok(Next::Respond(
            Response::text("short and stout").status(418),
        )),
        "/mw/old" => Ok(Next::Redirect("/mw/page".into())),
        "/mw/renamed" => {
            req.set_response_header("x-middleware", "rewrote");
            Ok(Next::Rewrite("/mw/page?from=renamed".into()))
        }
        "/mw/post" => Ok(Next::Rewrite("/blog/from%20middleware".into())),
        "/mw/ab" => {
            let bucket = if req.cookie("bucket").as_deref() == Some("b") {
                "b"
            } else {
                "a"
            };
            Ok(Next::Rewrite(format!("/mw/variant/{bucket}")))
        }
        "/mw/escape" => Ok(Next::Rewrite("//evil.example/".into())),
        "/mw/badheader" => {
            req.set_response_header("x-bad", "a\r\nset-cookie: evil=1");
            req.set_response_header("set-cookie", "evil=1");
            Ok(Next::Continue)
        }
        "/mw/vary" => {
            req.set_response_header("vary", "Cookie");
            Ok(Next::Continue)
        }
        "/mw/forbidden" => Err(Error::new(403, "no entry")),
        "/mw/panic" => panic!("middleware panicked"),
        p if p.starts_with("/_rusty") => Ok(Next::Respond(Response::text("never").status(500))),
        _ => {
            req.set_response_header("x-middleware", "seen");
            if req.query_param("greet").is_some() {
                req.set_cookie(Cookie::new("mw-greeted", "1"));
            }
            Ok(Next::Continue)
        }
    }
}
