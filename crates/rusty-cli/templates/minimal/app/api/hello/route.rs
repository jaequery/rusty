use rusty::prelude::*;

/// GET /api/hello?name=you → {"hello":"you"}
pub async fn GET(req: Request) -> Response {
    let name = req.query_param("name").unwrap_or_else(|| "world".into());
    Response::json(&json!({ "hello": name }))
}
