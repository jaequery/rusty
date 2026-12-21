//! `/counter`: a server-rendered page with one interactive widget.

use crate::islands::Counter;
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Counter")
}

pub fn page() -> View {
    view! {
        <main>
            <h1>"An interactive widget"</h1>
            <p>"The counter below is rendered on the server and hydrated in the browser."</p>
            <Counter start=0 />
        </main>
    }
}
