//! Typed routes: the generated `routes` module, the route table `href!` reads, the
//! params-struct check (`RUSTY-E133`) and the link lint `rusty doctor` runs (`RUSTY-E134`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use crate::{err, BuildError, Kind, Route, Scan};

/// Where a route's items live in the generated `routes` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteName {
    /// Module path below `routes`: `["blog"]` for `/blog/[slug]`.
    pub modules: Vec<String>,
    /// The link function: `slug` (`home` for `/`).
    pub func: String,
    /// The params struct, for routes with parameters: `SlugParams`.
    pub params_struct: Option<String>,
}

impl RouteName {
    /// `routes::blog::slug`.
    pub fn func_path(&self) -> String {
        let mut p = vec!["routes".to_string()];
        p.extend(self.modules.iter().cloned());
        p.push(self.func.clone());
        p.join("::")
    }

    /// `routes::blog::SlugParams`.
    pub fn struct_path(&self) -> Option<String> {
        let s = self.params_struct.as_ref()?;
        let mut p = vec!["routes".to_string()];
        p.extend(self.modules.iter().cloned());
        p.push(s.clone());
        Some(p.join("::"))
    }
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "static", "struct", "trait", "true", "type", "unsafe", "use", "where", "while",
    "abstract", "become", "box", "do", "final", "gen", "macro", "override", "priv", "try",
    "typeof", "unsized", "virtual", "yield",
];

/// A Rust identifier for a URL segment: `about-us` → `about_us`, `404` → `_404`,
/// `type` → `r#type`, `self` → `self_`.
fn ident_for(segment: &str) -> String {
    let name = segment
        .strip_prefix(':')
        .or_else(|| segment.strip_prefix('*'))
        .unwrap_or(segment);
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    if s == "_" || matches!(s.as_str(), "self" | "super" | "crate" | "routes") {
        s.push('_');
    }
    s
}

fn raw(ident: &str) -> String {
    if KEYWORDS.contains(&ident) {
        format!("r#{ident}")
    } else {
        ident.to_string()
    }
}

fn camel(ident: &str) -> String {
    let mut out = String::new();
    let mut up = true;
    for c in ident.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'R');
    }
    out
}

fn segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|s| !s.is_empty()).collect()
}

/// The generated names of every route, in `scan.routes` order. A segment keeps one name in
/// a module (the link function and the submodule share it); static segments get the plain
/// name, and a dynamic segment that would clash gets a trailing `_`.
pub fn route_names(routes: &[Route]) -> Vec<RouteName> {
    // Child segments per module (module = the URL segments above it).
    let mut children: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
    for r in routes {
        let segs = segments(&r.path);
        for i in 0..segs.len() {
            let parent: Vec<String> = segs[..i].iter().map(|s| s.to_string()).collect();
            let list = children.entry(parent).or_default();
            if !list.iter().any(|s| s == segs[i]) {
                list.push(segs[i].to_string());
            }
        }
    }
    // Name each child: statics first so they keep the plain name.
    let mut names: BTreeMap<(Vec<String>, String), String> = BTreeMap::new();
    for (parent, list) in &children {
        let mut sorted = list.clone();
        sorted.sort_by_key(|s| (s.starts_with([':', '*']), s.clone()));
        let mut taken: Vec<String> = Vec::new();
        if parent.is_empty() {
            taken.push("home".into());
        }
        for seg in sorted {
            let mut name = ident_for(&seg);
            while taken.contains(&name) {
                name.push('_');
            }
            taken.push(name.clone());
            names.insert((parent.clone(), seg), name);
        }
    }
    routes
        .iter()
        .map(|r| {
            let segs = segments(&r.path);
            let mut modules = Vec::new();
            for i in 0..segs.len().saturating_sub(1) {
                let parent: Vec<String> = segs[..i].iter().map(|s| s.to_string()).collect();
                modules.push(names[&(parent, segs[i].to_string())].clone());
            }
            let func = match segs.last() {
                None => "home".to_string(),
                Some(last) => {
                    let parent: Vec<String> = segs[..segs.len() - 1]
                        .iter()
                        .map(|s| s.to_string())
                        .collect();
                    names[&(parent, last.to_string())].clone()
                }
            };
            let params_struct = (!r.params.is_empty()).then(|| format!("{}Params", camel(&func)));
            RouteName {
                modules,
                func,
                params_struct,
            }
        })
        .collect()
}

/// `RUSTY-E133`: a page whose argument is a generated params struct must take its own.
pub fn check_params_types(scan: &Scan) -> Result<(), BuildError> {
    let names = route_names(&scan.routes);
    for (route, name) in scan.routes.iter().zip(&names) {
        for (ty, line) in &route.params_types {
            let ok = name.params_struct.as_deref() == Some(ty.as_str());
            if ok {
                continue;
            }
            let expected = match name.struct_path() {
                Some(p) => format!("`crate::{p}`"),
                None => format!(
                    "no params struct (`{}` has no dynamic segments; take `req: &Request` or nothing)",
                    route.path
                ),
            };
            return Err(err(
                "RUSTY-E133",
                &route.file,
                *line,
                format!(
                    "`{ty}` is not the params struct of this route (`{}`); expected {expected}",
                    route.path
                ),
            ));
        }
    }
    Ok(())
}

/// The route table `href!` reads: one `<page|route> <pattern>` line per route.
pub fn route_table(scan: &Scan) -> String {
    let mut out = String::new();
    for r in &scan.routes {
        let kind = if r.kind == Kind::Page {
            "page"
        } else {
            "route"
        };
        let _ = writeln!(out, "{kind} {}", r.path);
    }
    out
}

#[derive(Default)]
struct Node {
    children: BTreeMap<String, Node>,
    items: String,
}

/// The `routes` module included by `rusty::routes!()`: a link function per route and a
/// params struct per dynamic route.
pub fn routes_module(scan: &Scan) -> String {
    let names = route_names(&scan.routes);
    let mut root = Node::default();
    for (route, name) in scan.routes.iter().zip(&names) {
        let mut node = &mut root;
        for m in &name.modules {
            node = node.children.entry(m.clone()).or_default();
        }
        write_items(&mut node.items, route, name);
    }
    let mut out = String::new();
    out.push_str(
        "/// Typed links to every page and API route in `app/` (generated by rusty-build).\n\
         ///\n\
         /// `routes::home()` is `/`, `routes::blog::slug(\"hi\")` is `/blog/hi`; route groups\n\
         /// are left out and every value is percent-encoded. See also `rusty::href!`.\n\
         #[allow(dead_code, unused_imports, clippy::all)]\npub mod routes {\n",
    );
    write_node(&mut out, &root, 1);
    out.push_str("}\n");
    out
}

fn write_node(out: &mut String, node: &Node, depth: usize) {
    let pad = "    ".repeat(depth);
    for line in node.items.lines() {
        if line.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "{pad}{line}");
        }
    }
    for (name, child) in &node.children {
        let _ = writeln!(out, "{pad}/// Routes below this segment.");
        let _ = writeln!(out, "{pad}pub mod {} {{", raw(name));
        write_node(out, child, depth + 1);
        let _ = writeln!(out, "{pad}}}");
    }
}

fn write_items(out: &mut String, route: &Route, name: &RouteName) {
    let segs = segments(&route.path);
    let func = raw(&name.func);
    let shown: Vec<String> = segs
        .iter()
        .map(|s| {
            if let Some(p) = s.strip_prefix(':') {
                format!("[{p}]")
            } else if let Some(p) = s.strip_prefix('*') {
                format!("[...{p}]")
            } else {
                s.to_string()
            }
        })
        .collect();
    let shown = format!("/{}", shown.join("/"));
    let mut args = Vec::new();
    let mut body = String::from("let mut buf = ::std::string::String::new();\n");
    let mut text = String::new();
    for s in &segs {
        text.push('/');
        if let Some(p) = s.strip_prefix(':') {
            let _ = writeln!(body, "buf.push_str({text:?});");
            text.clear();
            let arg = raw(&ident_for(p));
            args.push(format!("{arg}: impl ::std::fmt::Display"));
            let _ = writeln!(body, "::rusty::__private::href::seg(&mut buf, &{arg});");
        } else if let Some(p) = s.strip_prefix('*') {
            let _ = writeln!(body, "buf.push_str({text:?});");
            text.clear();
            let arg = raw(&ident_for(p));
            args.push(format!(
                "{arg}: impl ::std::iter::IntoIterator<Item = impl ::std::fmt::Display>"
            ));
            let _ = writeln!(body, "::rusty::__private::href::rest(&mut buf, {arg});");
        } else {
            text.push_str(s);
        }
    }
    if segs.is_empty() {
        text.push('/');
    }
    if !text.is_empty() {
        let _ = writeln!(body, "buf.push_str({text:?});");
    }
    // Page links keep the current locale (`/fr/about` while answering a French request).
    if route.kind == Kind::Page {
        body.push_str("::rusty::__private::href::finish_page(buf)\n");
    } else {
        body.push_str("::rusty::__private::href::finish(buf)\n");
    }
    let _ = writeln!(out, "/// `{shown}` ({}).", route.file);
    let _ = writeln!(
        out,
        "pub fn {func}({}) -> ::rusty::Href {{",
        args.join(", ")
    );
    for line in body.lines() {
        let _ = writeln!(out, "    {line}");
    }
    out.push_str("}\n\n");

    let Some(st) = &name.params_struct else {
        return;
    };
    let _ = writeln!(
        out,
        "/// The parameters of `{shown}`: take it as `page(params: {st})` instead of reading\n/// `req.param(..)`."
    );
    out.push_str("#[derive(Clone, Debug, PartialEq, Eq, Hash)]\n");
    let _ = writeln!(out, "pub struct {st} {{");
    let mut fields = Vec::new();
    let mut reads = Vec::new();
    for s in &segs {
        if let Some(p) = s.strip_prefix(':') {
            let f = raw(&ident_for(p));
            let _ = writeln!(
                out,
                "    /// `[{p}]`, percent-decoded.\n    pub {f}: ::std::string::String,"
            );
            reads.push(format!("{f}: ::rusty::__private::href::param(req, {p:?})?"));
            fields.push(format!("&self.{f}"));
        } else if let Some(p) = s.strip_prefix('*') {
            let f = raw(&ident_for(p));
            let _ = writeln!(
                out,
                "    /// `[...{p}]`: the segments, percent-decoded.\n    pub {f}: ::std::vec::Vec<::std::string::String>,"
            );
            reads.push(format!(
                "{f}: ::rusty::__private::href::param_rest(req, {p:?})?"
            ));
            fields.push(format!("&self.{f}"));
        }
    }
    out.push_str("}\n\n");
    let _ = writeln!(out, "impl<'a> ::rusty::FromRequest<'a> for {st} {{");
    let _ = writeln!(
        out,
        "    fn from_request(req: &'a ::rusty::Request) -> ::std::result::Result<Self, ::rusty::Error> {{"
    );
    let _ = writeln!(
        out,
        "        ::std::result::Result::Ok(Self {{ {} }})",
        reads.join(", ")
    );
    out.push_str("    }\n}\n\n");
    let _ = writeln!(out, "impl {st} {{");
    let _ = writeln!(out, "    /// The link to this route with these parameters.");
    let _ = writeln!(out, "    pub fn href(&self) -> ::rusty::Href {{");
    let _ = writeln!(out, "        {func}({})", fields.join(", "));
    out.push_str("    }\n}\n\n");
}

/// A raw string link that matches no route (a `RUSTY-E134` warning).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkLint {
    /// The file, relative to the project.
    pub file: String,
    /// 1-based line.
    pub line: usize,
    /// The link as written.
    pub href: String,
    /// The nearest route, if one is close.
    pub suggestion: Option<String>,
}

impl LinkLint {
    /// The warning text: `[RUSTY-E134] app/page.rs:3: href="/abuot" matches no route; …`.
    pub fn message(&self) -> String {
        let mut m = format!(
            "href=\"{}\" matches no route, public file or framework file",
            self.href
        );
        if let Some(s) = &self.suggestion {
            let _ = write!(m, "; did you mean `{s}`?");
        }
        m.push_str(" Use `href!(..)` to check links at compile time.");
        m
    }
}

/// Whether the concrete `path` (no query or fragment) is served by the app: a route, a
/// file in `public/`, or a framework file.
pub fn path_is_served(scan: &Scan, path: &str) -> bool {
    let trimmed = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    };
    if trimmed.starts_with("/_rusty/")
        || matches!(trimmed, "/llms.txt" | "/AGENTS.md" | "/favicon.ico")
    {
        return true;
    }
    let rel = trimmed.trim_start_matches('/');
    if scan
        .public
        .iter()
        .any(|p| p.strip_prefix("public/") == Some(rel))
    {
        return true;
    }
    let user = segments(trimmed);
    scan.routes.iter().any(|r| {
        let segs = segments(&r.path);
        let mut i = 0;
        for s in &segs {
            if s.starts_with('*') {
                return user.len() > i;
            }
            match user.get(i) {
                Some(u) if s.starts_with(':') || u == s => {}
                _ => return false,
            }
            i += 1;
        }
        i == user.len()
    })
}

/// Finds `href="/…"` string literals inside `view!` in every `.rs` file under `app/` and
/// `src/` that match no route, public file or framework file.
pub fn lint_links(root: &Path, scan: &Scan) -> Vec<LinkLint> {
    let mut files = Vec::new();
    for dir in ["app", "src"] {
        crate::walk_files(root, &root.join(dir), &mut files);
    }
    files.retain(|f| f.ends_with(".rs"));
    files.sort();
    let patterns: Vec<String> = scan.routes.iter().map(|r| r.path.clone()).collect();
    let mut out = Vec::new();
    for rel in files {
        let Ok(src) = std::fs::read_to_string(root.join(&rel)) else {
            continue;
        };
        let Ok(tokens) = src.parse::<proc_macro2::TokenStream>() else {
            continue;
        };
        let mut found = Vec::new();
        find_view_hrefs(tokens, false, &mut found);
        for (href, line) in found {
            if !href.starts_with('/') || href.starts_with("//") {
                continue;
            }
            let path = href.split(['?', '#']).next().unwrap_or("/");
            if path_is_served(scan, path) {
                continue;
            }
            let suggestion = nearest(path, &patterns);
            out.push(LinkLint {
                file: rel.clone(),
                line,
                href,
                suggestion,
            });
        }
    }
    out
}

/// The route closest to the concrete `path`, in folder syntax (`/blog/[slug]`). Dynamic
/// segments are filled from `path` before comparing, so `/blgo/hello` is close to `/blog/:slug`.
fn nearest(path: &str, patterns: &[String]) -> Option<String> {
    let user = segments(path);
    let mut best: Option<(usize, usize, String)> = None;
    for p in patterns {
        // Characters copied from `path` match by construction: the limit counts the rest.
        let mut filled = 0;
        let mut aligned = String::new();
        let mut shown = String::new();
        for (i, seg) in segments(p).iter().enumerate() {
            aligned.push('/');
            shown.push('/');
            if let Some(name) = seg.strip_prefix(':') {
                let v = user.get(i).copied().unwrap_or(seg);
                filled += v.len();
                aligned.push_str(v);
                shown.push_str(&format!("[{name}]"));
            } else if let Some(name) = seg.strip_prefix('*') {
                let rest = user.get(i..).map(|r| r.join("/")).unwrap_or_default();
                filled += rest.len();
                aligned.push_str(if rest.is_empty() { seg } else { &rest });
                shown.push_str(&format!("[...{name}]"));
            } else {
                aligned.push_str(seg);
                shown.push_str(seg);
            }
        }
        if aligned.is_empty() {
            aligned.push('/');
            shown.push('/');
        }
        let d = distance(path, &aligned);
        let limit = ((aligned.len() - filled) / 2).max(2);
        if d <= limit && best.as_ref().is_none_or(|(bd, _, _)| d < *bd) {
            best = Some((d, limit, shown));
        }
    }
    best.map(|(_, _, shown)| shown)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Collects `href = "…"` pairs (value, line) inside `view! { … }` invocations.
fn find_view_hrefs(
    tokens: proc_macro2::TokenStream,
    in_view: bool,
    out: &mut Vec<(String, usize)>,
) {
    use proc_macro2::TokenTree;
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    for (i, tt) in trees.iter().enumerate() {
        match tt {
            TokenTree::Group(g) => {
                // `view ! { … }`: the group right after `view` and `!`.
                let is_view = i >= 2
                    && matches!(&trees[i - 1], TokenTree::Punct(p) if p.as_char() == '!')
                    && matches!(&trees[i - 2], TokenTree::Ident(id) if id == "view");
                find_view_hrefs(g.stream(), in_view || is_view, out);
            }
            TokenTree::Ident(id) if in_view && id == "href" => {
                let (Some(TokenTree::Punct(eq)), Some(TokenTree::Literal(lit))) =
                    (trees.get(i + 1), trees.get(i + 2))
                else {
                    continue;
                };
                if eq.as_char() != '=' {
                    continue;
                }
                // `href=` must not be part of a longer name (`data-href`).
                if i >= 1 && matches!(&trees[i - 1], TokenTree::Punct(p) if p.as_char() == '-') {
                    continue;
                }
                if let Ok(syn::Lit::Str(s)) = syn::parse_str::<syn::Lit>(&lit.to_string()) {
                    out.push((s.value(), lit.span().start().line));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idents() {
        assert_eq!(ident_for("about-us"), "about_us");
        assert_eq!(ident_for("404"), "_404");
        assert_eq!(ident_for(":slug"), "slug");
        assert_eq!(ident_for("*rest"), "rest");
        assert_eq!(ident_for("self"), "self_");
        assert_eq!(raw("type"), "r#type");
        assert_eq!(camel("catch_all"), "CatchAll");
        assert_eq!(camel("_404"), "R404");
    }

    #[test]
    fn suggests_routes_for_concrete_paths() {
        let patterns: Vec<String> = ["/", "/api/hello", "/blog/:slug", "/docs/*rest"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            nearest("/blgo/hello", &patterns).as_deref(),
            Some("/blog/[slug]")
        );
        assert_eq!(
            nearest("/doc/a/b", &patterns).as_deref(),
            Some("/docs/[...rest]")
        );
        assert_eq!(
            nearest("/api/helo", &patterns).as_deref(),
            Some("/api/hello")
        );
        assert_eq!(nearest("/completely/unrelated/path", &patterns), None);
    }

    #[test]
    fn finds_view_hrefs() {
        let src = r#"
            fn a() -> View { view! { <a href="/x">"x"</a> <a data-href="/no">"n"</a> <a href={y}>"y"</a> } }
            const HREF: &str = "/not-in-view";
            fn b() { let href = "/also-not"; }
        "#;
        let mut out = Vec::new();
        find_view_hrefs(src.parse().unwrap(), false, &mut out);
        assert_eq!(out, vec![("/x".to_string(), 2)]);
    }
}
