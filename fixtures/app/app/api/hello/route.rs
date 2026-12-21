use rusty::prelude::*;

pub async fn GET(req: Request) -> Response {
    let name = req.query_param("name").unwrap_or_else(|| "world".into());
    Response::json(&json!({ "hello": name }))
}

#[derive(serde::Deserialize)]
pub struct Greeting {
    name: String,
}

pub async fn POST(req: Request) -> Result<Json<rusty::serde_json::Value>> {
    let body: Greeting = req.json()?;
    Ok(Json(json!({ "created": body.name })))
}

/// Runs for `HEAD` instead of `GET`; the framework drops the body.
pub async fn HEAD() -> Response {
    Response::text("dropped for HEAD").header("x-handler", "explicit-head")
}
