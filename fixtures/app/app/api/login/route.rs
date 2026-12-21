//! `POST` logs in as admin (sets the session flag app/middleware.rs checks); `DELETE` logs out.
use rusty::prelude::*;

pub async fn POST(req: Request) -> Result<Response> {
    let session = req.session().await?;
    session.regenerate_id()?;
    session.insert("admin", &true)?;
    Ok(Response::new(204))
}

pub async fn DELETE(req: Request) -> Result<Response> {
    req.session().await?.clear()?;
    Ok(Response::new(204))
}
