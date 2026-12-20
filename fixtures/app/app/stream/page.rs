//! A streamed page: two top-level sections (one nested), one that fails.
use crate::components::tick;
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Stream")
}

async fn fail() -> Result<String> {
    tick(2, ()).await;
    Err(Error::internal("feed is down"))
}

pub fn page(req: &Request) -> View {
    let who = req.query_param("who").unwrap_or_else(|| "world".into());
    view! {
        <h1>"Streaming"</h1>
        <Suspense fallback={view! { <p class="loading">"Loading slow…"</p> }}>
            <p class="slow">"Slow: " {tick(3, who).await}</p>
            <Suspense fallback="Loading nested…">
                <p class="nested">{tick(1, "nested").await}</p>
            </Suspense>
        </Suspense>
        <Suspense fallback="Loading fast…">
            <p class="fast">{tick(1, "fast").await}</p>
        </Suspense>
        <Suspense fallback="Loading feed…">
            <p class="feed">{fail().await?}</p>
        </Suspense>
        <footer>"end"</footer>
    }
}
