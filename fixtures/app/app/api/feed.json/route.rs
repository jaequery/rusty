//! A GET-only API route: `rusty build --static` writes its body to `api/feed.json`.
use rusty::prelude::*;

pub fn GET() -> Response {
    Response::json(&json!({ "items": ["one", "two words"] }))
}
