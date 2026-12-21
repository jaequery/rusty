//! `/templates`: the starter templates `rusty new` can create.

use crate::chrome::Label;
use crate::content::TEMPLATES;
use rusty::prelude::*;

pub fn metadata(req: &Request) -> Metadata {
    crate::seo::page_metadata(
        req,
        "Templates",
        "Rusty starter templates: minimal (the default), blog with Markdown posts, api-sqlite with route handlers backed by SQLite and D1, and i18n in English and French.",
        "templates.jpg",
    )
}

pub fn page() -> View {
    view! {
        <main class="mt-16 desk:mt-20">
            <Label text="Templates" />
            <h1 class="mt-6 text-[clamp(2.5rem,5.5vw,3.6rem)] leading-[0.92] tracking-[-0.02em] uppercase">"Start from" <br> "a working app."</h1>
            <p class="mt-8 max-w-[34rem] text-[15.5px] leading-relaxed text-muted">
                "Every template is a complete Rusty project with its own AGENTS.md, Tailwind v4 set up and a Workers-ready "
                <code class="font-mono text-[0.85em] text-accent">"src/lib.rs"</code>
                ". Pick one with " <code class="font-mono text-[0.85em] text-accent">"--template"</code> "."
            </p>
            <div class="mt-14 grid gap-6 desk:grid-cols-3">
                for t in TEMPLATES.iter() {
                    <article class={if t.available { "flex flex-col rounded-md border border-accent/60 bg-panel/90 p-7" } else { "flex flex-col rounded-md border border-line bg-panel/60 p-7" }}>
                        <div class="flex items-center justify-between font-mono text-[10px] tracking-[0.2em] uppercase">
                            <span class="text-faint">"template"</span>
                            if t.available {
                                <span class="text-accent">"● available"</span>
                            } else {
                                <span class="text-faint">"○ coming in v1"</span>
                            }
                        </div>
                        <h2 class="mt-5 text-[30px] leading-none tracking-[-0.02em] uppercase">{t.name}</h2>
                        <p class="mt-4 text-[14.5px] leading-relaxed text-muted">{t.summary}</p>
                        <div class="mt-6 rounded border border-line bg-ink px-3 py-2.5 font-mono text-[12px] text-paper">
                            <span class="text-faint">"$ "</span>{t.command}
                        </div>
                        <ul class="mt-6 flex flex-col gap-1.5 font-mono text-[12.5px] text-paper/80">
                            for f in t.files.iter() {
                                <li><span class="mr-2 text-[10px] text-accent">"·"</span>{*f}</li>
                            }
                        </ul>
                        <div class="mt-auto flex flex-wrap gap-2 pt-7">
                            for f in t.features.iter() {
                                <span class="rounded-sm border border-line px-2 py-1 font-mono text-[10px] tracking-[0.12em] text-muted uppercase">{*f}</span>
                            }
                        </div>
                    </article>
                }
            </div>
            <p class="mt-10 max-w-[40rem] text-[14px] leading-relaxed text-faint">
                "Every template also ships the starter components in "
                <code class="font-mono text-[0.85em] text-accent">"src/components.rs"</code>
                ", styled by the "
                <code class="font-mono text-[0.85em] text-accent">"@theme"</code>
                " tokens, and a multi-stage Dockerfile. See "
                <a href="/docs/getting-started" class="text-paper underline decoration-accent underline-offset-4">"Getting started"</a> "."
            </p>
        </main>
    }
}
