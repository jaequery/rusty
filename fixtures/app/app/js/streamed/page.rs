//! A streamed page whose JS island renders inside a `<Suspense>` section.
use crate::components::tick;
use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <h1>"Streamed JS island"</h1>
        <Suspense fallback="Loading…">
            <p>{tick(2, "ready").await}</p>
            <JsIsland module="map" />
        </Suspense>
    }
}
