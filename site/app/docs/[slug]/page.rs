//! `/docs/:slug`: one doc from `content/docs/<slug>.md`.

use crate::content::{doc, headings, neighbours};
use rusty::prelude::*;

/// Every doc: `rusty build --static` writes one file per slug.
pub fn generate_static_params() -> Vec<Params> {
    crate::content::DOCS
        .iter()
        .map(|d| Params::from([("slug", d.slug)]))
        .collect()
}

pub fn metadata(req: &Request) -> Result<Metadata> {
    let doc = doc(req.param("slug").unwrap_or_default()).ok_or_else(Error::not_found)?;
    Ok(crate::seo::page_metadata(req, doc.title, doc.description, "docs.jpg"))
}

pub fn page(req: &Request) -> Result<View> {
    let slug = req.param("slug").unwrap_or_default();
    let doc = doc(slug).ok_or_else(Error::not_found)?;
    let toc = headings(doc.source);
    let (prev, next) = neighbours(slug);
    Ok(view! {
        <div class="grid gap-12 xl:grid-cols-[minmax(0,1fr)_200px]">
            <main>
                <div class="mb-8 font-mono text-[10px] tracking-[0.2em] text-faint uppercase">
                    "Docs · " {doc.section}
                </div>
                <article class="doc max-w-[46rem]">{raw(doc.html())}</article>
                <nav aria-label="Next and previous" class="mt-16 grid max-w-[46rem] gap-4 border-t border-line pt-8 sm:grid-cols-2">
                    if let Some(prev) = prev {
                        <a href={format!("/docs/{}", prev.slug)} class="group rounded-md border border-line p-5 hover:border-paper/40">
                            <div class="font-mono text-[10px] tracking-[0.2em] text-faint uppercase">"← Previous"</div>
                            <div class="mt-2 text-paper group-hover:text-accent">{prev.title}</div>
                        </a>
                    } else {
                        <span></span>
                    }
                    if let Some(next) = next {
                        <a href={format!("/docs/{}", next.slug)} class="group rounded-md border border-line p-5 text-right hover:border-paper/40">
                            <div class="font-mono text-[10px] tracking-[0.2em] text-faint uppercase">"Next →"</div>
                            <div class="mt-2 text-paper group-hover:text-accent">{next.title}</div>
                        </a>
                    }
                </nav>
            </main>
            <aside class="hidden xl:block">
                <div class="sticky top-8 font-mono text-[12px]">
                    if !toc.is_empty() {
                        <div class="mb-3 text-[10px] tracking-[0.2em] text-faint uppercase">"On this page"</div>
                        <ul class="flex flex-col gap-2">
                            for h in toc.iter() {
                                <li><a href={format!("#{}", h.id)} class="text-muted hover:text-paper">{&h.text}</a></li>
                            }
                        </ul>
                    }
                    <div class="mt-8 rounded border border-line p-3 leading-relaxed text-faint">
                        "Agents: request this page with " <span class="text-accent">"Accept: text/markdown"</span> "."
                    </div>
                </div>
            </aside>
        </div>
    })
}
