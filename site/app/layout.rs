use crate::chrome::{Footer, Header};
use rusty::prelude::*;

/// `<head>` defaults for every page. A page's title becomes "Title · Rusty".
pub fn metadata() -> Metadata {
    Metadata::new()
        .title("Rusty · a Next.js-style web framework for Rust, built for agents")
        .title_template("%s · Rusty")
        .description("Rusty is a Next.js-style web framework written in Rust and built for AI coding agents: file-based routing, view! markup rendered on the server, streaming, Tailwind v4, and Cloudflare Workers.")
        .icon(Icon::new("/favicon.svg").mime("image/svg+xml"))
}

/// The root layout: the page frame, header and footer around every page.
pub async fn layout(req: &Request, children: View) -> View {
    let path = req.path().to_string();
    view! {
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <meta name="theme-color" content="#121211" />
                <link rel="preload" href="/fonts/inter-latin.woff2" as="font" type="font/woff2" crossorigin />
                <link rel="preload" href="/fonts/jetbrains-mono-latin.woff2" as="font" type="font/woff2" crossorigin />
                <link rel="stylesheet" href="/_rusty/globals.css" />
            </head>
            <body class="grain min-h-screen bg-ink font-sans text-paper antialiased">
                <div class="relative mx-auto max-w-[1280px] overflow-x-clip px-6 pt-12 desk:px-9 desk:pt-[56px]">
                    <Header path={path} />
                    {children}
                    <Footer />
                </div>
            </body>
        </html>
    }
}
