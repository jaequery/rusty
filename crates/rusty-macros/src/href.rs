//! `href!`: a link checked at compile time against the app's route table.
//!
//! `rusty-build` writes the table to `$OUT_DIR/rusty_routes.txt` (one `<kind> <pattern>`
//! line per page or API route, patterns in the router syntax `/blog/:slug`). The macro runs
//! inside rustc while the app crate compiles, so it reads that file through the `OUT_DIR`
//! cargo sets for crates with a build script. `RUSTY_ROUTES_TABLE` (a file path) overrides
//! it, for crates compiled without the app's build script (UI tests, the islands crate).

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Expr, Ident, LitStr, Token};

/// The name of the table file in `OUT_DIR`.
pub const TABLE_FILE: &str = "rusty_routes.txt";

struct Arg {
    name: Ident,
    value: Expr,
}

struct Input {
    path: LitStr,
    args: Vec<Arg>,
}

impl Parse for Input {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.is_empty() {
            return Err(input.error(
                "[RUSTY-E132] href! takes a path: `href!(\"/about\")` or `href!(\"/blog/[slug]\", slug = post.slug)`",
            ));
        }
        let path: LitStr = input.parse().map_err(|e| {
            syn::Error::new(
                e.span(),
                "[RUSTY-E132] href! takes a string literal path first: `href!(\"/blog/[slug]\", slug = post.slug)`",
            )
        })?;
        let mut args = Vec::new();
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let name: Ident = input.parse().map_err(|e| {
                syn::Error::new(
                    e.span(),
                    "[RUSTY-E132] expected `name = value` (or a variable named like the parameter)",
                )
            })?;
            let value = if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                input.parse::<Expr>()?
            } else {
                // Shorthand: `href!("/blog/[slug]", slug)` passes the variable `slug`.
                syn::parse_quote_spanned!(name.span()=> #name)
            };
            args.push(Arg { name, value });
        }
        Ok(Input { path, args })
    }
}

/// One segment of a route pattern from the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteSeg {
    Static(String),
    Param(String),
    Rest(String),
}

/// One route of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRoute {
    pub segs: Vec<RouteSeg>,
}

impl TableRoute {
    /// The pattern in folder syntax: `/blog/[slug]`, `/docs/[...rest]`.
    pub fn display(&self) -> String {
        if self.segs.is_empty() {
            return "/".into();
        }
        let mut out = String::new();
        for s in &self.segs {
            out.push('/');
            match s {
                RouteSeg::Static(t) => out.push_str(t),
                RouteSeg::Param(p) => out.push_str(&format!("[{p}]")),
                RouteSeg::Rest(p) => out.push_str(&format!("[...{p}]")),
            }
        }
        out
    }

    fn params(&self) -> Vec<&str> {
        self.segs
            .iter()
            .filter_map(|s| match s {
                RouteSeg::Param(p) | RouteSeg::Rest(p) => Some(p.as_str()),
                RouteSeg::Static(_) => None,
            })
            .collect()
    }
}

/// Parses the table file: `page /blog/:slug` per line.
pub fn parse_table(text: &str) -> Vec<TableRoute> {
    text.lines()
        .filter_map(|line| {
            let pattern = line.split_whitespace().nth(1)?;
            let segs = pattern
                .split('/')
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if let Some(p) = s.strip_prefix(':') {
                        RouteSeg::Param(p.into())
                    } else if let Some(p) = s.strip_prefix('*') {
                        RouteSeg::Rest(p.into())
                    } else {
                        RouteSeg::Static(s.into())
                    }
                })
                .collect();
            Some(TableRoute { segs })
        })
        .collect()
}

/// A segment the user wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UserSeg {
    /// Literal text (a static segment, or a concrete value for a dynamic one).
    Text(String),
    /// `[name]`
    Param(String),
    /// `[...name]`
    Rest(String),
}

/// Splits `/blog/[slug]?x=1#top` into segments, the query (with `?`) and the fragment
/// (with `#`).
pub fn split_path(path: &str) -> Result<(Vec<UserSeg>, String, String), String> {
    if !path.starts_with('/') || path.starts_with("//") {
        return Err(format!(
            "`{path}` is not a path on this site: href! paths start with `/` (use a plain string for external URLs)"
        ));
    }
    let (rest, fragment) = match path.find('#') {
        Some(i) => (&path[..i], path[i..].to_string()),
        None => (path, String::new()),
    };
    let (rest, query) = match rest.find('?') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, String::new()),
    };
    let raw: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    let mut segs = Vec::new();
    for (i, s) in raw.iter().enumerate() {
        if let Some(inner) = s.strip_prefix("[...").and_then(|n| n.strip_suffix(']')) {
            if i + 1 != raw.len() {
                return Err(format!("`[...{inner}]` must be the last segment"));
            }
            check_ident(inner)?;
            segs.push(UserSeg::Rest(inner.into()));
        } else if let Some(inner) = s.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
            check_ident(inner)?;
            segs.push(UserSeg::Param(inner.into()));
        } else if s.contains(['[', ']', ' ', '"', '<', '>', '\\']) {
            return Err(format!(
                "`{s}` is not a valid segment: write `[name]` for a parameter, `[...name]` for a catch-all, or percent-encode it"
            ));
        } else if s.starts_with('(') && s.ends_with(')') {
            return Err(format!(
                "`{s}` is a route group folder; groups are not part of URLs, leave it out"
            ));
        } else {
            segs.push(UserSeg::Text((*s).into()));
        }
    }
    Ok((segs, query, fragment))
}

fn check_ident(name: &str) -> Result<(), String> {
    let ok = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "`[{name}]`: parameter names are identifiers like `[slug]`"
        ))
    }
}

/// How well `user` matches `route`, lower is better (the router's priority: static, then
/// dynamic, then catch-all, segment by segment), or `None`.
fn match_score(route: &TableRoute, user: &[UserSeg]) -> Option<Vec<u8>> {
    let mut score = Vec::new();
    let mut i = 0;
    for seg in &route.segs {
        match seg {
            RouteSeg::Static(s) => match user.get(i) {
                Some(UserSeg::Text(t)) if t == s => score.push(0),
                _ => return None,
            },
            RouteSeg::Param(p) => match user.get(i) {
                Some(UserSeg::Text(_)) => score.push(1),
                Some(UserSeg::Param(q)) if q == p => score.push(1),
                _ => return None,
            },
            RouteSeg::Rest(p) => {
                let tail = &user[i.min(user.len())..];
                let ok = match tail {
                    [UserSeg::Rest(q)] => q == p,
                    [] => false,
                    _ => tail.iter().all(|s| matches!(s, UserSeg::Text(_))),
                };
                if !ok {
                    return None;
                }
                score.push(2);
                return Some(score);
            }
        }
        i += 1;
    }
    (i == user.len()).then_some(score)
}

/// The route `user` links to, or the error message (with a suggestion).
pub fn resolve<'t>(
    table: &'t [TableRoute],
    path: &str,
    user: &[UserSeg],
) -> Result<&'t TableRoute, String> {
    let best = table
        .iter()
        .filter_map(|r| match_score(r, user).map(|s| (s, r)))
        .min_by(|a, b| a.0.cmp(&b.0));
    if let Some((_, route)) = best {
        return Ok(route);
    }
    let shown = path.split(['?', '#']).next().unwrap_or(path);
    let mut msg = format!("[RUSTY-E130] no route matches `{shown}`");
    if let Some(s) = suggest_route(shown, user, table) {
        msg.push_str(&format!("; did you mean `{s}`?"));
    } else if table.is_empty() {
        msg.push_str("; the app has no routes yet");
    }
    msg.push_str(
        " (routes come from app/**/page.rs and route.rs; run `rusty routes` to list them)",
    );
    Err(msg)
}

/// The route closest to what the user wrote. Each route is compared with its dynamic
/// segments filled from the user's own segments, so `/blgo/hello` is close to `/blog/[slug]`.
fn suggest_route(shown: &str, user: &[UserSeg], table: &[TableRoute]) -> Option<String> {
    let user_text = |s: &UserSeg| match s {
        UserSeg::Text(t) => t.clone(),
        UserSeg::Param(p) => format!("[{p}]"),
        UserSeg::Rest(p) => format!("[...{p}]"),
    };
    let mut best: Option<(usize, String)> = None;
    for route in table {
        // Characters copied from the user's path match by construction: the limit counts the rest.
        let mut filled = 0;
        let mut aligned = String::new();
        for (i, seg) in route.segs.iter().enumerate() {
            aligned.push('/');
            match (seg, user.get(i)) {
                (RouteSeg::Static(t), _) => aligned.push_str(t),
                (RouteSeg::Param(_), Some(u @ UserSeg::Text(_))) => {
                    let v = user_text(u);
                    filled += v.chars().count();
                    aligned.push_str(&v);
                }
                (RouteSeg::Param(p), _) => aligned.push_str(&format!("[{p}]")),
                (RouteSeg::Rest(_), Some(UserSeg::Text(_))) => {
                    let rest = user[i..]
                        .iter()
                        .map(user_text)
                        .collect::<Vec<_>>()
                        .join("/");
                    filled += rest.chars().count();
                    aligned.push_str(&rest);
                }
                (RouteSeg::Rest(p), _) => aligned.push_str(&format!("[...{p}]")),
            }
        }
        if aligned.is_empty() {
            aligned.push('/');
        }
        let d = distance(shown, &aligned);
        let limit = ((aligned.chars().count() - filled) / 2).max(2);
        if d <= limit && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, route.display()));
        }
    }
    best.map(|(_, display)| display)
}

/// The closest candidate to `target`, if it is close enough to be a likely typo.
pub fn suggest(target: &str, candidates: impl Iterator<Item = String>) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for c in candidates {
        let d = distance(target, &c);
        if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, c));
        }
    }
    let (d, c) = best?;
    let limit = (target.chars().count().max(c.chars().count()) / 2).max(2);
    (d <= limit).then_some(c)
}

/// Levenshtein distance.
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

/// `page` or `route`: the kind of `route` in the table text.
fn table_kind<'a>(text: &'a str, route: &TableRoute) -> Option<&'a str> {
    let routes = parse_table(text);
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| l.split_whitespace().nth(1).is_some())
        .collect();
    routes
        .iter()
        .zip(lines)
        .find(|(r, _)| *r == route)
        .and_then(|(_, l)| l.split_whitespace().next())
}

/// Reads the route table: `(contents, Some(path))` when it came from `RUSTY_ROUTES_TABLE`
/// (the expansion then `include_bytes!`es it so rustc rebuilds when it changes).
fn read_table() -> Result<(String, Option<String>), String> {
    if let Ok(path) = std::env::var("RUSTY_ROUTES_TABLE") {
        if !path.is_empty() {
            return std::fs::read_to_string(&path)
                .map(|t| (t, Some(path.clone())))
                .map_err(|e| format!("[RUSTY-E132] cannot read RUSTY_ROUTES_TABLE ({path}): {e}"));
        }
    }
    let Ok(out) = std::env::var("OUT_DIR") else {
        return Err(no_table());
    };
    let file = std::path::Path::new(&out).join(TABLE_FILE);
    std::fs::read_to_string(&file)
        .map(|t| (t, None))
        .map_err(|_| no_table())
}

fn no_table() -> String {
    "[RUSTY-E132] href! needs the app's route table: call `rusty_build::generate()` from build.rs \
     (every `rusty new` project does), or use a plain string here"
        .into()
}

pub fn expand(input: TokenStream) -> TokenStream {
    match expand_inner(input) {
        Ok(ts) => ts,
        Err(e) => e.to_compile_error(),
    }
}

fn expand_inner(input: TokenStream) -> syn::Result<TokenStream> {
    let input: Input = syn::parse2(input)?;
    let lit = &input.path;
    let path = lit.value();
    let (user, query, fragment) =
        split_path(&path).map_err(|m| syn::Error::new(lit.span(), format!("[RUSTY-E132] {m}")))?;
    let (table_text, tracked) = read_table().map_err(|m| syn::Error::new(lit.span(), m))?;
    let table = parse_table(&table_text);
    let route = resolve(&table, &path, &user).map_err(|m| syn::Error::new(lit.span(), m))?;
    let route_shown = route.display();

    // The parameters the user left as `[name]`: each needs a value, nothing else is allowed.
    let wanted: Vec<&str> = user
        .iter()
        .filter_map(|s| match s {
            UserSeg::Param(p) | UserSeg::Rest(p) => Some(p.as_str()),
            UserSeg::Text(_) => None,
        })
        .collect();
    let mut query_arg = None;
    let mut fragment_arg = None;
    let mut locale_arg = None;
    let mut seen: Vec<String> = Vec::new();
    for arg in &input.args {
        let name = arg.name.to_string();
        if seen.contains(&name) {
            return Err(syn::Error::new(
                arg.name.span(),
                format!("[RUSTY-E132] `{name}` is given twice"),
            ));
        }
        seen.push(name.clone());
        if wanted.contains(&name.as_str()) {
            continue;
        }
        match name.as_str() {
            "query" => query_arg = Some(&arg.value),
            "fragment" => fragment_arg = Some(&arg.value),
            "locale" => locale_arg = Some(&arg.value),
            _ => {
                let takes = if wanted.is_empty() {
                    format!("`{path}` takes no parameters")
                } else {
                    format!(
                        "`{path}` takes {}",
                        wanted
                            .iter()
                            .map(|w| format!("`{w}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                let mut msg = format!("[RUSTY-E131] unknown parameter `{name}`: {takes}");
                let mut candidates: Vec<String> = wanted.iter().map(|w| w.to_string()).collect();
                candidates.extend([
                    "query".to_string(),
                    "fragment".to_string(),
                    "locale".to_string(),
                ]);
                if let Some(s) = suggest(&name, candidates.into_iter()) {
                    msg.push_str(&format!("; did you mean `{s}`?"));
                } else if route.params().iter().any(|p| *p == name) {
                    msg.push_str(&format!(
                        "; write `[{name}]` in the path to fill it from an argument"
                    ));
                }
                msg.push_str(&format!(" (route `{route_shown}`)"));
                return Err(syn::Error::new(arg.name.span(), msg));
            }
        }
    }
    if let Some(missing) = wanted.iter().find(|w| !seen.iter().any(|s| s == *w)) {
        return Err(syn::Error::new(
            lit.span(),
            format!(
                "[RUSTY-E131] missing parameter `{missing}` for route `{route_shown}`: write `href!(\"{path}\", {missing} = …)`"
            ),
        ));
    }

    // `locale = "fr"`: a page link in another locale, checked against rusty.toml.
    let is_page = table_kind(&table_text, route) == Some("page");
    let finish = match locale_arg {
        None if is_page => quote! { ::rusty::__private::href::finish_page },
        None => quote! { ::rusty::__private::href::finish },
        Some(v) => {
            if !is_page {
                return Err(syn::Error::new(
                    v.span(),
                    format!("[RUSTY-E157] `{route_shown}` is an API route: API URLs have no locale, drop `locale =`"),
                ));
            }
            if let Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(l),
                ..
            }) = v
            {
                let config = crate::t::config(l.span())?;
                if !config.locales.contains(&l.value()) {
                    return Err(syn::Error::new(
                        l.span(),
                        format!(
                            "[RUSTY-E157] `{}` is not a locale of this app (rusty.toml lists {})",
                            l.value(),
                            config.locales.join(", ")
                        ),
                    ));
                }
            }
            quote_spanned! {v.span()=> (|buf| ::rusty::__private::href::finish_page_in(buf, &(#v))) }
        }
    };

    // Build the link: static text accumulates, each parameter is encoded at run time.
    let buf = Ident::new("__rusty_href", Span::mixed_site());
    let mut stmts = Vec::new();
    let mut text = String::new();
    let value_of = |name: &str| {
        input
            .args
            .iter()
            .find(|a| a.name == name)
            .map(|a| &a.value)
            .expect("checked above")
    };
    for seg in &user {
        text.push('/');
        match seg {
            UserSeg::Text(t) => text.push_str(t),
            UserSeg::Param(p) => {
                let v = value_of(p);
                let t = std::mem::take(&mut text);
                stmts.push(quote! { #buf.push_str(#t); });
                stmts.push(quote_spanned! {v.span()=>
                    ::rusty::__private::href::seg(&mut #buf, &(#v));
                });
            }
            UserSeg::Rest(p) => {
                let v = value_of(p);
                let t = std::mem::take(&mut text);
                stmts.push(quote! { #buf.push_str(#t); });
                stmts.push(quote_spanned! {v.span()=>
                    ::rusty::__private::href::rest(&mut #buf, #v);
                });
            }
        }
    }
    if user.is_empty() {
        text.push('/');
    }
    text.push_str(&query);
    if !text.is_empty() {
        stmts.push(quote! { #buf.push_str(#text); });
    }
    let mut tail = TokenStream::new();
    if let Some(q) = query_arg {
        tail.extend(quote_spanned! {q.span()=> .query_pairs(#q) });
    }
    if let Some(f) = fragment_arg {
        tail.extend(quote_spanned! {f.span()=> .fragment(#f) });
    }
    let literal_fragment = if fragment.is_empty() || fragment_arg.is_some() {
        quote! {}
    } else {
        let f = &fragment;
        quote! { #buf.push_str(#f); }
    };
    let track = tracked.map(|p| quote! { const _: &[u8] = ::core::include_bytes!(#p); });
    // A literal fragment goes last, after any query pairs: rebuild through `Href` methods
    // when both are present.
    let body = if query_arg.is_some() && !fragment.is_empty() && fragment_arg.is_none() {
        let f = fragment.trim_start_matches('#');
        quote! {
            (#finish)(#buf) #tail .fragment(#f)
        }
    } else {
        quote! {
            #literal_fragment
            (#finish)(#buf) #tail
        }
    };
    Ok(quote! {
        {
            #track
            let mut #buf = ::std::string::String::new();
            #(#stmts)*
            #body
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Vec<TableRoute> {
        parse_table(
            "page /\npage /about\npage /blog\npage /blog/:slug\npage /blog/new\npage /docs/*rest\nroute /api/items/:id\n",
        )
    }

    fn route_of(path: &str) -> Result<String, String> {
        let (segs, _, _) = split_path(path)?;
        resolve(&table(), path, &segs).map(TableRoute::display)
    }

    #[test]
    fn resolves_like_the_router() {
        assert_eq!(route_of("/").unwrap(), "/");
        assert_eq!(route_of("/about#team").unwrap(), "/about");
        assert_eq!(route_of("/about/").unwrap(), "/about");
        assert_eq!(route_of("/blog/[slug]").unwrap(), "/blog/[slug]");
        assert_eq!(route_of("/blog/hello?x=1").unwrap(), "/blog/[slug]");
        assert_eq!(route_of("/blog/new").unwrap(), "/blog/new");
        assert_eq!(route_of("/docs/a/b").unwrap(), "/docs/[...rest]");
        assert_eq!(route_of("/docs/[...rest]").unwrap(), "/docs/[...rest]");
        assert_eq!(route_of("/api/items/[id]").unwrap(), "/api/items/[id]");
    }

    #[test]
    fn suggests_the_nearest_route() {
        let e = route_of("/blgo/[slug]").unwrap_err();
        assert!(e.starts_with("[RUSTY-E130]"), "{e}");
        assert!(e.contains("did you mean `/blog/[slug]`"), "{e}");
        let e = route_of("/blgo/hello").unwrap_err();
        assert!(e.contains("did you mean `/blog/[slug]`"), "{e}");
        let e = route_of("/doc/a/b").unwrap_err();
        assert!(e.contains("did you mean `/docs/[...rest]`"), "{e}");
        let e = route_of("/blog/[id]").unwrap_err();
        assert!(e.contains("did you mean `/blog/[slug]`"), "{e}");
        assert!(route_of("/docs").is_err());
        assert!(route_of("/xyz/qqq/zzz/www")
            .unwrap_err()
            .contains("no route matches"));
    }

    #[test]
    fn rejects_bad_paths() {
        assert!(split_path("about").is_err());
        assert!(split_path("//cdn.example.com/x").is_err());
        assert!(split_path("/docs/[...rest]/x").is_err());
        assert!(split_path("/(group)/x").is_err());
        assert!(split_path("/a b").is_err());
    }
}
