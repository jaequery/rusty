//! Parser and code generator for `view!`, shared by the `rusty-macros` proc macro and
//! `rusty dev` (which re-lowers edited files to hot-patch markup). Not a public API.
//!
//! The macro output is a block expression that writes HTML into a `String`
//! and wraps it in a `rusty::View`. Static markup is escaped and merged at
//! compile time; dynamic parts call `rusty::__private` helpers with the span
//! of the user's expression, so type errors point at the right place.
//!
//! In debug builds (`cfg(debug_assertions)`) the static strings are read from an array
//! through `rusty::__private::template(key, hash, &[..])` instead, so `rusty dev` can
//! replace them in the running app when an edit changes only literal markup. Release
//! builds get exactly the plain code ([`lower`] with `hot: false`).

use proc_macro2::{Group, Span, TokenStream};
use quote::{quote, quote_spanned, ToTokens};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{braced, Expr, Ident, Lit, LitStr, Pat, Token};

// ---------------------------------------------------------------- AST

pub struct Nodes(pub Vec<Node>);

#[allow(clippy::large_enum_variant)] // A compile-time AST; size does not matter.
pub enum Node {
    Doctype,
    Text(LitStr),
    Block(Group),
    Element(Box<Element>),
    Component(Box<Component>),
    Fragment(Vec<Node>),
    If(IfNode),
    For(ForNode),
}

pub struct Element {
    name: String,
    attrs: Vec<Attr>,
    children: Vec<Node>,
}

pub struct Component {
    path: syn::Path,
    props: Vec<Attr>,
    children: Option<Vec<Node>>,
}

pub struct Attr {
    name: String,
    span: Span,
    value: Option<AttrValue>,
}

pub enum AttrValue {
    Lit(Lit),
    Expr(TokenStream, Span),
}

pub struct IfNode {
    cond: TokenStream,
    then: Vec<Node>,
    otherwise: Option<Box<ElseNode>>,
}

pub enum ElseNode {
    If(IfNode),
    Block(Vec<Node>),
}

pub struct ForNode {
    span: Span,
    pat: Pat,
    expr: Expr,
    body: Vec<Node>,
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

// ---------------------------------------------------------------- parsing

impl Parse for Nodes {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let nodes = parse_children(input)?;
        if input.peek(Token![<]) && input.peek2(Token![/]) {
            let lt: Token![<] = input.parse()?;
            return Err(syn::Error::new(
                lt.span,
                "[RUSTY-V001] closing tag without a matching opening tag",
            ));
        }
        Ok(Nodes(nodes))
    }
}

/// Parses nodes until the end of input or a closing tag `</`.
fn parse_children(input: ParseStream) -> syn::Result<Vec<Node>> {
    let mut nodes = Vec::new();
    while !input.is_empty() {
        if input.peek(Token![<]) && input.peek2(Token![/]) {
            break;
        }
        nodes.push(parse_node(input)?);
    }
    Ok(nodes)
}

fn parse_node(input: ParseStream) -> syn::Result<Node> {
    if input.peek(Token![<]) {
        if input.peek2(Token![!]) {
            return parse_doctype(input);
        }
        if input.peek2(Token![>]) {
            return parse_fragment(input);
        }
        return parse_tag(input);
    }
    if input.peek(LitStr) {
        return Ok(Node::Text(input.parse()?));
    }
    if input.peek(syn::token::Brace) {
        let group: Group = input.parse()?;
        return Ok(Node::Block(group));
    }
    if input.peek(Token![if]) {
        return Ok(Node::If(parse_if(input)?));
    }
    if input.peek(Token![for]) {
        return parse_for(input);
    }
    let tt: proc_macro2::TokenTree = input.parse()?;
    Err(syn::Error::new(
        tt.span(),
        format!(
            "[RUSTY-V002] unexpected `{tt}` in view!: text must be quoted (\"{tt}\"), \
             expressions go in braces ({{value}})"
        ),
    ))
}

fn parse_doctype(input: ParseStream) -> syn::Result<Node> {
    input.parse::<Token![<]>()?;
    input.parse::<Token![!]>()?;
    let kw = Ident::parse_any(input)?;
    if !kw.to_string().eq_ignore_ascii_case("doctype") {
        return Err(syn::Error::new(
            kw.span(),
            "[RUSTY-V003] expected `<!DOCTYPE html>`",
        ));
    }
    let html = Ident::parse_any(input)?;
    if html != "html" {
        return Err(syn::Error::new(
            html.span(),
            "[RUSTY-V003] expected `<!DOCTYPE html>`",
        ));
    }
    input.parse::<Token![>]>()?;
    Ok(Node::Doctype)
}

fn parse_fragment(input: ParseStream) -> syn::Result<Node> {
    let open: Token![<] = input.parse()?;
    input.parse::<Token![>]>()?;
    let children = parse_children(input)?;
    if input.is_empty() {
        return Err(syn::Error::new(
            open.span,
            "[RUSTY-V004] unclosed fragment: add `</>`",
        ));
    }
    input.parse::<Token![<]>()?;
    input.parse::<Token![/]>()?;
    if !input.peek(Token![>]) {
        let name = parse_dashed_name(input)?;
        return Err(syn::Error::new(
            name.1,
            format!(
                "[RUSTY-V005] expected `</>` to close the fragment, found `</{}>`",
                name.0
            ),
        ));
    }
    input.parse::<Token![>]>()?;
    Ok(Node::Fragment(children))
}

fn is_component_start(input: ParseStream) -> bool {
    let fork = input.fork();
    if fork.parse::<Token![<]>().is_err() {
        return false;
    }
    if fork.peek(Token![::]) {
        return true;
    }
    match Ident::parse_any(&fork) {
        Ok(ident) => {
            fork.peek(Token![::])
                || ident
                    .to_string()
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase())
        }
        Err(_) => false,
    }
}

fn parse_tag(input: ParseStream) -> syn::Result<Node> {
    if is_component_start(input) {
        return parse_component(input).map(|c| Node::Component(Box::new(c)));
    }
    input.parse::<Token![<]>()?;
    let (name, span) = parse_dashed_name(input)?;
    let attrs = parse_attrs(input)?;

    if input.peek(Token![/]) {
        input.parse::<Token![/]>()?;
        input.parse::<Token![>]>()?;
        return Ok(Node::Element(Box::new(Element {
            name,
            attrs,
            children: Vec::new(),
        })));
    }
    input.parse::<Token![>]>()?;
    if VOID.contains(&name.as_str()) {
        return Ok(Node::Element(Box::new(Element {
            name,
            attrs,
            children: Vec::new(),
        })));
    }

    let children = parse_children(input)?;
    if input.is_empty() {
        return Err(syn::Error::new(
            span,
            format!("[RUSTY-V004] unclosed element: `<{name}>` needs `</{name}>`"),
        ));
    }
    input.parse::<Token![<]>()?;
    input.parse::<Token![/]>()?;
    let (close, close_span) = parse_dashed_name(input)?;
    if close != name {
        let mut err = syn::Error::new(
            close_span,
            format!(
                "[RUSTY-V005] mismatched closing tag: expected `</{name}>`, found `</{close}>`"
            ),
        );
        err.combine(syn::Error::new(span, format!("`<{name}>` is opened here")));
        return Err(err);
    }
    input.parse::<Token![>]>()?;
    Ok(Node::Element(Box::new(Element {
        name,
        attrs,
        children,
    })))
}

fn parse_component(input: ParseStream) -> syn::Result<Component> {
    input.parse::<Token![<]>()?;
    let path = syn::Path::parse_mod_style(input)?;
    let props = parse_attrs(input)?;
    for prop in &props {
        if prop.name.contains('-') || prop.name.contains(':') {
            return Err(syn::Error::new(
                prop.span,
                format!(
                    "[RUSTY-V006] component props must be Rust identifiers, found `{}`",
                    prop.name
                ),
            ));
        }
    }
    if input.peek(Token![/]) {
        input.parse::<Token![/]>()?;
        input.parse::<Token![>]>()?;
        return Ok(Component {
            path,
            props,
            children: None,
        });
    }
    input.parse::<Token![>]>()?;
    let children = parse_children(input)?;
    let name = path_string(&path);
    if input.is_empty() {
        return Err(syn::Error::new(
            path.span(),
            format!(
                "[RUSTY-V004] unclosed component: `<{name}>` needs `</{name}>` or `<{name} />`"
            ),
        ));
    }
    input.parse::<Token![<]>()?;
    input.parse::<Token![/]>()?;
    let close = syn::Path::parse_mod_style(input)?;
    if path_string(&close) != name {
        let mut err = syn::Error::new(
            close.span(),
            format!(
                "[RUSTY-V005] mismatched closing tag: expected `</{name}>`, found `</{}>`",
                path_string(&close)
            ),
        );
        err.combine(syn::Error::new(
            path.span(),
            format!("`<{name}>` is opened here"),
        ));
        return Err(err);
    }
    input.parse::<Token![>]>()?;
    Ok(Component {
        path,
        props,
        children: Some(children),
    })
}

fn path_string(path: &syn::Path) -> String {
    path.to_token_stream().to_string().replace(' ', "")
}

/// Parses `div`, `data-id`, `aria-label`, `xlink:href`, `type`, `for`, ...
fn parse_dashed_name(input: ParseStream) -> syn::Result<(String, Span)> {
    let first = Ident::parse_any(input)?;
    let span = first.span();
    let mut name = first.to_string();
    loop {
        if input.peek(Token![-]) {
            input.parse::<Token![-]>()?;
            name.push('-');
        } else if input.peek(Token![:]) && !input.peek(Token![::]) {
            input.parse::<Token![:]>()?;
            name.push(':');
        } else {
            break;
        }
        // Allow segments that start with a digit, like `stop-0`.
        if input.peek(syn::LitInt) {
            let lit: syn::LitInt = input.parse()?;
            name.push_str(&lit.to_string());
        } else {
            name.push_str(&Ident::parse_any(input)?.to_string());
        }
    }
    Ok((name, span))
}

fn parse_attrs(input: ParseStream) -> syn::Result<Vec<Attr>> {
    let mut attrs = Vec::new();
    while !input.is_empty() && !input.peek(Token![>]) && !input.peek(Token![/]) {
        let (name, span) = parse_dashed_name(input).map_err(|e| {
            syn::Error::new(
                e.span(),
                "[RUSTY-V007] expected an attribute name, `>` or `/>`",
            )
        })?;
        let value = if input.peek(Token![=]) {
            input.parse::<Token![=]>()?;
            Some(parse_attr_value(input)?)
        } else {
            None
        };
        attrs.push(Attr { name, span, value });
    }
    Ok(attrs)
}

fn parse_attr_value(input: ParseStream) -> syn::Result<AttrValue> {
    if input.peek(syn::token::Brace) {
        let group: Group = input.parse()?;
        let span = group.span();
        return Ok(AttrValue::Expr(unbrace(&group), span));
    }
    if input.peek(Lit) {
        return Ok(AttrValue::Lit(input.parse()?));
    }
    if input.peek(Token![-]) {
        // Negative numbers: `x=-1`.
        let expr: syn::ExprUnary = input.parse()?;
        let span = expr.span();
        return Ok(AttrValue::Expr(expr.to_token_stream(), span));
    }
    if input.peek(Ident) || input.peek(Token![self]) || input.peek(Token![::]) {
        let path: syn::ExprPath = input.parse()?;
        let span = path.span();
        return Ok(AttrValue::Expr(path.to_token_stream(), span));
    }
    Err(input.error(
        "[RUSTY-V008] attribute values are a \"string\", a literal, a name, or {expression}",
    ))
}

fn parse_if(input: ParseStream) -> syn::Result<IfNode> {
    input.parse::<Token![if]>()?;
    let cond = if input.peek(Token![let]) {
        let let_token: Token![let] = input.parse()?;
        let pat = Pat::parse_multi_with_leading_vert(input)?;
        let eq: Token![=] = input.parse()?;
        let expr = Expr::parse_without_eager_brace(input)?;
        quote! { #let_token #pat #eq #expr }
    } else {
        Expr::parse_without_eager_brace(input)?.to_token_stream()
    };
    let content;
    braced!(content in input);
    let then = parse_block_nodes(&content)?;
    let otherwise = if input.peek(Token![else]) {
        input.parse::<Token![else]>()?;
        if input.peek(Token![if]) {
            Some(Box::new(ElseNode::If(parse_if(input)?)))
        } else {
            let content;
            braced!(content in input);
            Some(Box::new(ElseNode::Block(parse_block_nodes(&content)?)))
        }
    } else {
        None
    };
    Ok(IfNode {
        cond,
        then,
        otherwise,
    })
}

fn parse_for(input: ParseStream) -> syn::Result<Node> {
    let span = input.parse::<Token![for]>()?.span;
    let pat = Pat::parse_multi_with_leading_vert(input)?;
    input.parse::<Token![in]>()?;
    let expr = Expr::parse_without_eager_brace(input)?;
    let content;
    braced!(content in input);
    let body = parse_block_nodes(&content)?;
    Ok(Node::For(ForNode {
        span,
        pat,
        expr,
        body,
    }))
}

fn parse_block_nodes(input: ParseStream) -> syn::Result<Vec<Node>> {
    let nodes = parse_children(input)?;
    if !input.is_empty() {
        let lt: Token![<] = input.parse()?;
        return Err(syn::Error::new(
            lt.span,
            "[RUSTY-V001] closing tag without a matching opening tag",
        ));
    }
    Ok(nodes)
}

// ---------------------------------------------------------------- codegen

/// Builds a list of writes, merging adjacent static strings.
#[derive(Default)]
struct Out {
    parts: Vec<Part>,
}

enum Part {
    Static(String),
    Code(TokenStream),
}

impl Out {
    fn text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if let Some(Part::Static(last)) = self.parts.last_mut() {
            last.push_str(s);
        } else {
            self.parts.push(Part::Static(s.to_string()));
        }
    }

    fn code(&mut self, ts: TokenStream) {
        self.parts.push(Part::Code(ts));
    }

    fn into_tokens(self, cx: &mut Cx) -> TokenStream {
        let stmts = self.parts.into_iter().map(|p| match p {
            Part::Static(s) if cx.hot => {
                let i = cx.statics.len();
                cx.statics.push(s);
                quote! { __rusty_buf.push_str(__rusty_t[#i]); }
            }
            Part::Static(s) => quote! { __rusty_buf.push_str(#s); },
            Part::Code(ts) => ts,
        });
        let stmts: Vec<_> = stmts.collect();
        quote! { #(#stmts)* }
    }
}

/// Lowering state: with `hot`, static strings are collected into `statics` and read back
/// as `__rusty_t[i]` instead of being written as literals.
struct Cx {
    hot: bool,
    statics: Vec<String>,
}

/// A lowered `view!` body: the statements that fill `__rusty_buf`, and (hot only) the
/// static strings they index, in order.
pub struct Lowered {
    pub body: TokenStream,
    pub statics: Vec<String>,
}

/// Lowers `nodes`. With `hot`, every static string becomes `__rusty_t[i]`; two bodies with
/// the same `body.to_string()` differ only in their literal markup (`statics`).
pub fn lower(nodes: &Nodes, hot: bool) -> Lowered {
    let mut cx = Cx {
        hot,
        statics: Vec::new(),
    };
    let body = render_nodes(&nodes.0, false, &mut cx);
    Lowered {
        body,
        statics: cx.statics,
    }
}

/// FNV-1a (64-bit) of a template's static strings, each prefixed with its length. The
/// macro bakes it into debug builds; a hot patch names the hash it replaces.
pub fn statics_hash<S: AsRef<str>>(statics: &[S]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for s in statics {
        let s = s.as_ref().as_bytes();
        eat(&(s.len() as u64).to_le_bytes());
        eat(s);
    }
    h
}

/// The hot-patch key of a `view!` call: its file and where the invocation ends
/// (line, 0-based column), as `rusty dev` finds it in the source.
pub fn template_key(file: &std::path::Path, line: usize, column: usize) -> String {
    format!("{}:{line}:{column}", file.display())
}

/// The macro's output. `key` (from [`template_key`]) enables the debug-build template
/// table; without one, or without static markup, the output is the plain code.
pub fn expand(nodes: &Nodes, key: Option<&str>) -> TokenStream {
    let plain = lower(nodes, false).body;
    let hot = lower(nodes, true);
    let (Some(key), false) = (key, hot.statics.is_empty()) else {
        return quote! {
            {
                #[allow(unused_mut)]
                let mut __rusty_buf = ::std::string::String::new();
                #plain
                ::rusty::View::from_trusted_html(__rusty_buf)
            }
        };
    };
    let hash = statics_hash(&hot.statics);
    let statics = &hot.statics;
    let body = hot.body;
    quote! {
        {
            #[allow(unused_mut)]
            let mut __rusty_buf = ::std::string::String::new();
            #[cfg(not(debug_assertions))]
            {
                #plain
            }
            #[cfg(debug_assertions)]
            {
                let __rusty_t: &'static [&'static str] =
                    ::rusty::__private::template(#key, #hash, &[#(#statics),*]);
                #body
            }
            ::rusty::View::from_trusted_html(__rusty_buf)
        }
    }
}

fn render_nodes(nodes: &[Node], raw_text: bool, cx: &mut Cx) -> TokenStream {
    let mut out = Out::default();
    for node in nodes {
        render_node(node, raw_text, &mut out, cx);
    }
    out.into_tokens(cx)
}

fn render_node(node: &Node, raw_text: bool, out: &mut Out, cx: &mut Cx) {
    match node {
        Node::Doctype => out.text("<!DOCTYPE html>"),
        Node::Text(lit) => {
            let value = lit.value();
            if raw_text {
                out.text(&value);
            } else {
                out.text(&escape_text(&value));
            }
        }
        Node::Block(group) => {
            let span = group.span();
            let expr = unbrace(group);
            out.code(quote_spanned! {span=>
                ::rusty::__private::push(&mut __rusty_buf, #expr);
            });
        }
        Node::Fragment(children) => {
            for child in children {
                render_node(child, raw_text, out, cx);
            }
        }
        Node::Element(el) => render_element(el, out, cx),
        Node::Component(c) => out.code(render_component(c, cx)),
        Node::If(node) => out.code(render_if(node, raw_text, cx)),
        Node::For(node) => {
            let pat = &node.pat;
            let expr = &node.expr;
            let body = render_nodes(&node.body, raw_text, cx);
            if lacks_key(&node.body) {
                // Inside an island in the browser: a one-time RUSTY-V022 console warning.
                out.code(quote_spanned! {node.span=>
                    ::rusty::__private::unkeyed_list(::core::concat!(::core::file!(), ":", ::core::line!()));
                });
            }
            out.code(quote! { for #pat in #expr { #body } });
        }
    }
}

/// Whether the first element or component a `for` body renders has no `key`. `false` when
/// the macro cannot tell (the body starts with an expression, `if` or `for`).
fn lacks_key(body: &[Node]) -> bool {
    for node in body {
        match node {
            Node::Text(_) | Node::Doctype => continue,
            Node::Fragment(children) => return lacks_key(children),
            Node::Element(el) => return !el.attrs.iter().any(|a| a.name == "key"),
            Node::Component(c) => {
                let name = path_string(&c.path);
                return name != "Suspense" && !c.props.iter().any(|a| a.name == "key");
            }
            Node::Block(_) | Node::If(_) | Node::For(_) => return false,
        }
    }
    false
}

fn render_if(node: &IfNode, raw_text: bool, cx: &mut Cx) -> TokenStream {
    let cond = &node.cond;
    let then = render_nodes(&node.then, raw_text, cx);
    let otherwise = match node.otherwise.as_deref() {
        None => quote! {},
        Some(ElseNode::If(inner)) => {
            let inner = render_if(inner, raw_text, cx);
            quote! { else #inner }
        }
        Some(ElseNode::Block(nodes)) => {
            let body = render_nodes(nodes, raw_text, cx);
            quote! { else { #body } }
        }
    };
    quote! { if #cond { #then } #otherwise }
}

fn render_element(el: &Element, out: &mut Out, cx: &mut Cx) {
    // Elements with handlers or dynamic attributes may need a hydration marker (in islands).
    let dynamic = el
        .attrs
        .iter()
        .any(|a| a.name.starts_with("on:") || matches!(a.value, Some(AttrValue::Expr(..))));
    if dynamic {
        out.code(quote! {
            #[allow(unused_mut)]
            let mut __rusty_el: ::core::option::Option<::std::string::String> = ::core::option::Option::None;
        });
    }
    out.text("<");
    out.text(&el.name);
    for attr in &el.attrs {
        if let Some(event) = attr.name.strip_prefix("on:") {
            render_handler(attr, event, out);
            continue;
        }
        if attr.name == "key" {
            render_key(attr, out);
            continue;
        }
        render_attr(attr, out);
    }
    out.text(">");
    if VOID.contains(&el.name.as_str()) {
        return;
    }
    let raw_text = el.name == "script" || el.name == "style";
    for child in &el.children {
        render_node(child, raw_text, out, cx);
    }
    out.text("</");
    out.text(&el.name);
    out.text(">");
}

fn render_attr(attr: &Attr, out: &mut Out) {
    let name = &attr.name;
    match &attr.value {
        None => {
            out.text(" ");
            out.text(name);
        }
        Some(AttrValue::Lit(Lit::Bool(b))) => {
            if b.value {
                out.text(" ");
                out.text(name);
            }
        }
        Some(AttrValue::Lit(Lit::Str(s))) => {
            out.text(&format!(" {name}=\"{}\"", escape_attr(&s.value())));
        }
        Some(AttrValue::Lit(Lit::Int(i))) => {
            out.text(&format!(" {name}=\"{}\"", i.base10_digits()));
        }
        Some(AttrValue::Lit(Lit::Float(f))) => {
            out.text(&format!(" {name}=\"{}\"", f.base10_digits()));
        }
        Some(AttrValue::Lit(Lit::Char(c))) => {
            out.text(&format!(
                " {name}=\"{}\"",
                escape_attr(&c.value().to_string())
            ));
        }
        Some(AttrValue::Lit(other)) => {
            let span = other.span();
            out.code(quote_spanned! {span=>
                ::core::compile_error!("[RUSTY-V009] unsupported literal in attribute value");
            });
        }
        Some(AttrValue::Expr(expr, span)) => {
            let key = format!(" {name}");
            out.code(quote_spanned! {*span=>
                ::rusty::__private::attr_el(&mut __rusty_buf, &mut __rusty_el, #key, #expr);
            });
        }
    }
}

/// `key={id}`: `data-rk` inside an island (keyed reconciliation), nothing outside.
fn render_key(attr: &Attr, out: &mut Out) {
    match &attr.value {
        Some(AttrValue::Expr(expr, span)) => out.code(quote_spanned! {*span=>
            ::rusty::__private::key_attr(&mut __rusty_buf, #expr);
        }),
        Some(AttrValue::Lit(lit)) => {
            let span = lit.span();
            out.code(quote_spanned! {span=>
                ::rusty::__private::key_attr(&mut __rusty_buf, #lit);
            });
        }
        None => out.code(quote_spanned! {attr.span=>
            ::core::compile_error!("[RUSTY-V023] `key` needs a value that identifies the item: key={item.id}");
        }),
    }
}

/// `on:click={handler}`: attached in the browser when the element is inside an island.
fn render_handler(attr: &Attr, event: &str, out: &mut Out) {
    match &attr.value {
        Some(AttrValue::Expr(expr, span)) if !event.is_empty() => {
            out.code(quote_spanned! {*span=>
                ::rusty::__private::on(&mut __rusty_buf, &mut __rusty_el, #event, #expr);
            });
        }
        _ => {
            let msg = format!(
                "[RUSTY-V015] `{}` needs a handler in braces: `{}={{move |ev| ...}}`",
                attr.name, attr.name
            );
            out.code(quote_spanned! {attr.span=> ::core::compile_error!(#msg); });
        }
    }
}

/// `<Suspense fallback={..}>children</Suspense>`: the children render inside an
/// `async move` block (so `{load().await?}` works) registered with `rusty::suspense`.
fn render_suspense(c: &Component, cx: &mut Cx) -> TokenStream {
    let span = c.path.span();
    let mut fallback = quote_spanned! {span=> ::rusty::View::empty() };
    for prop in &c.props {
        if prop.name != "fallback" {
            let msg = format!(
                "[RUSTY-V014] <Suspense> takes only `fallback`, found `{}`",
                prop.name
            );
            return quote_spanned! {prop.span=> ::core::compile_error!(#msg); };
        }
        fallback = match &prop.value {
            Some(AttrValue::Expr(expr, s)) => quote_spanned! {*s=> #expr },
            Some(AttrValue::Lit(lit)) => lit.to_token_stream(),
            None => {
                return quote_spanned! {prop.span=>
                    ::core::compile_error!("[RUSTY-V014] `fallback` needs a value: fallback={view! { .. }}");
                };
            }
        };
    }
    let Some(children) = &c.children else {
        return quote_spanned! {span=>
            ::core::compile_error!("[RUSTY-V014] <Suspense> needs children: <Suspense fallback={..}>..</Suspense>");
        };
    };
    let body = render_nodes(children, false, cx);
    quote_spanned! {span=>
        ::rusty::__private::push(
            &mut __rusty_buf,
            ::rusty::suspense(#fallback, async move {
                #[allow(unused_mut)]
                let mut __rusty_buf = ::std::string::String::new();
                #body
                ::rusty::__private::section_ok(::rusty::View::from_trusted_html(__rusty_buf))
            }),
        );
    }
}

/// `<JsIsland module="chart" props={data} class="..">fallback</JsIsland>`: `module` is
/// required, `props` and `class` are optional, children are the server-rendered fallback.
fn render_js_island(c: &Component, cx: &mut Cx) -> TokenStream {
    let span = c.path.span();
    let mut module = None;
    let mut calls = Vec::new();
    let mut props = quote_spanned! {span=> &() };
    for prop in &c.props {
        let value = match &prop.value {
            Some(AttrValue::Expr(expr, s)) => quote_spanned! {*s=> #expr },
            Some(AttrValue::Lit(lit)) => lit.to_token_stream(),
            None => {
                let msg = format!(
                    "[RUSTY-V020] `{}` needs a value: {}={{..}}",
                    prop.name, prop.name
                );
                return quote_spanned! {prop.span=> ::core::compile_error!(#msg); };
            }
        };
        match prop.name.as_str() {
            "module" => module = Some(value),
            "props" => props = quote_spanned! {prop.span=> &(#value) },
            "class" => calls.push(quote_spanned! {prop.span=> .class(#value) }),
            other => {
                let msg = format!(
                    "[RUSTY-V020] <JsIsland> takes `module`, `props` and `class`, found `{other}`"
                );
                return quote_spanned! {prop.span=> ::core::compile_error!(#msg); };
            }
        }
    }
    let Some(module) = module else {
        return quote_spanned! {span=>
            ::core::compile_error!("[RUSTY-V020] <JsIsland> needs `module`: the name of a file in js/, e.g. module=\"chart\"");
        };
    };
    if let Some(children) = &c.children {
        let body = render_nodes(children, false, cx);
        calls.push(quote_spanned! {span=>
            .children({
                #[allow(unused_mut)]
                let mut __rusty_buf = ::std::string::String::new();
                #body
                ::rusty::View::from_trusted_html(__rusty_buf)
            })
        });
    }
    quote_spanned! {span=>
        ::rusty::__private::push(
            &mut __rusty_buf,
            ::rusty::Component::render(::rusty::JsIsland::new(#module, #props) #(#calls)*),
        );
    }
}

/// `<Image src="/hero.jpg" alt="…" width=1200 height=600 sizes="100vw" priority />`:
/// `src` and `alt` are required (`alt=""` for a decorative image), the rest optional.
fn render_image(c: &Component) -> TokenStream {
    let span = c.path.span();
    let mut src = None;
    let mut alt = None;
    let mut calls = Vec::new();
    for prop in &c.props {
        let value = match &prop.value {
            Some(AttrValue::Expr(expr, s)) => quote_spanned! {*s=> #expr },
            Some(AttrValue::Lit(lit)) => lit.to_token_stream(),
            // A bare boolean prop: `priority`.
            None if matches!(prop.name.as_str(), "priority" | "placeholder") => {
                quote_spanned! {prop.span=> true }
            }
            None => {
                let msg = format!(
                    "[RUSTY-V030] `{}` needs a value: {}={{..}}",
                    prop.name, prop.name
                );
                return quote_spanned! {prop.span=> ::core::compile_error!(#msg); };
            }
        };
        match prop.name.as_str() {
            "src" => src = Some(value),
            "alt" => alt = Some(value),
            "width" | "height" | "sizes" | "priority" | "quality" | "class" | "placeholder" => {
                let method = Ident::new(&prop.name, prop.span);
                calls.push(quote_spanned! {prop.span=> .#method(#value) });
            }
            other => {
                let msg = format!(
                    "[RUSTY-V030] <Image> takes `src`, `alt`, `width`, `height`, `sizes`, `priority`, `quality`, `class` and `placeholder`, found `{other}`"
                );
                return quote_spanned! {prop.span=> ::core::compile_error!(#msg); };
            }
        }
    }
    let Some(src) = src else {
        return quote_spanned! {span=>
            ::core::compile_error!("[RUSTY-V030] <Image> needs `src`: a file in public/ (src=\"/hero.jpg\") or an allowed https:// URL");
        };
    };
    let Some(alt) = alt else {
        return quote_spanned! {span=>
            ::core::compile_error!("[RUSTY-V030] <Image> needs `alt`: a text that describes the image for screen readers and search engines (alt=\"\" only for a decorative image)");
        };
    };
    if c.children.is_some() {
        return quote_spanned! {span=>
            ::core::compile_error!("[RUSTY-V030] <Image> has no children: write <Image src=\"..\" alt=\"..\" />");
        };
    }
    quote_spanned! {span=>
        ::rusty::__private::push(
            &mut __rusty_buf,
            ::rusty::Component::render(::rusty::Image::new(#src, #alt) #(#calls)*),
        );
    }
}

fn render_component(c: &Component, cx: &mut Cx) -> TokenStream {
    if path_string(&c.path) == "Suspense" {
        return render_suspense(c, cx);
    }
    if path_string(&c.path) == "JsIsland" {
        return render_js_island(c, cx);
    }
    if path_string(&c.path) == "Image" {
        return render_image(c);
    }
    let path = &c.path;
    let span = path.span();
    let mut fields = Vec::new();
    let mut key = None;
    for prop in &c.props {
        if prop.name == "key" {
            key = Some(match &prop.value {
                Some(AttrValue::Expr(expr, s)) => quote_spanned! {*s=> #expr },
                Some(AttrValue::Lit(lit)) => lit.to_token_stream(),
                None => {
                    return quote_spanned! {prop.span=>
                        ::core::compile_error!("[RUSTY-V023] `key` needs a value that identifies the item: key={item.id}");
                    };
                }
            });
            continue;
        }
        let ident = Ident::new(&prop.name, prop.span);
        let value = match &prop.value {
            None => quote_spanned! {prop.span=> true },
            Some(AttrValue::Lit(lit)) => lit.to_token_stream(),
            Some(AttrValue::Expr(expr, _)) => expr.clone(),
        };
        let vspan = match &prop.value {
            Some(AttrValue::Expr(_, s)) => *s,
            Some(AttrValue::Lit(l)) => l.span(),
            None => prop.span,
        };
        fields.push(quote_spanned! {vspan=> #ident: ::core::convert::Into::into(#value) });
    }
    if let Some(children) = &c.children {
        let body = render_nodes(children, false, cx);
        fields.push(quote_spanned! {span=>
            children: {
                #[allow(unused_mut)]
                let mut __rusty_buf = ::std::string::String::new();
                #body
                ::rusty::View::from_trusted_html(__rusty_buf)
            }
        });
    }
    if let Some(key) = key {
        return quote_spanned! {span=>
            ::rusty::__private::push(
                &mut __rusty_buf,
                ::rusty::__private::render_keyed(#key, #path { #(#fields),* }),
            );
        };
    }
    quote_spanned! {span=>
        ::rusty::__private::push(
            &mut __rusty_buf,
            ::rusty::Component::render(#path { #(#fields),* }),
        );
    }
}

/// `{expr}` becomes `expr` (avoids `unused_braces` warnings in user code);
/// `{ let x = ..; x }` stays a block.
fn unbrace(group: &Group) -> TokenStream {
    match syn::parse2::<Expr>(group.stream()) {
        Ok(expr) => expr.to_token_stream(),
        Err(_) => group.to_token_stream(),
    }
}

// Same rules as `rusty::escape`; duplicated so static text is escaped at compile time.
fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    escape_text(s)
}

// ---------------------------------------------------------------- hot patches

/// A `view!` call in a source file: where the invocation ends (the template key's
/// position) and its body, with nested `view!` bodies emptied (they are calls of their own).
pub struct Call {
    pub line: usize,
    pub column: usize,
    pub body: TokenStream,
}

/// New static strings for the template `key`, replacing the ones that hash to `hash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub key: String,
    pub hash: u64,
    pub statics: Vec<String>,
}

/// Parses `src` and finds its `view!` calls in order (outer before nested). Also returns
/// the file's tokens with every `view!` body emptied: two versions of a file with the
/// same skeleton differ only inside `view!`.
pub fn find_calls(src: &str) -> Result<(String, Vec<Call>), String> {
    let tokens: TokenStream = src.parse().map_err(|e| format!("does not parse: {e:?}"))?;
    let mut calls = Vec::new();
    let skeleton = extract(tokens, &mut calls);
    Ok((skeleton.to_string(), calls))
}

fn extract(tokens: TokenStream, calls: &mut Vec<Call>) -> TokenStream {
    use proc_macro2::TokenTree;
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut out = Vec::with_capacity(trees.len());
    let mut i = 0;
    while i < trees.len() {
        if let (TokenTree::Ident(name), Some(TokenTree::Punct(bang)), Some(TokenTree::Group(g))) =
            (&trees[i], trees.get(i + 1), trees.get(i + 2))
        {
            if name == "view" && bang.as_char() == '!' {
                let end = g.span().end();
                let index = calls.len();
                calls.push(Call {
                    line: end.line,
                    column: end.column,
                    body: TokenStream::new(),
                });
                calls[index].body = extract(g.stream(), calls);
                out.push(trees[i].clone());
                out.push(trees[i + 1].clone());
                out.push(TokenTree::Group(Group::new(
                    g.delimiter(),
                    TokenStream::new(),
                )));
                i += 3;
                continue;
            }
        }
        match &trees[i] {
            TokenTree::Group(g) => {
                out.push(TokenTree::Group(Group::new(
                    g.delimiter(),
                    extract(g.stream(), calls),
                )));
            }
            other => out.push(other.clone()),
        }
        i += 1;
    }
    out.into_iter().collect()
}

/// The template patches that turn the app compiled from `old` into one compiled from
/// `new` (`file` is the canonical path the macro saw), or why that takes a rebuild:
/// any change outside `view!`, or inside one beyond its literal markup.
pub fn diff(file: &std::path::Path, old: &str, new: &str) -> Result<Vec<Patch>, String> {
    let (old_skeleton, old_calls) = find_calls(old)?;
    let (new_skeleton, new_calls) = find_calls(new)?;
    if old_skeleton != new_skeleton || old_calls.len() != new_calls.len() {
        return Err("code outside view! changed".into());
    }
    let mut patches = Vec::new();
    for (o, n) in old_calls.iter().zip(&new_calls) {
        if o.body.to_string() == n.body.to_string() {
            continue;
        }
        let at = || format!("the view! ending at line {}", n.line);
        let parse = |body: &TokenStream| syn::parse2::<Nodes>(body.clone());
        let (Ok(o_nodes), Ok(n_nodes)) = (parse(&o.body), parse(&n.body)) else {
            return Err(format!("{} does not parse", at()));
        };
        let (o_low, n_low) = (lower(&o_nodes, true), lower(&n_nodes, true));
        if o_low.body.to_string() != n_low.body.to_string() {
            return Err(format!("{} changed more than its text", at()));
        }
        if o_low.statics != n_low.statics {
            patches.push(Patch {
                key: template_key(file, o.line, o.column),
                hash: statics_hash(&o_low.statics),
                statics: n_low.statics,
            });
        }
    }
    Ok(patches)
}
