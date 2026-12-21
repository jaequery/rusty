//! Example islands from src/islands.rs. This page loads the islands WASM; pages without
//! islands (like the welcome page) load no WASM, only the small navigation script.

use crate::islands::{Counter, Todos};
use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <main class="mx-auto flex min-h-screen max-w-2xl flex-col justify-center gap-8 px-6 py-24">
            <a href={href!("/")} class="font-mono text-sm text-muted hover:text-accent">"← back"</a>
            <h1 class="text-4xl font-semibold tracking-tight">"Islands"</h1>
            <p class="text-muted">
                "This page is HTML rendered on the server. The counter and the todo list below are "
                <code class="font-mono text-paper">"#[island]"</code>
                " components: the same Rust code, compiled to WebAssembly, hydrates them in the \
                 browser. They work like React components: state from "
                <code class="font-mono text-paper">"use_state"</code>
                ", and the function runs again when it changes."
            </p>
            <Counter start=0 />
            <Todos initial={vec!["Write a page".to_string(), "Add an island".to_string(), "Ship it".to_string()]} />
            <p class="font-mono text-xs text-faint">"src/islands.rs · app/counter/page.rs"</p>
        </main>
    }
}
