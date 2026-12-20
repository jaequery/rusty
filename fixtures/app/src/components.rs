use rusty::prelude::*;

#[component]
pub fn Card(title: String, children: View) -> View {
    view! { <section class="card"><h2>{title}</h2>{children}</section> }
}
