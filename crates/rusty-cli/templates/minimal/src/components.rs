//! Starter components: `Nav`, `Hero`, `Button`, `GhostButton`, `FeatureGrid`, `Card`, `CardGrid`, `CtaBand`
//! and `Footer`. Compose pages from them:
//!
//! ```ignore
//! use crate::components::{Button, Hero, Link};
//! view! {
//!     <Hero eyebrow="New" title="Ship it" lead="One sentence about the product.">
//!         <Button href="/start" label="Get started" />
//!     </Hero>
//! }
//! ```
//!
//! They use only the design tokens from the `@theme` block in `app/globals.css`
//! (`ink`, `panel`, `line`, `paper`, `muted`, `faint`, `accent`, `font-sans`,
//! `font-mono`, `rounded-card`, `desk:`). To restyle every component at once,
//! change those token values; edit a class here only to change one component.

use rusty::prelude::*;

/// A link: a label and where it goes. `Link::new("Docs", "/docs")`.
#[derive(Clone, Debug)]
pub struct Link {
    pub label: String,
    pub href: String,
}

impl Link {
    pub fn new(label: impl Into<String>, href: impl Into<String>) -> Self {
        Link {
            label: label.into(),
            href: href.into(),
        }
    }
}

/// One item of a `FeatureGrid`. `Feature::new("Fast", "Rendered on the server.")`.
#[derive(Clone, Debug)]
pub struct Feature {
    pub title: String,
    pub body: String,
}

impl Feature {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Feature {
            title: title.into(),
            body: body.into(),
        }
    }
}

/// The site header: the brand (linked to `/`) and numbered links.
#[component]
pub fn Nav(brand: String, links: Vec<Link>) -> View {
    view! {
        <header class="mx-auto flex max-w-[1200px] flex-wrap items-center justify-between gap-6 px-6 py-8 font-mono text-[11px] tracking-[0.14em] uppercase desk:px-9">
            <a href={href!("/")} class="flex items-center gap-2.5 font-sans text-xl tracking-normal normal-case text-paper">
                <span class="block size-3.5 rotate-45 border-[1.5px] border-accent"></span>
                {brand}
            </a>
            <nav class="flex flex-wrap gap-7">
                for (i, link) in links.iter().enumerate() {
                    <a href={&link.href} class="text-paper hover:text-accent">
                        <span class="text-faint">{format!("{:02} ", i + 1)}</span>
                        {&link.label}
                    </a>
                }
            </nav>
        </header>
    }
}

/// A page's opening section. `children` holds the actions (usually `Button`s).
#[component]
pub fn Hero(eyebrow: String, title: String, lead: String, children: View) -> View {
    view! {
        <section class="mx-auto max-w-[1200px] px-6 pt-16 pb-20 desk:px-9 desk:pt-24">
            <p class="flex items-center gap-2 font-mono text-[11px] tracking-[0.14em] text-muted uppercase">
                <span class="block size-1.5 bg-accent"></span>
                {eyebrow}
            </p>
            <h1 class="mt-6 max-w-[16ch] text-[clamp(2.75rem,6vw,4.5rem)] leading-[0.95] font-normal tracking-[-0.02em] uppercase">
                {title}
            </h1>
            <p class="mt-8 max-w-[34rem] text-[17px] leading-relaxed text-muted">{lead}</p>
            <div class="mt-10 flex flex-wrap items-center gap-6">{children}</div>
        </section>
    }
}

/// A link styled as a filled button in the accent color.
#[component]
pub fn Button(href: String, label: String) -> View {
    view! {
        <a href={href} class="inline-flex items-center gap-2 rounded-card bg-accent px-5 py-3 font-mono text-xs tracking-[0.12em] text-ink uppercase hover:bg-paper">
            {label}
        </a>
    }
}

/// A link styled as an outlined button, for secondary actions.
#[component]
pub fn GhostButton(href: String, label: String) -> View {
    view! {
        <a href={href} class="inline-flex items-center gap-2 rounded-card border border-line px-5 py-3 font-mono text-xs tracking-[0.12em] text-paper uppercase hover:border-paper">
            {label}
        </a>
    }
}

/// A titled grid of features, numbered 01, 02, ...
#[component]
pub fn FeatureGrid(title: String, features: Vec<Feature>) -> View {
    view! {
        <section class="mx-auto max-w-[1200px] px-6 py-16 desk:px-9">
            <h2 class="font-mono text-[11px] tracking-[0.14em] text-muted uppercase">{title}</h2>
            <div class="mt-8 grid gap-px overflow-hidden rounded-card border border-line bg-line sm:grid-cols-2 desk:grid-cols-3">
                for (i, feature) in features.iter().enumerate() {
                    <div class="bg-ink p-7">
                        <span class="font-mono text-[11px] text-accent">{format!("{:02}", i + 1)}</span>
                        <h3 class="mt-4 text-lg font-medium text-paper">{&feature.title}</h3>
                        <p class="mt-2 text-[15px] leading-relaxed text-muted">{&feature.body}</p>
                    </div>
                }
            </div>
        </section>
    }
}

/// A linked panel: a small label, a title and any body (`children`).
#[component]
pub fn Card(eyebrow: String, title: String, href: String, children: View) -> View {
    view! {
        <a href={href} class="group block rounded-card border border-line bg-panel p-7 hover:border-accent">
            <p class="font-mono text-[11px] tracking-[0.14em] text-faint uppercase">{eyebrow}</p>
            <h3 class="mt-4 text-xl font-medium text-paper group-hover:text-accent">{title}</h3>
            <div class="mt-3 text-[15px] leading-relaxed text-muted">{children}</div>
        </a>
    }
}

/// A responsive grid for `Card`s (one column, two from 900px up).
#[component]
pub fn CardGrid(children: View) -> View {
    view! {
        <div class="mx-auto grid max-w-[1200px] gap-5 px-6 pb-16 desk:grid-cols-2 desk:px-9">{children}</div>
    }
}

/// A full-width call to action. `children` holds the actions.
#[component]
pub fn CtaBand(title: String, body: String, children: View) -> View {
    view! {
        <section class="mx-auto max-w-[1200px] px-6 py-16 desk:px-9">
            <div class="relative overflow-hidden rounded-card border border-line bg-panel px-8 py-14 desk:px-14">
                <div class="pointer-events-none absolute -top-24 -right-24 size-[320px] rounded-full bg-accent/15 blur-[80px]"></div>
                <h2 class="relative max-w-[20ch] text-[clamp(2rem,4vw,2.75rem)] leading-[1] tracking-[-0.02em] uppercase">{title}</h2>
                <p class="relative mt-5 max-w-[32rem] text-[15px] leading-relaxed text-muted">{body}</p>
                <div class="relative mt-8 flex flex-wrap gap-5">{children}</div>
            </div>
        </section>
    }
}

/// The site footer: the brand, links and a short note.
#[component]
pub fn Footer(brand: String, links: Vec<Link>, note: String) -> View {
    view! {
        <footer class="mx-auto mt-8 max-w-[1200px] border-t border-line px-6 py-10 font-mono text-[11px] tracking-[0.14em] text-faint uppercase desk:px-9">
            <div class="flex flex-wrap items-center justify-between gap-6">
                <span class="text-paper">{brand}</span>
                <nav class="flex flex-wrap gap-6">
                    for link in links.iter() {
                        <a href={&link.href} class="hover:text-paper">{&link.label}</a>
                    }
                </nav>
            </div>
            <p class="mt-6 tracking-[0.08em] normal-case">{note}</p>
        </footer>
    }
}
