//! `/items/:id`: a dynamic page that reads one row.

use rusty::prelude::*;

pub async fn metadata(req: &Request) -> Result<Metadata> {
    Ok(Metadata::new().title(format!("Item {}", req.param("id").unwrap_or_default())))
}

pub async fn page(req: &Request) -> Result<View> {
    let id: i64 = req
        .param("id")
        .and_then(|id| id.parse().ok())
        .ok_or_else(Error::not_found)?;
    let item = crate::items::get(id).await?.ok_or_else(Error::not_found)?;
    Ok(view! {
        <main>
            <h1>{&item.name}</h1>
            <p>{&item.description}</p>
            <dl>
                <dt>"Price"</dt><dd>{item.price()}</dd>
                <dt>"In stock"</dt><dd>{item.stock}</dd>
            </dl>
            <a href="/list">"All items"</a>
        </main>
    })
}
