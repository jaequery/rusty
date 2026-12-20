//! The home page's sections. The hero diagram is this site's own route table
//! (`req.manifest()`): the files in `site/app/` on the left, the URLs they serve on the
//! right, joined by the glowing strands of the welcome page.

use rusty::prelude::*;
use rusty::{Manifest, RouteInfo};

use crate::chrome::Label;

/// One line of the file tree.
#[derive(Clone)]
pub struct Row {
    pub depth: usize,
    pub label: String,
    pub is_dir: bool,
    /// The file this row stands for (`app/page.rs`), for files.
    pub file: Option<String>,
    /// A page.rs or route.rs: highlighted, and joined to its route.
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
}

/// The `.rs` files under `app/` as tree rows (CSS and text files are left out).
pub fn tree_rows(manifest: &Manifest) -> Vec<Row> {
    let mut root = Dir::default();
    for f in manifest.files.iter().filter(|f| f.ends_with(".rs")) {
        let parts: Vec<&str> = f.split('/').skip(1).collect();
        root.insert(&parts);
    }
    let mut rows = vec![Row {
        depth: 0,
        label: "app/".into(),
        is_dir: true,
        file: None,
        is_route: false,
    }];
    push_dir(&mut rows, &root, "app", 1);
    rows
}

fn push_dir(rows: &mut Vec<Row>, dir: &Dir, path: &str, depth: usize) {
    for f in &dir.files {
        rows.push(Row {
            depth,
            label: f.clone(),
            is_dir: false,
            is_route: f == "page.rs" || f == "route.rs",
            file: Some(format!("{path}/{f}")),
        });
    }
    for (name, sub) in &dir.dirs {
        // Collapse a folder holding only page.rs into one row: "changelog/page.rs".
        if sub.dirs.is_empty() && sub.files.len() == 1 {
            let f = &sub.files[0];
            rows.push(Row {
                depth,
                label: format!("{name}/{f}"),
                is_dir: false,
                is_route: f == "page.rs" || f == "route.rs",
                file: Some(format!("{path}/{name}/{f}")),
            });
            continue;
        }
        rows.push(Row {
            depth,
            label: format!("{name}/"),
            is_dir: true,
            file: None,
            is_route: false,
        });
        push_dir(rows, sub, &format!("{path}/{name}"), depth + 1);
    }
}

// Geometry shared by the tree, the route list and the strands (desktop layout, px).
const TREE_WIDTH: f32 = 268.0;
const TREE_FIRST_ROW: f32 = 50.0;
const ROW_HEIGHT: f32 = 30.0;
const ROUTES_LEFT: f32 = 426.0;
const ROUTES_TOP: f32 = 96.0;
const ROUTE_STEP: f32 = 52.0;

#[component]
pub fn Hero() -> View {
    view! {
        <section>
            <Label text="A web framework for Rust · built for agents" />
            <h1 class="mt-8 text-[clamp(3rem,7vw,4.6rem)] leading-[0.92] font-normal tracking-[-0.025em] uppercase">
                "Files in."<br>"Routes out."<br><span class="text-accent">"Rust all"</span><br><span class="text-accent">"the way."</span>
            </h1>
            <p class="mt-10 max-w-[28rem] text-[16px] leading-relaxed text-muted">
                "Rusty is a Next.js-style framework where pages are Rust functions that return "
                <code class="font-mono text-[0.85em] text-accent">"view!"</code>
                " markup, rendered on the server. Drop a file in "
                <code class="font-mono text-[0.85em] text-accent">"app/"</code>
                " and the route is live."
            </p>
            <p class="mt-3 max-w-[28rem] text-[16px] leading-relaxed font-medium text-paper">
                "Native server or Cloudflare Workers. Tailwind v4 built in. Every page readable by agents."
            </p>
            <div class="mt-9 flex flex-wrap items-center gap-8">
                <a href="/docs/getting-started" class="border-b border-paper pb-1 text-[22px] font-light uppercase tracking-tight hover:border-accent hover:text-accent">
                    "Get started"
                </a>
                <a href="/docs" class="text-[15px] text-muted hover:text-paper">"Read the docs"</a>
            </div>
            <div class="mt-10 inline-flex items-center gap-4 rounded-md border border-line bg-panel/90 px-4 py-3 font-mono text-[13px]">
                <span class="text-faint">"$"</span>
                <span class="text-paper">"rusty new my-app && cd my-app && rusty dev"</span>
            </div>
        </section>
    }
}

#[component]
pub fn FileTree(rows: Vec<Row>) -> View {
    view! {
        <div class="relative z-10 w-full rounded-md border border-line bg-panel/95 px-9 pt-[18px] pb-6 font-mono text-[14px] desk:w-[268px]">
            <div class="mb-3 h-5 text-[10px] tracking-[0.2em] text-faint uppercase">"site/ · this website"</div>
            <ul>
                for row in rows.iter() {
                    <li
                        class={if row.is_route { "h-[30px] leading-[30px] whitespace-nowrap text-accent" } else { "h-[30px] leading-[30px] whitespace-nowrap text-paper/85" }}
                        style={format!("padding-left: {}rem", row.depth as f32 * 1.2)}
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
        <div class="relative z-10 w-full desk:absolute desk:top-[66px] desk:right-0 desk:w-[188px]">
            <div class="mb-2 flex h-5 items-center gap-2 font-mono text-[10px] tracking-[0.2em] text-muted uppercase">
                <span class="size-1.5 bg-accent"></span>
                "Live routes"
            </div>
            <ul class="flex flex-col gap-3 desk:gap-5">
                for route in routes.iter() {
                    <li class="flex h-8 items-center justify-between rounded border border-line bg-panel px-3 font-mono text-[13px]">
                        <a href={if route.params.is_empty() { route.path.to_string() } else { "/docs/routing".to_string() }} class="truncate text-paper hover:text-accent">
                            {route.path}
                        </a>
                        <span class="text-[10px] text-accent">"200"</span>
                    </li>
                }
            </ul>
        </div>
    }
}

/// Glowing strands from each page file in the tree to its route. Inline SVG, desktop only.
#[component]
pub fn Strands(rows: Vec<Row>, routes: Vec<RouteInfo>) -> View {
    let mut paths = Vec::new();
    for (j, route) in routes.iter().enumerate() {
        let Some(k) = rows
            .iter()
            .position(|r| r.file.as_deref() == Some(route.file))
        else {
            continue;
        };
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
    // A loose bundle running from the tree down towards the next section.
    for dx in [0.0f32, 5.0, 10.0] {
        paths.push(format!(
            "M{},300 C{},380 {},450 {},560",
            4.0 + dx,
            -30.0 + dx,
            -90.0 + dx,
            -150.0 + dx
        ));
    }
    view! {
        <svg class="pointer-events-none absolute inset-0 hidden overflow-visible desk:block" width="614" height="600" viewBox="0 0 614 600" fill="none" aria-hidden="true">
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

/// The caption under the diagram: real counts from the route table.
#[component]
pub fn SiteCaption(manifest: &'static Manifest) -> View {
    let pages = manifest.pages().count();
    let layouts = manifest
        .files
        .iter()
        .filter(|f| f.ends_with("layout.rs"))
        .count();
    view! {
        <section class="mt-12 desk:absolute desk:top-[470px] desk:left-[310px] desk:mt-0 desk:w-[300px]">
            <div class="font-mono text-[10px] tracking-[0.2em] text-muted uppercase">"This site is a Rusty app"</div>
            <p class="mt-3 text-[20px] leading-snug font-light text-paper">
                "The tree and routes above are read from its own route table, live."
            </p>
            <div class="mt-5 font-mono text-[10px] tracking-[0.2em] text-faint uppercase">
                {format!("{pages} pages · {layouts} layouts · rendered on the server")}
            </div>
        </section>
    }
}

/// "How it works": four numbered features with a code sample each.
#[component]
pub fn Features() -> View {
    let items = [
        (
            "01",
            "Pages are functions",
            "A page is a Rust function, sync or async, that returns view! markup. Text is quoted, expressions are escaped, components are plain functions.",
            "// app/blog/[slug]/page.rs\npub async fn page(req: &Request) -> Result<View> {\n    let post = load(req.param(\"slug\")).await?;\n    Ok(view! { <h1>{post.title}</h1> })\n}",
            "/docs/view",
        ),
        (
            "02",
            "Folders are URLs",
            "page.rs, layout.rs, [slug], [...rest], (groups), route.rs for APIs, not_found.rs and error.rs. The build checks every signature.",
            "app/\n  layout.rs           wraps everything\n  blog/[slug]/page.rs → /blog/:slug\n  api/notes/route.rs  → GET, POST\n  not_found.rs        → 404",
            "/docs/routing",
        ),
        (
            "03",
            "Streams by default",
            "Wrap a slow section in <Suspense>. The shell goes out at once, sections follow as their data lands, and it still works with JavaScript off.",
            "<Suspense fallback={view! { <p>\"Loading…\"</p> }}>\n    <Stats stats={load_stats().await?} />\n</Suspense>",
            "/docs/streaming",
        ),
        (
            "04",
            "Runs where you ship",
            "The same app runs on a tokio server for rusty dev and Docker, or compiles to WebAssembly for Cloudflare Workers, with D1 as rusty::db.",
            "$ rusty build --target workers\nrusty: built .rusty/workers/build/index.js\nrusty: wrote wrangler.jsonc (D1 bound as DB)",
            "/docs/deploying",
        ),
    ];
    view! {
        <section class="mt-40">
            <Label text="How it works" />
            <h2 class="mt-6 max-w-[40rem] text-[clamp(2rem,4.5vw,3rem)] leading-[0.95] tracking-[-0.02em] uppercase">
                "Next.js ideas." <br> "Rust guarantees."
            </h2>
            <div class="mt-14 grid gap-px overflow-hidden rounded-md border border-line bg-line desk:grid-cols-2">
                for (n, title, text, code, href) in items {
                    <a href={href} class="group flex flex-col bg-ink p-8 hover:bg-panel">
                        <div class="font-mono text-[11px] tracking-[0.14em] text-faint uppercase">
                            <span class="text-accent">{n}</span> " · " {title}
                        </div>
                        <p class="mt-4 max-w-[30rem] text-[15px] leading-relaxed text-muted">{text}</p>
                        <pre class="mt-6 overflow-x-auto rounded border border-line bg-panel px-4 py-3 font-mono text-[12.5px] leading-relaxed text-paper/90">{code}</pre>
                        <span class="mt-5 font-mono text-[11px] tracking-[0.14em] text-paper uppercase group-hover:text-accent">"Read →"</span>
                    </a>
                }
            </div>
        </section>
    }
}

/// The machine-readable entry points, as on the welcome page.
#[component]
pub fn AgentTable() -> View {
    let rows = [
        (
            "/AGENTS.md",
            "conventions, file layout, commands, error index",
        ),
        ("/llms.txt", "index of every page and doc"),
        ("/_rusty/routes.json", "live route table, methods, params"),
        ("rusty doctor --json", "build + health check, exit code 0/1"),
        (
            "rusty dev --json",
            "NDJSON build events with coded diagnostics",
        ),
        ("Accept: text/markdown", "any page served as markdown"),
    ];
    view! {
        <section class="mt-32 grid gap-12 desk:grid-cols-[minmax(0,1fr)_560px] desk:items-start">
            <div>
                <Label text="Built for agents" />
                <h2 class="mt-6 text-[clamp(2rem,4.5vw,3rem)] leading-[0.95] tracking-[-0.02em] uppercase">
                    "Agents read it." <br> "Agents drive it."
                </h2>
                <p class="mt-8 max-w-[28rem] text-[15px] leading-relaxed text-muted">
                    "Every Rusty app ships its own AGENTS.md, a route table and an llms.txt index. Errors carry stable "
                    <code class="font-mono text-[0.85em] text-accent">"RUSTY-E0xx"</code>
                    " codes with the file, the line and a fix. Ask this page for Markdown and you get Markdown."
                </p>
                <a href="/docs/agent-tooling" class="mt-8 inline-block border-b border-paper pb-1 text-[18px] font-light uppercase tracking-tight hover:border-accent hover:text-accent">
                    "Agent tooling"
                </a>
            </div>
            <div class="rounded-md border border-line bg-panel/90 px-[22px] pt-5 pb-5 font-mono">
                <h3 class="mb-3 flex items-center gap-2.5 text-[10px] tracking-[0.2em] text-muted uppercase">
                    <span class="size-1.5 bg-accent"></span>
                    "For agents · machine-readable"
                </h3>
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
            </div>
        </section>
    }
}

/// The closing call to action.
#[component]
pub fn Closing() -> View {
    view! {
        <section class="relative mt-40 overflow-hidden rounded-md border border-line bg-panel/80 px-8 py-16 desk:px-14">
            <div class="pointer-events-none absolute -top-24 -right-24 size-[360px] rounded-full bg-accent/15 blur-[90px]"></div>
            <div class="relative">
                <Label text="Start in a minute" />
                <h2 class="mt-6 text-[clamp(2.25rem,5vw,3.6rem)] leading-[0.92] tracking-[-0.02em] uppercase">
                    "Add a file." <br> "Watch the route appear."
                </h2>
                <div class="mt-10 flex flex-wrap items-center gap-8">
                    <a href="/docs/getting-started" class="border-b border-paper pb-1 text-[22px] font-light uppercase tracking-tight hover:border-accent hover:text-accent">
                        "Get started"
                    </a>
                    <a href="/templates" class="text-[15px] text-muted hover:text-paper">"Browse templates"</a>
                </div>
            </div>
        </section>
    }
}
