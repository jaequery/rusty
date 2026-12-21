//! `/list`: 100 rows from SQLite in a table.

use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("List")
}

pub async fn page() -> Result<View> {
    let items = crate::items::list().await?;
    Ok(view! {
        <main>
            <h1>{format!("{} items", items.len())}</h1>
            <table>
                <thead><tr><th>"Name"</th><th>"Description"</th><th>"Price"</th><th>"Stock"</th></tr></thead>
                <tbody>
                    for item in items.iter() {
                        <tr>
                            <td><a href={format!("/items/{}", item.id)}>{&item.name}</a></td>
                            <td>{&item.description}</td>
                            <td>{item.price()}</td>
                            <td>{item.stock}</td>
                        </tr>
                    }
                </tbody>
            </table>
        </main>
    })
}
