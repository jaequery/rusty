use crate::components::Card;
use crate::routes::blog::SlugParams;
use rusty::prelude::*;

async fn load(slug: &str) -> Option<String> {
    (slug != "missing").then(|| format!("Post {slug}"))
}

// Typed params: the generated struct instead of `req.param("slug")`.
pub async fn metadata(params: SlugParams) -> Result<Metadata> {
    let slug = params.slug;
    Ok(Metadata::new()
        .title(slug.clone())
        .canonical(format!("/blog/{slug}"))
        .open_graph(OpenGraph {
            title: Some(format!("Post {slug}")),
            kind: Some("article".into()),
            ..Default::default()
        }))
}

pub async fn page(req: &Request, params: SlugParams) -> Result<View> {
    let title = load(&params.slug).await.ok_or_else(Error::not_found)?;
    let _ = req;
    Ok(view! {
        <Card title={title}>
            <p class="slug">{&params.slug}</p>
        </Card>
    })
}
