//! The welcome page at `/`. Replace it with your own: a page is a `pub fn page`
//! (or `pub async fn page(req: &Request)`) that returns `view! { ... }`.

use crate::welcome::{AgentTable, DevPanel, FileTree, Header, Hero, RouteList, Strands};
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let manifest = req.manifest();
    let rows = crate::welcome::tree_rows(manifest);
    let routes = manifest.routes.to_vec();
    let host = req.header("host").unwrap_or("localhost:3000").to_string();

    view! {
        <div class="relative mx-auto max-w-[1280px] overflow-hidden px-6 pt-20 pb-24 desk:px-9 desk:pt-[80px]">
            <Header host={host} />
            <main class="mt-24 grid gap-16 desk:mt-[76px] desk:grid-cols-[minmax(0,542px)_614px] desk:justify-between desk:gap-8">
                <div class="desk:pt-[36px]">
                    <Hero />
                    <AgentTable />
                </div>
                <div class="relative flex flex-col gap-10 desk:block desk:h-[640px]">
                    <div class="pointer-events-none absolute top-10 left-10 hidden size-[420px] rounded-full bg-accent/10 blur-[90px] desk:block"></div>
                    <Strands rows={rows.clone()} routes={routes.clone()} />
                    <FileTree name={env!("CARGO_PKG_NAME").to_string()} rows={rows} />
                    <RouteList routes={routes} />
                    <DevPanel manifest={manifest} />
                </div>
            </main>
        </div>
    }
}
