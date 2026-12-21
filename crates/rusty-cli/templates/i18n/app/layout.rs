use crate::components::{Footer, Link, Nav};
use crate::routes;
use rusty::prelude::*;

/// `<head>` defaults for every page. `<html lang>`, `hreflang` alternates and `og:locale`
/// are added by Rusty for each locale.
pub fn metadata() -> Metadata {
    Metadata::new()
        .title("{{name}}")
        .title_template("%s · {{name}}")
        .description("A Rusty app in English and French")
}

/// The root layout: the nav with a language switcher that keeps the current page.
pub fn layout(req: &Request, children: View) -> View {
    // The same page in the other language: `req.path()` has no locale prefix.
    let other = if req.locale() == "fr" { "en" } else { "fr" };
    let switch = Href::from_encoded(req.path()).locale(other);
    let links = vec![
        Link::new(t!("nav.home"), routes::home()),
        Link::new(t!("nav.about"), routes::about()),
        Link::new(t!("nav.language"), switch),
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
                <Footer brand="{{name}}" links={links} note="Messages live in messages/*.toml. Built with Rusty." />
            </body>
        </html>
    }
}
