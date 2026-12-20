//! `/`: the marketing page, in the welcome page's visual language.

use crate::home::{AgentTable, Closing, Features, FileTree, Hero, RouteList, SiteCaption, Strands};
use rusty::prelude::*;

pub fn metadata(req: &Request) -> Metadata {
    let mut meta = crate::seo::page_metadata(
        req,
        "Rusty",
        "A Next.js-style web framework written in Rust and built for AI coding agents. Files in, routes out: view! pages rendered on the server, on a native server or Cloudflare Workers.",
        "home.jpg",
    );
    // The home page keeps the full title, without the "· Rusty" template.
    meta.title = None;
    meta.absolute_title = Some("Rusty · Files in. Routes out. A Rust web framework for agents".into());
    meta
}

pub fn page(req: &Request) -> View {
    let manifest = req.manifest();
    let rows = crate::home::tree_rows(manifest);
    let routes: Vec<rusty::RouteInfo> = manifest.pages().cloned().collect();

    view! {
        <main>
            <div class="mt-20 grid gap-16 desk:mt-[76px] desk:grid-cols-[minmax(0,542px)_614px] desk:justify-between desk:gap-8">
                <div class="desk:pt-[12px]">
                    <Hero />
                </div>
                <div class="relative flex flex-col gap-10 desk:block desk:h-[600px]">
                    <div class="pointer-events-none absolute top-10 left-10 hidden size-[420px] rounded-full bg-accent/10 blur-[90px] desk:block"></div>
                    <Strands rows={rows.clone()} routes={routes.clone()} />
                    <FileTree rows={rows} />
                    <RouteList routes={routes} />
                    <SiteCaption manifest={manifest} />
                </div>
            </div>
            <Features />
            <AgentTable />
            <Closing />
        </main>
    }
}
