use crate::posts;
use rusty::prelude::*;

pub fn metadata(req: &Request) -> Result<Metadata> {
    let post = posts::find(req.param("slug").unwrap_or_default())?;
    Ok(Metadata {
        absolute_title: Some(format!("{} · Field Notes", post.title)),
        description: Some(post.description.clone()),
        open_graph: Some(OpenGraph {
            title: Some(post.title),
            description: Some(post.description),
            ..Default::default()
        }),
        ..Default::default()
    })
}

pub fn page(req: &Request) -> Result<View> {
    let post = posts::find(req.param("slug").unwrap_or_default())?;
    Ok(view! {
        <main>
            <h1>{post.title}</h1>
            <time>{post.date}</time>
            <article>{raw(posts::html(&post.body))}</article>
        </main>
    })
}
