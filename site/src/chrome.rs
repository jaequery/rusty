//! What every page shares: the header, the footer and small labels.

use rusty::prelude::*;

use crate::content::DOCS;

/// The top bar. `path` highlights the current section.
#[component]
pub fn Header(path: String) -> View {
    let items = [
        ("01", "Docs", "/docs"),
        ("02", "Templates", "/templates"),
        ("03", "Changelog", "/changelog"),
        ("04", "Deploy", "/docs/deploying"),
    ];
    view! {
        <header class="flex flex-wrap items-center justify-between gap-6 font-mono text-[11px] tracking-[0.14em] uppercase">
            <div class="flex items-center gap-16">
                <a href="/" class="flex items-center gap-2.5 font-sans text-xl tracking-normal normal-case text-paper">
                    <span class="block size-3.5 rotate-45 border-[1.5px] border-accent"></span>
                    "rusty"
                </a>
                <nav class="hidden gap-7 sm:flex" aria-label="Main">
                    for (n, label, href) in items {
                        <a
                            href={href}
                            class={if is_current(&path, href) { "text-accent" } else { "text-paper hover:text-accent" }}
                            aria-current={if is_current(&path, href) { Some("page") } else { None }}
                        >
                            <span class="text-faint">{n} " "</span>{label}
                        </a>
                    }
                </nav>
            </div>
            <div class="hidden items-center gap-3 text-muted md:flex">
                <span class="tracking-[-0.1em] text-faint">"—·—·—"</span>
                "v0.1 · rust on the server"
            </div>
            <a href="/llms.txt" class="text-paper hover:text-accent">"▸ llms.txt"</a>
        </header>
    }
}

fn is_current(path: &str, href: &str) -> bool {
    match href {
        "/docs/deploying" => path == href,
        "/docs" => path.starts_with("/docs") && path != "/docs/deploying",
        _ => path == href || path.starts_with(&format!("{href}/")),
    }
}

/// A small uppercase mono label with the accent square, as on the welcome page.
#[component]
pub fn Label(text: String) -> View {
    view! {
        <div class="flex items-center gap-2.5 font-mono text-[10px] tracking-[0.2em] text-muted uppercase">
            <span class="size-1.5 bg-accent"></span>
            {text}
        </div>
    }
}

#[component]
pub fn Footer() -> View {
    let agents = [
        ("/llms.txt", "every doc, as an index"),
        ("/docs/agent-tooling", "AGENTS.md, routes.json, doctor"),
        ("/docs/error-index", "every RUSTY-* code"),
    ];
    view! {
        <footer class="mt-32 border-t border-line pt-12 pb-16">
            <div class="grid gap-12 desk:grid-cols-[1.2fr_1fr_1fr_1fr]">
                <div>
                    <a href="/" class="flex items-center gap-2.5 text-xl text-paper">
                        <span class="block size-3.5 rotate-45 border-[1.5px] border-accent"></span>
                        "rusty"
                    </a>
                    <p class="mt-4 max-w-[17rem] text-[14px] leading-relaxed text-muted">
                        "A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app."
                    </p>
                </div>
                <FooterList title="Docs">
                    for doc in DOCS.iter().take(6) {
                        <li><a href={format!("/docs/{}", doc.slug)} class="hover:text-accent">{doc.title}</a></li>
                    }
                </FooterList>
                <FooterList title="Build and ship">
                    for doc in DOCS.iter().skip(6).take(5) {
                        <li><a href={format!("/docs/{}", doc.slug)} class="hover:text-accent">{doc.title}</a></li>
                    }
                </FooterList>
                <FooterList title="For agents">
                    for (href, what) in agents {
                        <li>
                            <a href={href} class="font-mono text-[12.5px] text-accent hover:text-paper">{href}</a>
                            <span class="block text-[12.5px] text-faint">{what}</span>
                        </li>
                    }
                </FooterList>
            </div>
            <div class="mt-14 flex flex-wrap justify-between gap-4 font-mono text-[10px] tracking-[0.2em] text-faint uppercase">
                <span>"MIT or Apache-2.0"</span>
                <span>"Rendered on the server · client navigation in 4 KB of JS"</span>
            </div>
        </footer>
    }
}

#[component]
fn FooterList(title: String, children: View) -> View {
    view! {
        <div>
            <div class="mb-4 font-mono text-[10px] tracking-[0.2em] text-faint uppercase">{title}</div>
            <ul class="flex flex-col gap-2.5 text-[14px] text-paper/85">{children}</ul>
        </div>
    }
}
