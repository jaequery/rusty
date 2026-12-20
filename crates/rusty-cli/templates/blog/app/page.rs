//! The blog index at `/`: every post in content/posts/, newest first.

use crate::components::{Button, Card, CardGrid, CtaBand, GhostButton, Hero};
use rusty::prelude::*;

pub fn page() -> View {
    let posts = crate::posts::all();
    let count = format!("{} posts", posts.len());
    view! {
        <main>
            <Hero eyebrow={count} title="Notes from the workshop." lead="A blog written in Markdown and served by Rust. Every file in content/posts/ is a post.">
                if let Some(latest) = posts.first() {
                    <Button href={latest.href()} label="Read the latest" />
                }
                <GhostButton href="/llms.txt" label="llms.txt" />
            </Hero>
            <CardGrid>
                for post in posts.iter() {
                    <Card eyebrow={post.date.clone()} title={post.title.clone()} href={post.href()}>
                        <p>{&post.description}</p>
                    </Card>
                }
            </CardGrid>
            <CtaBand title="Write the next one." body="Add content/posts/my-post.md with a title, date and description in its front matter. It appears here on save.">
                <GhostButton href="/AGENTS.md#templates" label="How posts work" />
            </CtaBand>
        </main>
    }
}
