use crate::components::{Footer, Link, Nav};
use rusty::prelude::*;

/// `<head>` defaults for every page. A page's `metadata()` overrides them; a
/// title it sets becomes "Title · {{name}}" through the template.
pub fn metadata() -> Metadata {
    Metadata::new()
        .title("{{name}}")
        .title_template("%s · {{name}}")
        .description("A Rusty app with a SQLite API")
}

/// The root layout: wraps every page in the site header and footer.
pub fn layout(children: View) -> View {
    let links = vec![
        Link::new("Items", "/"),
        Link::new("API", "/api/items"),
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
                <Nav brand="{{name}}" links={links.clone()} />
                {children}
                <Footer brand="{{name}}" links={links} note="SQLite natively, Cloudflare D1 on Workers. Schema in migrations/." />
            </body>
        </html>
    }
}
