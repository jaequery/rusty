use crate::islands::Products;
use rusty::prelude::*;

/// Signed-in visitors only: app/middleware.rs redirects everyone else.
pub async fn page(req: &Request) -> Result<View> {
    let email = req
        .session()
        .await?
        .get::<String>("email")
        .unwrap_or_default();
    Ok(view! {
        <main>
            <p>"Signed in as " {email}</p>
            <form method="post" action="?/sign_out"><button>"Sign out"</button></form>
            <Products />
        </main>
    })
}

#[action]
pub async fn sign_out(req: &Request) -> Result<ActionResult> {
    req.session().await?.clear();
    Ok(ActionResult::redirect("/login"))
}
