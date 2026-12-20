use rusty::prelude::*;

/// The root layout: wraps every page.
pub fn layout(children: View) -> View {
    view! {
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <title>"{{name}} · rusty"</title>
                <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
                <link rel="preload" href="/fonts/inter-latin.woff2" as="font" type="font/woff2" crossorigin />
                <link rel="preload" href="/fonts/jetbrains-mono-latin.woff2" as="font" type="font/woff2" crossorigin />
                <link rel="stylesheet" href="/_rusty/globals.css" />
            </head>
            <body class="grain min-h-screen bg-ink font-sans text-paper antialiased">
                {children}
            </body>
        </html>
    }
}
