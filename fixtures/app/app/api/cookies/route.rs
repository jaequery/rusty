//! Cookies from a handler: echoes what came in, sets several on the way out.
use rusty::prelude::*;

pub async fn GET(req: Request) -> Response {
    let body = json!({
        "cookies": req.cookies(),
        "first_dup": req.cookie("dup"),
        "signed": req.signed_cookie("__Host-signed"),
        "sealed": req.encrypted_cookie("__Host-sealed"),
    });
    req.set_cookie(Cookie::new("from-request", "r"));
    Response::json(&body)
        .set_cookie(Cookie::new("one", "1"))
        .set_cookie(Cookie::new("two", "2").same_site(SameSite::Strict))
        .set_cookie(Cookie::new("bad name", "dropped"))
        .delete_cookie("gone")
}

pub async fn POST(req: Request) -> Result<Response> {
    let value = req.query_param("value").unwrap_or_default();
    Ok(Response::new(204)
        .set_cookie(Cookie::new("__Host-signed", value.clone()).signed()?)
        .set_cookie(Cookie::new("__Host-sealed", value).encrypted()?))
}
