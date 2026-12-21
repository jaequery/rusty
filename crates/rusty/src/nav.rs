//! Client navigation: same-site links swap the page in place instead of reloading it.
//!
//! The server side is three pieces, all runtime-agnostic:
//!
//! * **Layout boundaries.** The generated layout chain wraps the children of every
//!   `layout.rs` in comment markers:
//!
//!   ```html
//!   <!--rusty-layout:app/blog/layout.rs:3f1c…-->…children…<!--/rusty-layout:app/blog/layout.rs:3f1c…-->
//!   ```
//!
//!   The hash covers the layout's own markup (its output without the children). Two
//!   pages whose layout renders the same markup share that boundary, and the client keeps
//!   it (with its islands and their state); a layout that renders differently (an active
//!   nav link, other props) gets a different hash and is replaced.
//! * **The script.** [`App`](crate::App) adds `<script type="module" src="/_rusty/nav.js?v=…"
//!   data-rusty-nav>` before `</body>` of every HTML page, and serves that file (`nav.js`
//!   next to this module). `App::spa(false)` turns both off.
//! * **Navigation requests.** The client fetches the next page with `x-rusty-nav: 1`. Those
//!   requests are rendered buffered ([`crate::wants_buffered`]): `<Suspense>` sections are
//!   resolved in place, so the swapped-in HTML is complete.
//!
//! The client then swaps the region below the deepest boundary both pages share, syncs
//! `<head>`, and updates history. With JavaScript off, nothing changes: links are links.

use crate::http::{Request, Response};
use crate::island::IslandAssets;
use crate::view::View;

/// The request header the client sends when it fetches a page to swap in.
pub const NAV_HEADER: &str = "x-rusty-nav";

/// Where [`App`](crate::App) serves the client navigation runtime.
pub const NAV_SCRIPT_PATH: &str = "/_rusty/nav.js";

/// The client runtime (plain JavaScript, no build step).
const NAV_JS: &str = include_str!("nav.js");

/// FNV-1a over the runtime: the `?v=` that makes its URL change with its content.
const NAV_VERSION: u64 = fnv1a(NAV_JS.as_bytes(), 0xcbf2_9ce4_8422_2325);

const fn fnv1a(bytes: &[u8], mut hash: u64) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

/// The `<script>` tag that loads the runtime.
pub(crate) fn script_tag() -> String {
    format!("<script type=\"module\" src=\"{NAV_SCRIPT_PATH}?v={NAV_VERSION:016x}\" data-rusty-nav></script>")
}

/// `GET /_rusty/nav.js`: the runtime, cached forever when asked for by version.
pub(crate) fn serve(req: &Request) -> Response {
    let cache = if req.query_param("v").is_some() {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Response::new(200)
        .header("content-type", "text/javascript; charset=utf-8")
        .header("cache-control", cache)
        .body(served_js())
}

/// The runtime as served: comment lines and indentation dropped (it is plain JS written
/// for that: no comments after code on a line, no line that starts inside a string).
fn served_js() -> &'static str {
    static JS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    JS.get_or_init(|| {
        let mut out = String::with_capacity(NAV_JS.len());
        for line in NAV_JS.lines().map(str::trim) {
            let comment = line.starts_with("//")
                || line.starts_with("/*")
                || line.starts_with("* ")
                || line == "*"
                || line.starts_with("*/");
            if !line.is_empty() && !comment {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    })
}

/// Whether `req` is a client navigation (`x-rusty-nav: 1`).
pub(crate) fn is_nav(req: &Request) -> bool {
    req.header_untracked(NAV_HEADER).is_some_and(|v| v == "1")
}

/// The scripts a complete HTML page may get before `</body>`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scripts {
    /// The islands loader, for pages that render a `<rusty-island>`.
    pub(crate) islands: Option<IslandAssets>,
    /// The bundled JS modules, for the JS islands loader on pages that render a `<rusty-js>`.
    pub(crate) js: &'static [crate::js::JsModule],
    /// The client navigation runtime, for every page.
    pub(crate) nav: bool,
}

impl Scripts {
    /// The scripts to add to a page; `has_island` / `has_js` say whether it rendered an
    /// island / a JS island.
    pub(crate) fn tail(&self, has_island: bool, has_js: bool) -> String {
        let mut out = String::new();
        if let Some(assets) = self.islands.as_ref().filter(|_| has_island) {
            out.push_str(&crate::island::loader_script(assets));
        }
        if has_js {
            out.push_str(&crate::js::loader_script(self.js));
        }
        if self.nav {
            out.push_str(&script_tag());
        }
        out
    }

    /// Adds the scripts to a complete page: before the last `</body>`, else at the end.
    pub(crate) fn inject(&self, html: &mut String) {
        let tail = self.tail(
            html.contains("<rusty-island"),
            html.contains(crate::js::MARKER),
        );
        if tail.is_empty() {
            return;
        }
        match html.rfind("</body>") {
            Some(i) => html.insert_str(i, &tail),
            None => html.push_str(&tail),
        }
    }
}

const OPEN: &str = "<!--rusty-layout:";
const CLOSE: &str = "<!--/rusty-layout:";

/// Wraps the children passed to `file`'s `layout()` in its boundary markers. Called by
/// the generated layout chain, followed by [`layout_close`].
#[doc(hidden)]
pub fn layout_open(file: &'static str, children: View) -> View {
    let children = children.into_string();
    let mut out = String::with_capacity(children.len() + 2 * (file.len() + 24));
    out.push_str(OPEN);
    out.push_str(file);
    out.push_str("-->");
    out.push_str(&children);
    out.push_str(CLOSE);
    out.push_str(file);
    out.push_str("-->");
    View::from_trusted_html(out)
}

/// Stamps `file`'s boundary markers in the layout's output with the hash of the layout's
/// own markup (the output without the children). A layout that did not render its
/// children has no boundary, and the output is returned as is.
#[doc(hidden)]
pub fn layout_close(file: &'static str, view: View) -> View {
    let mut html = view.into_string();
    let open = format!("{OPEN}{file}-->");
    let close = format!("{CLOSE}{file}-->");
    let Some(start) = html.find(&open) else {
        return View::from_trusted_html(html);
    };
    let Some(end) = html[start..].find(&close).map(|i| start + i) else {
        return View::from_trusted_html(html);
    };
    let mut hash = fnv1a(file.as_bytes(), 0xcbf2_9ce4_8422_2325);
    hash = fnv1a(&html.as_bytes()[..start], hash);
    hash = fnv1a(&html.as_bytes()[end + close.len()..], hash);
    let stamp = |prefix: &str| format!("{prefix}{file}:{hash:016x}-->");
    html.replace_range(end..end + close.len(), &stamp(CLOSE));
    html.replace_range(start..start + open.len(), &stamp(OPEN));
    View::from_trusted_html(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(nav: &str, children: View) -> View {
        View::from_trusted_html(format!(
            "<nav>{nav}</nav><main>{}</main>",
            children.as_str()
        ))
    }

    fn render(nav: &str, page: &str) -> String {
        let file = "app/layout.rs";
        let children = layout_open(file, View::from_trusted_html(page.to_string()));
        layout_close(file, layout(nav, children)).into_string()
    }

    #[test]
    fn markers_depend_on_the_layout_markup_only() {
        let a = render("home", "<h1>A</h1>");
        let b = render("home", "<h1>B</h1>");
        let c = render("blog", "<h1>A</h1>");
        let marker = |s: &str| s[s.find(OPEN).unwrap()..s.find("-->").unwrap()].to_string();
        assert_eq!(marker(&a), marker(&b), "same layout markup, same boundary");
        assert_ne!(
            marker(&a),
            marker(&c),
            "different layout markup, new boundary"
        );
        assert!(a.contains("<main><!--rusty-layout:app/layout.rs:"), "{a}");
        assert!(
            a.contains("<h1>A</h1><!--/rusty-layout:app/layout.rs:"),
            "{a}"
        );
    }

    #[test]
    fn a_layout_without_children_has_no_boundary() {
        let file = "app/layout.rs";
        let _ = layout_open(file, View::from_trusted_html("x".into()));
        let out = layout_close(file, View::from_trusted_html("<p>no children</p>".into()));
        assert_eq!(out.as_str(), "<p>no children</p>");
    }

    #[test]
    fn served_runtime_has_no_comment_lines() {
        let js = served_js();
        assert!(js.contains("x-rusty-nav"), "{js}");
        assert!(js
            .lines()
            .all(|l| !l.starts_with("//") && !l.starts_with('*')));
        assert!(js.len() < NAV_JS.len());
    }

    #[test]
    fn scripts_go_before_body() {
        let mut html = "<html><body><p>x</p></body></html>".to_string();
        Scripts {
            islands: None,
            js: &[],
            nav: true,
        }
        .inject(&mut html);
        assert!(
            html.ends_with("data-rusty-nav></script></body></html>"),
            "{html}"
        );
        let mut off = "<html><body></body></html>".to_string();
        Scripts::default().inject(&mut off);
        assert_eq!(off, "<html><body></body></html>");
    }
}
