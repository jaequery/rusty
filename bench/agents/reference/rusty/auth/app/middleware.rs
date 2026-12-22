use rusty::prelude::*;

pub const MATCHER: &[&str] = &["/dashboard"];

pub async fn middleware(req: &Request) -> Result<Next> {
    let session = req.session().await?;
    Ok(match session.get::<String>("email") {
        Some(_) => Next::Continue,
        None => Next::Redirect("/login".into()),
    })
}
