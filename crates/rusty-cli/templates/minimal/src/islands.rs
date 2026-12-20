//! Islands: interactive components. This file is compiled twice: into the server binary
//! (which renders the HTML) and to WebAssembly for the browser (which hydrates it).
//! See AGENTS.md › Islands. Only pages that render an island load any JavaScript.

use rusty::prelude::*;

/// A counter that starts at `start`. Used by app/counter/page.rs.
#[island]
pub fn Counter(start: i32) -> View {
    let count = signal(start);
    let parity = memo(move || if count.get() % 2 == 0 { "even" } else { "odd" });
    view! {
        <div class="inline-flex items-center gap-4 self-start rounded-2xl border border-line bg-panel p-3">
            <button
                class="size-12 rounded-xl border border-line text-2xl text-paper transition hover:border-accent hover:text-accent"
                aria-label="Decrement"
                on:click={move |_| count.update(|n| *n -= 1)}
            >"−"</button>
            <output class="min-w-16 text-center font-mono text-4xl tabular-nums text-paper" data-testid="count">
                {count}
            </output>
            <button
                class="size-12 rounded-xl bg-accent text-2xl text-ink transition hover:brightness-110"
                aria-label="Increment"
                on:click={move |_| count.update(|n| *n += 1)}
            >"+"</button>
            <span class="w-12 font-mono text-xs uppercase tracking-widest text-muted">{parity}</span>
        </div>
    }
}
