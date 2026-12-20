use crate::components::Card;
use rusty::prelude::*;

async fn load(slug: &str) -> Option<String> {
    (slug != "missing").then(|| format!("Post {slug}"))
}

pub async fn page(req: &Request) -> Result<View> {
    let slug = req.param("slug").unwrap_or_default();
    let title = load(slug).await.ok_or_else(Error::not_found)?;
    Ok(view! {
        <Card title={title}>
            <p class="slug">{slug}</p>
        </Card>
    })
}
