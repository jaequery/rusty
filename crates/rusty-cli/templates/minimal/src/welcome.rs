//! Components for the welcome page (app/page.rs). Everything they show comes from
//! the real route table (`req.manifest()`), so the page changes as you add files.
//! Delete this module when you replace the welcome page.

use rusty::prelude::*;
use rusty::{Manifest, RouteInfo};

/// One line of the file tree.
#[derive(Clone)]
pub struct Row {
    pub depth: usize,
    pub label: String,
    pub is_dir: bool,
    /// The file this row stands for (`app/page.rs`), for files.
    pub file: Option<String>,
    /// A page.rs or route.rs: highlighted, and linked to its route.
    pub is_route: bool,
}

#[derive(Default)]
struct Dir {
    files: Vec<String>,
    dirs: std::collections::BTreeMap<String, Dir>,
}

impl Dir {
    fn insert(&mut self, parts: &[&str]) {
        match parts {
            [] => {}
            [file] => self.files.push(file.to_string()),
            [dir, rest @ ..] => self.dirs.entry(dir.to_string()).or_default().insert(rest),
        }
    }

    fn count(&self) -> usize {
        self.files.len() + self.dirs.values().map(Dir::count).sum::<usize>()
    }
}

/// The project's files as tree rows: `app/` in full, `public/` one level deep.
pub fn tree_rows(manifest: &Manifest) -> Vec<Row> {
    let mut rows = Vec::new();
    for (top, files, expand) in [("app", manifest.files, true), ("public", manifest.public, false)] {
        let mut root = Dir::default();
        for f in files {
            let parts: Vec<&str> = f.split('/').skip(1).collect();
            root.insert(&parts);
        }
        rows.push(Row { depth: 0, label: format!("{top}/"), is_dir: true, file: None, is_route: false });
        push_dir(&mut rows, &root, top, 1, expand);
    }
    rows
}

fn push_dir(rows: &mut Vec<Row>, dir: &Dir, path: &str, depth: usize, expand: bool) {
    for f in &dir.files {
        let file = format!("{path}/{f}");
        rows.push(Row {
            depth,
            label: f.clone(),
            is_dir: false,
            is_route: f == "page.rs" || f == "route.rs",
            file: Some(file),
        });
    }
    for (name, sub) in &dir.dirs {
        // Collapse chains like api/ → hello/ into "api/hello/".
        let (mut label, mut node, mut full) = (format!("{name}/"), sub, format!("{path}/{name}"));
        while node.files.is_empty() && node.dirs.len() == 1 {
            let (n, s) = node.dirs.iter().next().unwrap();
            label.push_str(&format!("{n}/"));
            full.push_str(&format!("/{n}"));
            node = s;
        }
        if expand {
            rows.push(Row { depth, label, is_dir: true, file: None, is_route: false });
            push_dir(rows, node, &full, depth + 1, expand);
        } else {
            label.push_str(&format!(" ({})", node.count()));
            rows.push(Row { depth, label, is_dir: true, file: None, is_route: false });
        }
    }
}

// Geometry shared by the tree, the route list and the strands (desktop layout, px).
const TREE_WIDTH: f32 = 268.0;
const TREE_FIRST_ROW: f32 = 50.0;
const ROW_HEIGHT: f32 = 30.0;
const ROUTES_LEFT: f32 = 426.0;
const ROUTES_TOP: f32 = 176.0;
const ROUTE_STEP: f32 = 52.0;

#[component]
pub fn Header(host: String) -> View {
    view! {
        <header class="flex flex-wrap items-center justify-between gap-6 font-mono text-[11px] tracking-[0.14em] uppercase">
            <div class="flex items-center gap-16">
                <a href={href!("/")} class="flex items-center gap-2.5 font-sans text-xl tracking-normal normal-case text-paper">
                    <span class="block size-3.5 rotate-45 border-[1.5px] border-accent"></span>
                    "rusty"
                </a>
                <nav class="hidden gap-7 sm:flex">
                    <a href="/AGENTS.md" class="text-paper"><span class="text-faint">"01 "</span>"Docs"</a>
                    <a href="/AGENTS.md#templates" class="text-paper"><span class="text-faint">"02 "</span>"Templates"</a>
                    <a href="/AGENTS.md#commands" class="text-paper"><span class="text-faint">"03 "</span>"Deploy"</a>
                </nav>
            </div>
            <div class="hidden items-center gap-3 text-muted md:flex">
                <span class="tracking-[-0.1em] text-faint">"—·—·—"</span>
                {host}
            </div>
            <a href="/AGENTS.md" class="text-paper">"▸ AGENTS.md"</a>
        </header>
    }
}

#[component]
pub fn Hero() -> View {
    let code = "font-mono text-[0.85em] text-accent";
    view! {
        <section>
            <h1 class="text-[clamp(2.75rem,6vw,3.7rem)] leading-[0.95] font-normal tracking-[-0.02em] uppercase">
                "Files in."<br>"Routes out."
            </h1>
            <p class="mt-10 max-w-[26rem] text-[15px] leading-relaxed text-muted">
                "Your app is running. Every " <code class={code}>"page.rs"</code> " and "
                <code class={code}>"route.rs"</code> " under " <code class={code}>"app/"</code>
                " is already served. Add a file and the route appears."
            </p>
            <p class="mt-3 max-w-[26rem] text-[15px] leading-relaxed font-medium text-paper">
                "Rust on the server. Zero config. Ready for agents and Docker."
            </p>
            <div class="mt-7 flex items-center gap-8">
                <a href="/AGENTS.md" class="border-b border-paper pb-1 text-[22px] font-light uppercase tracking-tight hover:border-accent hover:text-accent">
                    "Read AGENTS.md"
                </a>
                <a href="/AGENTS.md" class="text-[15px] text-muted hover:text-paper">"Docs for humans"</a>
            </div>
        </section>
    }
}

#[component]
pub fn FileTree(name: String, rows: Vec<Row>) -> View {
    view! {
        <div class="relative z-10 w-full rounded-md border border-line bg-panel/95 px-9 pt-[18px] pb-6 font-mono text-[14px] desk:w-[268px]">
            <div class="mb-3 h-5 text-[10px] tracking-[0.2em] text-faint uppercase">{name}</div>
            <ul>
                for row in rows.iter() {
                    <li
                        class={if row.is_route { "h-[30px] leading-[30px] whitespace-nowrap text-accent" } else { "h-[30px] leading-[30px] whitespace-nowrap text-paper/85" }}
                        style={format!("padding-left: {}rem", row.depth as f32 * 1.4)}
                    >
                        <span class={if row.depth == 0 { "mr-2 text-[10px] text-accent" } else { "mr-2 text-[10px] text-paper/60" }}>
                            {if row.is_dir { "▶" } else { "·" }}
                        </span>
                        {&row.label}
                    </li>
                }
            </ul>
        </div>
    }
}

#[component]
pub fn RouteList(routes: Vec<RouteInfo>) -> View {
    view! {
        <div class="relative z-10 w-full desk:absolute desk:top-[146px] desk:right-0 desk:w-[188px]">
            <div class="mb-2 flex h-5 items-center gap-2 font-mono text-[10px] tracking-[0.2em] text-muted uppercase">
                <span class="size-1.5 bg-accent"></span>
                "Live routes"
            </div>
            <ul class="flex flex-col gap-3 desk:gap-5">
                for route in routes.iter() {
                    <li class="flex h-8 items-center justify-between rounded border border-line bg-panel px-3 font-mono text-[13px]">
                        <a href={if route.params.is_empty() { Some(route.path) } else { None }} class="truncate text-paper">
                            {route.path}
                        </a>
                        <span class="text-[10px] text-accent">"200"</span>
                    </li>
                }
            </ul>
        </div>
    }
}

/// Glowing strands from each route file in the tree to its route. Inline SVG, desktop only.
#[component]
pub fn Strands(rows: Vec<Row>, routes: Vec<RouteInfo>) -> View {
    let mut paths = Vec::new();
    for (j, route) in routes.iter().enumerate() {
        let Some(k) = rows.iter().position(|r| r.file.as_deref() == Some(route.file)) else { continue };
        let y0 = TREE_FIRST_ROW + k as f32 * ROW_HEIGHT + ROW_HEIGHT / 2.0;
        let y1 = ROUTES_TOP + j as f32 * ROUTE_STEP + 16.0;
        let (x0, x1) = (TREE_WIDTH, ROUTES_LEFT);
        let mid = (x0 + x1) / 2.0;
        for dy in [-2.5f32, 0.0, 2.5] {
            paths.push(format!(
                "M{x0},{a:.1} C{mid},{a:.1} {mid},{b:.1} {x1},{b:.1}",
                a = y0 + dy,
                b = y1 + dy
            ));
        }
    }
    // A loose bundle running from the tree towards the agents table.
    for dx in [0.0f32, 5.0, 10.0] {
        paths.push(format!("M{},250 C{},330 {},380 {},440", 4.0 + dx, -24.0 + dx, -70.0 + dx, -120.0 + dx));
    }
    view! {
        <svg class="pointer-events-none absolute inset-0 hidden overflow-visible desk:block" width="614" height="640" viewBox="0 0 614 640" fill="none" aria-hidden="true">
            <defs>
                <filter id="glow" x="-20%" y="-20%" width="140%" height="140%">
                    <feGaussianBlur stdDeviation="3" />
                </filter>
            </defs>
            <g stroke="#E8553A" stroke-linecap="round">
                <g filter="url(#glow)" stroke-width="3" opacity="0.75">
                    for d in paths.iter() { <path d={d} /> }
                </g>
                <g stroke-width="0.8" opacity="0.9">
                    for d in paths.iter() { <path d={d} /> }
                </g>
            </g>
        </svg>
    }
}

#[component]
pub fn AgentTable() -> View {
    let rows = [
        ("/AGENTS.md", "conventions, file layout, commands"),
        ("/llms.txt", "index of every docs page as markdown"),
        ("/_rusty/routes.json", "live route table, methods, params"),
        ("rusty doctor --json", "build + health check, exit code 0/1"),
        ("Accept: text/markdown", "any page served as markdown"),
    ];
    view! {
        <section class="mt-16 rounded-md border border-line bg-panel/90 px-[22px] pt-5 pb-5 font-mono desk:mt-[78px]">
            <h2 class="mb-3 flex items-center gap-2.5 text-[10px] tracking-[0.2em] text-muted uppercase">
                <span class="size-1.5 bg-accent"></span>
                "For agents · machine-readable"
            </h2>
            <table class="block w-full text-left text-[12.5px] sm:table">
                <tbody class="block sm:table-row-group">
                    for (entry, what) in rows {
                        <tr class="block border-t border-line py-2 sm:table-row sm:py-0">
                            <td class="block pr-4 whitespace-nowrap text-accent sm:table-cell sm:py-[7px]">{entry}</td>
                            <td class="block text-muted sm:table-cell sm:py-[7px]">{what}</td>
                        </tr>
                    }
                </tbody>
            </table>
        </section>
    }
}

#[component]
pub fn DevPanel(manifest: &'static Manifest) -> View {
    let pages = manifest.pages().count();
    let apis = manifest.apis().count();
    let dev = rusty::dev_status();
    let changed_route = dev
        .as_ref()
        .and_then(|d| d.last_file.as_deref())
        .and_then(|f| manifest.route_for_file(f));
    let label = if dev.is_some() { "rusty dev · watching app/" } else { "rusty start · serving" };
    let footer = match dev.as_ref().and_then(|d| d.rebuild_ms) {
        Some(ms) => format!("{} routes · {apis} api · rebuilt in {ms} ms", pages + apis),
        None => format!("{} routes · {apis} api", pages + apis),
    };
    view! {
        <section class="mt-12 desk:absolute desk:top-[505px] desk:left-[288px] desk:mt-0 desk:w-[330px]">
            <div class="font-mono text-[10px] tracking-[0.2em] text-muted uppercase">{label}</div>
            <p class="mt-3 text-[20px] leading-snug font-light text-paper">
                {match dev.as_ref().and_then(|d| d.last_change.clone()) {
                    Some(change) => view! { {change} "." <br> },
                    None => view! { "Edit app/page.rs and save." <br> },
                }}
                if let Some(route) = changed_route {
                    "Route " <span class="text-accent">{route.path}</span> " is live."
                } else {
                    "This page reloads by itself."
                }
            </p>
            <div class="mt-5 font-mono text-[10px] tracking-[0.2em] text-faint uppercase">{footer}</div>
        </section>
    }
}
