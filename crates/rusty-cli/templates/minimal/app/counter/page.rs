//! An example island: the counter from src/islands.rs. This page loads the islands WASM;
//! pages without islands (like the welcome page) load no WASM, only the small navigation script.

use crate::islands::Counter;
use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <main class="mx-auto flex min-h-screen max-w-2xl flex-col justify-center gap-8 px-6 py-24">
            <a href="/" class="font-mono text-sm text-muted hover:text-accent">"← back"</a>
            <h1 class="text-4xl font-semibold tracking-tight">"Islands"</h1>
            <p class="text-muted">
                "This page is HTML rendered on the server. The counter below is an "
                <code class="font-mono text-paper">"#[island]"</code>
                ": the same Rust code, compiled to WebAssembly, hydrates it in the browser."
            </p>
            <Counter start=0 />
            <p class="font-mono text-xs text-faint">"src/islands.rs · app/counter/page.rs"</p>
        </main>
    }
}
