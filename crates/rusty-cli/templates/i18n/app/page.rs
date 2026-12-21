//! The home page at `/` (English) and `/fr` (French).

use crate::components::{Button, Hero};
use crate::routes;
use rusty::prelude::*;

pub fn page() -> View {
    let languages = rusty::i18n::config().map_or(1, |c| c.locales().len());
    view! {
        <main>
            <Hero eyebrow={t!("home.eyebrow")} title={t!("home.title")} lead={t!("home.lead")}>
                <Button href={routes::about()} label={t!("home.cta")} />
            </Hero>
            <p class="mx-auto max-w-[1200px] px-6 pb-16 font-mono text-xs text-muted desk:px-9">
                {t!("home.languages", count = languages)}
            </p>
        </main>
    }
}
