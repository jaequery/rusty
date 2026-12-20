//! A cached page with `<Suspense>` sections: stored fully rendered. `?fail=1` makes a
//! section fail, and a page with a failed section is not stored.
use crate::components::tick;
use rusty::prelude::*;

pub const REVALIDATE: Option<u64> = Some(60);

async fn slow(fail: bool) -> Result<&'static str> {
    tick(2, ()).await;
    if fail {
        return Err(Error::internal("section broke"));
    }
    Ok("Slow done")
}

pub fn page(req: &Request) -> View {
    let fail = req.query_param("fail").is_some();
    view! {
        <h1>"Sections"</h1>
        <Suspense fallback="Loading…">
            <p class="slow">{slow(fail).await?}</p>
        </Suspense>
    }
}
