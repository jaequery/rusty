//! A `<Suspense>` section keeps the request's locale.
use crate::components::tick;
use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <h1>{t!("intl.title")}</h1>
        <Suspense fallback="…">
            <p class="late">{tick(1, "late").await} " " {t!("intl.title")} " " {crate::routes::intl()}</p>
        </Suspense>
    }
}
