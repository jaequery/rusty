//! `/about` and `/fr/about`.

use crate::components::{GhostButton, Hero};
use crate::routes;
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title(t!("about.title"))
}

pub fn page() -> View {
    view! {
        <main>
            <Hero eyebrow="rusty.toml" title={t!("about.title")} lead={t!("about.body")}>
                <GhostButton href={routes::home()} label={t!("about.back")} />
            </Hero>
        </main>
    }
}
