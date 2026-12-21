//! One post at `/blog/<slug>`, from content/posts/<slug>.md. Unknown slugs are 404.

use rusty::prelude::*;

/// Every post's slug: `rusty build` prerenders these pages and `rusty build --static` writes
/// them as files. A slug that is not listed still renders on request (or 404s).
pub fn generate_static_params() -> Vec<Params> {
    crate::posts::all()
        .into_iter()
        .map(|post| Params::from([("slug", post.slug)]))
        .collect()
}

/// Title, description and link-preview tags from the post's front matter.
pub fn metadata(req: &Request) -> Metadata {
    let Some(post) = crate::posts::find(req.param("slug").unwrap_or_default()) else {
        return Metadata::new();
    };
    Metadata {
        title: Some(post.title.clone()),
        description: Some(post.description.clone()),
        open_graph: Some(OpenGraph {
            kind: Some("article".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn page(req: &Request) -> Result<View> {
    let post =
        crate::posts::find(req.param("slug").unwrap_or_default()).ok_or_else(Error::not_found)?;
    // The body is rendered from a file in this repository; crate::markdown escapes
    // all text, so raw() here only passes through the tags it generated.
    let body = post.html();
    Ok(view! {
        <main class="mx-auto max-w-[720px] px-6 pt-10 pb-20">
            <a href={href!("/")} class="font-mono text-[11px] tracking-[0.14em] text-muted uppercase hover:text-accent">"← All posts"</a>
            <p class="mt-10 font-mono text-[11px] tracking-[0.14em] text-faint uppercase">{&post.date}</p>
            <h1 class="mt-4 text-[clamp(2.25rem,5vw,3.25rem)] leading-[1] tracking-[-0.02em] uppercase">{&post.title}</h1>
            <p class="mt-6 text-lg leading-relaxed text-muted">{&post.description}</p>
            <article class="mt-10 border-t border-line pt-4">{raw(body)}</article>
        </main>
    })
}
