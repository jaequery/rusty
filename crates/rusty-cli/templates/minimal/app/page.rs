//! The page at `/`. Replace it with your own: a page is a `pub fn page`
//! (or `pub async fn page(req: &Request)`) that returns `view! { ... }`.

use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <main class="mx-auto flex min-h-screen max-w-2xl flex-col items-center justify-center gap-6 px-6 py-24 text-center">
            <h1 class="text-5xl font-semibold tracking-tight text-paper desk:text-6xl">"Hello, world!"</h1>
            <p class="text-muted">
                "Edit "
                <code class="font-mono text-accent">"app/page.rs"</code>
                " and save — the page reloads."
            </p>
            <nav class="flex gap-6 font-mono text-sm text-faint">
                <a href="/counter" class="hover:text-accent">"/counter"</a>
                <a href="/chart" class="hover:text-accent">"/chart"</a>
                <a href="/images" class="hover:text-accent">"/images"</a>
                <a href="/AGENTS.md" class="hover:text-accent">"AGENTS.md"</a>
            </nav>
        </main>
    }
}
