use rusty::prelude::*;

pub fn layout(children: View) -> View {
    view! {
        <html lang="en">
            <head><title>"Fixture"</title></head>
            <body data-layout="root">{children}</body>
        </html>
    }
}
