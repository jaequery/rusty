use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <main>
            <h1>"Page not found"</h1>
            <a href={href!("/")}>"All posts"</a>
        </main>
    }
}
