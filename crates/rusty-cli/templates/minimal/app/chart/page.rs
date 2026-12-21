//! An example JS island: js/chart.ts draws this chart with Chart.js (an npm package). This
//! page loads its bundle; pages without a JS island (like the welcome page) load no JS island code.

use rusty::prelude::*;

/// The props `mount(el, props)` receives in js/chart.ts.
#[derive(rusty::serde::Serialize)]
#[serde(crate = "rusty::serde")]
struct ChartProps {
    title: &'static str,
    labels: Vec<&'static str>,
    values: Vec<u32>,
}

pub fn metadata() -> Metadata {
    Metadata::new().title("JS island")
}

pub fn page() -> View {
    let props = ChartProps {
        title: "Visits per day",
        labels: vec!["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        values: vec![120, 190, 150, 220, 310, 260, 180],
    };
    view! {
        <main class="mx-auto flex min-h-screen max-w-2xl flex-col justify-center gap-8 px-6 py-24">
            <a href={href!("/")} class="font-mono text-sm text-muted hover:text-accent">"← back"</a>
            <h1 class="text-4xl font-semibold tracking-tight">"JS islands"</h1>
            <p class="text-muted">
                "This page is HTML rendered on the server. The chart below is a "
                <code class="font-mono text-paper">"<JsIsland>"</code>
                ": js/chart.ts draws it with Chart.js from npm, loaded only when it scrolls into view."
            </p>
            <JsIsland module="chart" props={props} class="h-64 rounded-lg border border-line bg-panel p-4">
                <p class="text-sm text-faint">"Loading the chart…"</p>
            </JsIsland>
            <p class="font-mono text-xs text-faint">"js/chart.ts · app/chart/page.rs · package.json"</p>
        </main>
    }
}
