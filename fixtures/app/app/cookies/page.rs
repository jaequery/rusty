//! A streamed page that sets cookies: two from the body (sent with the head), one from
//! inside a `<Suspense>` section (after the head was sent: dropped).
use crate::components::tick;
use rusty::prelude::*;

async fn late(req: Request) -> &'static str {
    tick(1, ()).await;
    req.set_cookie(Cookie::new("late", "1"));
    "late section"
}

pub fn page(req: &Request) -> View {
    let theme = req.cookie("theme").unwrap_or_else(|| "none".into());
    req.set_cookie(Cookie::new("a", "1"));
    req.set_cookie(Cookie::new("b", "two words").max_age(60));
    let owned = req.clone();
    view! {
        <h1>"Theme: " {theme}</h1>
        <Suspense fallback="Loading…">
            <p class="late">{late(owned).await}</p>
        </Suspense>
    }
}
