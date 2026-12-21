//! `/docs`: every doc, by section.

use crate::chrome::Label;
use crate::content::{DOCS, SECTIONS};
use rusty::prelude::*;

pub fn metadata(req: &Request) -> Metadata {
    crate::seo::page_metadata(
        req,
        "Docs",
        "The Rusty docs: getting started, routing, view!, data loading, metadata, streaming, caching, cookies and sessions, middleware, islands, Tailwind, the database, deploying, agent tooling and the error index.",
        "docs.jpg",
    )
}

pub fn page() -> View {
    view! {
        <main>
            <Label text="Docs" />
            <h1 class="mt-6 text-[clamp(2.5rem,5.5vw,3.6rem)] leading-[0.92] tracking-[-0.02em] uppercase">"Everything" <br> "in one place."</h1>
            <p class="mt-8 max-w-[34rem] text-[15.5px] leading-relaxed text-muted">
                "Written for people and for coding agents. Every page here is also served as Markdown (request it with "
                <code class="font-mono text-[0.85em] text-accent">"Accept: text/markdown"</code>
                "), and "
                <a href="/llms.txt" class="text-paper underline decoration-accent underline-offset-4">"/llms.txt"</a>
                " lists them all."
            </p>
            for section in SECTIONS.iter() {
                <section class="mt-14">
                    <div class="mb-5 font-mono text-[10px] tracking-[0.2em] text-faint uppercase">{*section}</div>
                    <div class="grid gap-px overflow-hidden rounded-md border border-line bg-line sm:grid-cols-2">
                        for doc in DOCS.iter().filter(|d| d.section == *section) {
                            <a href={format!("/docs/{}", doc.slug)} class="group bg-ink p-6 hover:bg-panel">
                                <div class="text-[18px] text-paper group-hover:text-accent">{doc.title}</div>
                                <p class="mt-2 text-[14px] leading-relaxed text-muted">{doc.description}</p>
                            </a>
                        }
                    </div>
                </section>
            }
        </main>
    }
}
