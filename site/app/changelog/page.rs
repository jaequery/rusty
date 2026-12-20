//! `/changelog`: `content/changelog.md`.

use crate::chrome::Label;
use rusty::prelude::*;

pub fn metadata(req: &Request) -> Metadata {
    crate::seo::page_metadata(req, "Changelog", "What changed in Rusty, release by release.", "changelog.jpg")
}

pub fn page() -> View {
    view! {
        <main class="mt-16 desk:mt-20">
            <Label text="Changelog" />
            <div class="mt-6 grid gap-12 desk:grid-cols-[220px_minmax(0,1fr)] desk:gap-16">
                <p class="font-mono text-[12px] leading-relaxed text-faint">
                    "Newest first. Error codes are stable across releases: a code never changes its meaning."
                </p>
                <article class="doc max-w-[46rem]">{raw(crate::content::markdown_to_html(crate::content::CHANGELOG))}</article>
            </div>
        </main>
    }
}
