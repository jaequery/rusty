use rusty::prelude::*;

/// Defaults for every page; titles set below get the template.
pub fn metadata() -> Metadata {
    Metadata::new()
        .title("Fixture")
        .title_template("%s · Fixture")
        .description("A fixture app")
}

pub fn layout(children: View) -> View {
    view! {
        <html lang="en">
            <head><title>"Fixture"</title></head>
            <body data-layout="root">{children}</body>
        </html>
    }
}
