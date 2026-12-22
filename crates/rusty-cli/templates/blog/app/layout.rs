use crate::components::{Footer, Link, Nav};
use rusty::prelude::*;

/// `<head>` defaults for every page. A post's `metadata()` overrides them; a
/// title it sets becomes "Title · My blog" through the template.
pub fn metadata() -> Metadata {
    Metadata::new()
        .title("My blog")
        .title_template("%s · My blog")
        .description("A blog built with Rusty")
}

/// The root layout: wraps every page in the site header and footer.
pub fn layout(children: View) -> View {
    let links = vec![
        Link::new("Posts", "/"),
        Link::new("llms.txt", "/llms.txt"),
        Link::new("AGENTS.md", "/AGENTS.md"),
    ];
    view! {
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
                <link rel="preload" href="/fonts/inter-latin.woff2" as="font" type="font/woff2" crossorigin />
                <link rel="preload" href="/fonts/jetbrains-mono-latin.woff2" as="font" type="font/woff2" crossorigin />
                <link rel="stylesheet" href="/_rusty/globals.css" />
            </head>
            <body class="grain min-h-screen bg-ink font-sans text-paper antialiased">
                <Nav brand="My blog" links={links.clone()} />
                {children}
                <Footer brand="My blog" links={links} note="Posts live in content/posts/*.md. Built with Rusty." />
            </body>
        </html>
    }
}
