use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    view! { <h1 class="nf">"Nothing at " {req.path()}</h1> }
}
