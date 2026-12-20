use crate::chrome::Label;
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    view! {
        <main class="mt-24 mb-12">
            <Label text="404 · not found" />
            <h1 class="mt-6 text-[clamp(2.5rem,6vw,4rem)] leading-[0.92] tracking-[-0.02em] uppercase">"No file," <br> "no route."</h1>
            <p class="mt-8 max-w-[30rem] text-[15.5px] leading-relaxed text-muted">
                "Nothing in this site's " <code class="font-mono text-[0.85em] text-accent">"app/"</code> " serves "
                <code class="font-mono text-[0.85em] text-paper">{req.path()}</code> "."
            </p>
            <div class="mt-9 flex gap-8">
                <a href="/docs" class="border-b border-paper pb-1 text-[20px] font-light uppercase tracking-tight hover:border-accent hover:text-accent">"Docs"</a>
                <a href="/" class="text-[15px] text-muted hover:text-paper">"Home"</a>
            </div>
        </main>
    }
}
