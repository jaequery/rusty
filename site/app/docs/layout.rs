use crate::content::{DOCS, SECTIONS};
use rusty::prelude::*;

/// The docs frame: the sidebar of every doc, grouped by section, beside the page.
pub async fn layout(req: &Request, children: View) -> View {
    let path = req.path().trim_end_matches('/').to_string();
    view! {
        <div class="mt-16 grid gap-12 desk:mt-20 desk:grid-cols-[220px_minmax(0,1fr)] desk:gap-16">
            <aside class="desk:sticky desk:top-8 desk:self-start">
                <nav aria-label="Docs" class="flex flex-col gap-8 font-mono text-[12.5px]">
                    <a href="/docs" class={if path == "/docs" { "text-[10px] tracking-[0.2em] text-accent uppercase" } else { "text-[10px] tracking-[0.2em] text-muted uppercase hover:text-paper" }}>"Docs index"</a>
                    for section in SECTIONS.iter() {
                        <div>
                            <div class="mb-3 text-[10px] tracking-[0.2em] text-faint uppercase">{*section}</div>
                            <ul class="flex flex-col gap-2 border-l border-line">
                                for doc in DOCS.iter().filter(|d| d.section == *section) {
                                    <li>
                                        <a
                                            href={format!("/docs/{}", doc.slug)}
                                            class={if path == format!("/docs/{}", doc.slug) { "-ml-px block border-l border-accent pl-4 text-accent" } else { "-ml-px block border-l border-transparent pl-4 text-paper/80 hover:border-paper hover:text-paper" }}
                                        >
                                            {doc.title}
                                        </a>
                                    </li>
                                }
                            </ul>
                        </div>
                    }
                </nav>
            </aside>
            <div class="min-w-0">{children}</div>
        </div>
    }
}
