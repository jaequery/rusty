use rusty::prelude::*;

pub async fn metadata() -> Metadata {
    Metadata {
        open_graph: Some(OpenGraph {
            site_name: Some("Fixture Blog".into()),
            kind: Some("website".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub async fn layout(req: &Request, children: View) -> View {
    let section = if req.path().starts_with("/blog") { "blog" } else { "?" };
    view! { <div data-layout={section}>{children}</div> }
}
