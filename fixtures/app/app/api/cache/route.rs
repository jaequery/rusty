//! On-demand revalidation: `POST /api/cache?tag=posts` or `?path=/cache/static`.
use rusty::prelude::*;

pub async fn POST(req: Request) -> Response {
    if let Some(tag) = req.query_param("tag") {
        rusty::cache::revalidate_tag(&tag).await;
    }
    if let Some(path) = req.query_param("path") {
        rusty::cache::revalidate_path(&path).await;
    }
    Response::json(&json!({ "revalidated": true }))
}
