//! The docs: Markdown files in `content/`, embedded at compile time (they ship inside
//! the Worker too) and rendered to HTML with pulldown-cmark.
//!
//! To add a doc: write `content/docs/<slug>.md` (starting with `# Title`), add a
//! [`Doc`] to [`DOCS`] and a line to `app/llms.txt`.

use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// One docs page.
pub struct Doc {
    /// The URL segment: `/docs/<slug>`, and the file `content/docs/<slug>.md`.
    pub slug: &'static str,
    /// The sidebar section it belongs to.
    pub section: &'static str,
    /// Its title (also the `<title>`).
    pub title: &'static str,
    /// One sentence for the docs index, `<meta name="description">` and `/llms.txt`.
    pub description: &'static str,
    /// The Markdown source.
    pub source: &'static str,
}

macro_rules! doc {
    ($slug:literal, $section:literal, $title:literal, $description:literal) => {
        Doc {
            slug: $slug,
            section: $section,
            title: $title,
            description: $description,
            source: include_str!(concat!("../content/docs/", $slug, ".md")),
        }
    };
}

/// Every docs page, in reading order.
pub const DOCS: &[Doc] = &[
    doc!("getting-started", "Start", "Getting started", "Install the rusty CLI, create an app, run it and make your first page."),
    doc!("routing", "Core", "Routing", "File-based routing: pages, layouts, dynamic and catch-all segments, groups, API routes, typed links checked at compile time (href!), 404 and error pages."),
    doc!("view", "Core", "view! and components", "The view! macro: quoted text, expressions, attributes, control flow, escaping and #[component]."),
    doc!("data-loading", "Core", "Data loading", "Async pages and layouts, reading the request, errors with ?, and API handlers."),
    doc!("metadata", "Core", "Metadata", "Titles, descriptions, canonical URLs and Open Graph and Twitter tags merged through the layout chain."),
    doc!("streaming", "Core", "Streaming", "Streaming SSR with <Suspense>: the shell first, slow sections later, correct without JavaScript."),
    doc!("caching", "Core", "Caching", "ISR-style page caching with REVALIDATE, on-demand revalidation and a data cache, native and on Workers."),
    doc!("cookies-and-sessions", "Core", "Cookies and sessions", "Cookies with secure defaults, signed and encrypted cookies, sessions in a cookie or the database, and Argon2id password hashing."),
    doc!("middleware", "Core", "Middleware", "app/middleware.rs runs before routes: auth gates, redirects, rewrites and response headers, with a MATCHER."),
    doc!("i18n", "Core", "Internationalization", "Locales in rusty.toml: every page under /{locale}/, locale detection, compile-time checked t! messages with plurals, and hreflang."),
    doc!("forms", "Core", "Forms and Server Actions", "Server Actions in page.rs: form and multipart parsing, uploads, field errors, 303 redirects, cross-site protection and no-reload submits."),
    doc!("navigation", "Core", "Navigation", "Client navigation by default: links swap pages in place, shared layouts and islands keep their state, prefetch on hover."),
    doc!("islands", "Core", "Islands", "Interactive components compiled to WebAssembly and hydrated in the browser."),
    doc!("js-islands", "Core", "JS islands and npm", "Browser npm packages with rusty add, bundled by a pinned esbuild and mounted with <JsIsland>."),
    doc!("images", "Build", "Images", "<Image> with srcset, lazy loading and blurred previews, the /_rusty/image optimizer (AVIF, WebP), copies at build time and Open Graph images from view!."),
    doc!("styling", "Build", "Styling with Tailwind", "Tailwind v4 through the pinned standalone CLI: tokens, fonts, the desk: breakpoint and matching a site's look."),
    doc!("database", "Build", "Database", "rusty::db: one async API over SQLite natively and Cloudflare D1 on Workers, with plain SQL migrations."),
    doc!("testing", "Build", "Testing", "rusty::test: in-process requests with a cookie jar and CSRF, assertions, CSS selectors, snapshots, a fresh database per test, and rusty test."),
    doc!("static-export", "Build", "Static generation", "generate_static_params, prerendering at build time and rusty build --static: the whole app as plain files for any static host."),
    doc!("deploying", "Build", "Deploying", "Ship to Fredrin hosting on Cloudflare Workers, or run the native server in Docker."),
    doc!("agent-tooling", "Agents", "Agent tooling", "AGENTS.md, /llms.txt, /_rusty/routes.json, Markdown responses, rusty doctor --json and coded diagnostics."),
    doc!("error-index", "Agents", "Error index", "Every RUSTY-* error code with what it means and how to fix it."),
    doc!("benchmarks", "Project", "Benchmarks", "Rusty vs Next.js on the same five pages: requests per second, latency, memory, CPU, cold start and bytes shipped, with the method."),
];

/// The sidebar sections, in order.
pub const SECTIONS: &[&str] = &["Start", "Core", "Build", "Agents", "Project"];

/// The changelog, newest first.
pub const CHANGELOG: &str = include_str!("../content/changelog.md");

/// The error table generated by build.rs from `rusty_build::errors::ERRORS`.
const ERROR_TABLE: &str = include_str!(concat!(env!("OUT_DIR"), "/error_table.md"));

/// The latest benchmark tables, written by `bench/run.sh` (bench/harness.mjs).
const BENCH_RESULTS: &str = include_str!("../../bench/results/latest.md");

/// The latest dev-loop timings, written by `bench/devloop.mjs`.
const DEVLOOP_RESULTS: &str = include_str!("../../bench/results/devloop.md");

/// What builds cost, written by `bench/build.mjs`.
const BUILD_RESULTS: &str = include_str!("../../bench/results/build.md");

/// The doc at `/docs/<slug>`.
pub fn doc(slug: &str) -> Option<&'static Doc> {
    DOCS.iter().find(|d| d.slug == slug)
}

/// The docs before and after `slug` in reading order.
pub fn neighbours(slug: &str) -> (Option<&'static Doc>, Option<&'static Doc>) {
    let Some(i) = DOCS.iter().position(|d| d.slug == slug) else {
        return (None, None);
    };
    (i.checked_sub(1).map(|p| &DOCS[p]), DOCS.get(i + 1))
}

impl Doc {
    /// The page body as HTML. `<!-- error-table -->` in the source becomes the table of
    /// every error code, `<!-- bench-results -->` the latest benchmark tables,
    /// `<!-- devloop-results -->` the dev-loop timings and `<!-- build-results -->` the build cost.
    pub fn html(&self) -> String {
        markdown_to_html(
            &self
                .source
                .replace("<!-- error-table -->", ERROR_TABLE)
                .replace("<!-- bench-results -->", BENCH_RESULTS)
                .replace("<!-- devloop-results -->", DEVLOOP_RESULTS)
                .replace("<!-- build-results -->", BUILD_RESULTS),
        )
    }
}

/// A `##` heading of a Markdown document, for an "On this page" list.
pub struct Heading {
    pub id: String,
    pub text: String,
}

/// The level-2 headings of `source`, with the ids [`markdown_to_html`] gives them.
pub fn headings(source: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for event in Parser::new_ext(source, options()) {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            }) => current = Some(String::new()),
            Event::Text(t) | Event::Code(t) => {
                if let Some(text) = current.as_mut() {
                    text.push_str(&t);
                }
            }
            Event::End(TagEnd::Heading(HeadingLevel::H2)) => {
                if let Some(text) = current.take() {
                    out.push(Heading {
                        id: slugify(&text),
                        text,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES
}

/// Renders our own committed Markdown to HTML. Headings get ids (`## Dynamic segments` →
/// `id="dynamic-segments"`) so sections can be linked.
pub fn markdown_to_html(source: &str) -> String {
    let mut events: Vec<Event> = Parser::new_ext(source, options()).collect();
    let mut i = 0;
    while i < events.len() {
        if let Event::Start(Tag::Heading { id: None, .. }) = &events[i] {
            let mut text = String::new();
            for e in &events[i + 1..] {
                match e {
                    Event::Text(t) | Event::Code(t) => text.push_str(t),
                    Event::End(TagEnd::Heading(_)) => break,
                    _ => {}
                }
            }
            if let Event::Start(Tag::Heading { id, .. }) = &mut events[i] {
                *id = Some(CowStr::from(slugify(&text)));
            }
        }
        i += 1;
    }
    let mut html = String::with_capacity(source.len() * 2);
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    html
}

/// `"view! and #[component]"` → `"view-and-component"`.
pub fn slugify(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// One starter template in the gallery.
pub struct Template {
    pub name: &'static str,
    pub command: &'static str,
    pub summary: &'static str,
    /// What `rusty new` puts in the project.
    pub files: &'static [&'static str],
    pub features: &'static [&'static str],
    /// Whether `rusty new --template <name>` ships it today.
    pub available: bool,
}

pub const TEMPLATES: &[Template] = &[
    Template {
        name: "minimal",
        command: "rusty new my-app",
        summary: "The default. One page, one layout, the global CSS, an example API route and island, plus a Hello World page at /.",
        files: &["app/layout.rs", "app/page.rs", "app/globals.css", "app/api/hello/route.rs", "src/components.rs", "Dockerfile", "AGENTS.md"],
        features: &["File routing", "Tailwind v4", "API route", "Workers-ready"],
        available: true,
    },
    Template {
        name: "blog",
        command: "rusty new my-blog --template blog",
        summary: "Markdown posts, an index page and [slug] routes, with per-post metadata and Open Graph tags.",
        files: &["app/page.rs", "app/blog/[slug]/page.rs", "content/posts/*.md", "src/posts.rs", "src/markdown.rs"],
        features: &["[slug] routes", "Markdown", "Metadata"],
        available: true,
    },
    Template {
        name: "api-sqlite",
        command: "rusty new my-api --template api-sqlite",
        summary: "Route handlers plus a page backed by SQLite through rusty::db: SQLite natively, D1 on Workers, with migrations.",
        files: &["app/api/items/route.rs", "app/api/items/[id]/route.rs", "app/page.rs", "src/items.rs", "migrations/0001_init.sql"],
        features: &["rusty::db", "Migrations", "D1"],
        available: true,
    },
    Template {
        name: "i18n",
        command: "rusty new my-site --template i18n",
        summary: "English at / and French at /fr: locales in rusty.toml, messages read with a compile-time checked t!, hreflang tags and a language switcher.",
        files: &["rusty.toml", "messages/en.toml", "messages/fr.toml", "app/layout.rs", "app/page.rs", "app/about/page.rs"],
        features: &["Locales", "t! messages", "hreflang"],
        available: true,
    },
];
