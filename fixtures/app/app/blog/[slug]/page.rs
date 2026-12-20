use crate::components::Card;
use rusty::prelude::*;

async fn load(slug: &str) -> Option<String> {
    (slug != "missing").then(|| format!("Post {slug}"))
}

pub async fn metadata(req: &Request) -> Result<Metadata> {
    let slug = req.param("slug").unwrap_or_default();
    Ok(Metadata::new()
        .title(slug)
        .canonical(format!("/blog/{slug}"))
        .open_graph(OpenGraph {
            title: Some(format!("Post {slug}")),
            kind: Some("article".into()),
            ..Default::default()
        }))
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
