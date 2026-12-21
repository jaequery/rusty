//! `/`: a static page (no data).

use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Home")
}

pub fn page() -> View {
    view! {
        <main>
            <h1>"A static page"</h1>
            <p>"This page reads no data. It is the same markup in both apps: a heading, a few paragraphs and a list of links."</p>
            <p>"Server rendering turns components into HTML on every request, unless the framework caches the result. Next.js prerenders a page like this one at build time by default; Rusty renders it on each request unless the page opts into its page cache."</p>
            <ul>
                <li><a href="/list">"A list of 100 rows from SQLite"</a></li>
                <li><a href="/items/42">"One row from SQLite"</a></li>
                <li><a href="/counter">"An interactive counter"</a></li>
                <li><a href="/api/items">"The rows as JSON"</a></li>
            </ul>
        </main>
    }
}
