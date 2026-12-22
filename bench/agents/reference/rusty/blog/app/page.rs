use crate::routes;
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata {
        absolute_title: Some("Field Notes".into()),
        description: Some("Short notes from outdoors and indoors.".into()),
        ..Default::default()
    }
}

pub fn page() -> Result<View> {
    let posts = crate::posts::all()?;
    Ok(view! {
        <main>
            <h1>"Field Notes"</h1>
            for post in posts.iter() {
                <article>
                    <h2><a href={routes::blog::slug(&post.slug)}>{&post.title}</a></h2>
                    <time>{&post.date}</time>
                    <p>{&post.description}</p>
                </article>
            }
        </main>
    })
}
