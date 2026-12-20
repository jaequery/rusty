use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    view! { <p>"docs: " {req.param("rest")}</p> }
}
