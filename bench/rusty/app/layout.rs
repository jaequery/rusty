use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Bench").title_template("%s · Bench")
}

pub fn layout(children: View) -> View {
    view! {
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="stylesheet" href="/style.css" />
            </head>
            <body>
                <header>
                    <nav>
                        <a href="/">"Home"</a>
                        <a href="/list">"List"</a>
                        <a href="/items/42">"Item 42"</a>
                        <a href="/counter">"Counter"</a>
                    </nav>
                </header>
                {children}
                <footer>"Benchmark app"</footer>
            </body>
        </html>
    }
}
