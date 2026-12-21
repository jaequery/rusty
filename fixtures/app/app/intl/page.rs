//! A localized page: `req.locale()`, `t!` (placeholders, plurals) and locale-aware links.
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Intl")
}

pub fn page(req: &Request) -> View {
    let n: u32 = req
        .query_param("n")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    view! {
        <h1>{t!("intl.title")}</h1>
        <p class="locale">{req.locale()}</p>
        <p class="greeting">{t!("intl.greeting", name = "<Ann>")}</p>
        <p class="items">{t!("intl.items", count = n)}</p>
        <a class="self" href={crate::routes::intl()}>"self"</a>
        <a class="post" href={href!("/blog/[slug]", slug = "hi")}>"post"</a>
        <a class="to-fr" href={crate::routes::intl().locale("fr")}>"fr"</a>
        <a class="to-en" href={href!("/intl", locale = "en")}>"en"</a>
        <a class="api" href={crate::routes::api::hello()}>"api"</a>
    }
}
