//! A page with a JS island: the JS island loader is added to it, and only to it.
use rusty::prelude::*;

#[derive(serde::Serialize)]
struct Chart {
    title: String,
    values: Vec<i32>,
}

pub fn page(req: &Request) -> View {
    let title = req.query_param("title").unwrap_or_else(|| "Sales".into());
    view! {
        <h1>"JS island"</h1>
        <JsIsland module="chart" props={Chart { title, values: vec![3, 1, 2] }} class="h-64">
            <p class="fallback">"Loading the chart…"</p>
        </JsIsland>
    }
}
