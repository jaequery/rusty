use rusty::prelude::*;

pub async fn layout(req: &Request, children: View) -> View {
    let section = if req.path().starts_with("/blog") { "blog" } else { "?" };
    view! { <div data-layout={section}>{children}</div> }
}
