//! Procedural macros for Rusty.
//!
//! * [`view!`] turns JSX-like markup into a `rusty::View` (HTML rendered on the server).
//! * [`#[component]`](macro@component) turns a function into a component usable as `<Name prop=value />`.
//! * [`#[island]`](macro@island) makes a component interactive: server-rendered, hydrated from WASM.
//!
//! Use them through the `rusty` crate (`use rusty::prelude::*;`), not directly.

mod component;
mod href;
mod island;
mod t;

use rusty_build::view;

use proc_macro::TokenStream;

/// JSX-like markup that renders to a `rusty::View`.
///
/// ```ignore
/// view! {
///     <ul class="posts">
///         for post in posts.iter() {
///             <li><a href={format!("/blog/{}", post.slug)}>{&post.title}</a></li>
///         }
///     </ul>
///     if posts.is_empty() { <p>"No posts yet."</p> }
///     <Footer year=2026 />
/// }
/// ```
///
/// Text must be quoted (`"Hello"`); whitespace is exactly what is inside the quotes.
/// Text and `{expr}` values are HTML-escaped; use `raw(...)` to opt out.
#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    match syn::parse::<view::Nodes>(input) {
        Ok(nodes) => view::expand(&nodes, template_key().as_deref()).into(),
        Err(err) => {
            // A block, so several errors still form one valid expression.
            let errors = err.to_compile_error();
            quote::quote!({ #errors ::rusty::View::empty() }).into()
        }
    }
}

/// The hot-patch key of this `view!` call: the invoking file (canonical) and where the
/// invocation ends. `None` when the compiler gives no source file (then debug builds get
/// the plain code and the call is never hot-patched).
fn template_key() -> Option<String> {
    let span = proc_macro2::Span::call_site();
    let file = span.local_file()?;
    let file = std::fs::canonicalize(&file).unwrap_or(file);
    let end = span.end();
    if end.line == 0 {
        return None;
    }
    Some(view::template_key(&file, end.line, end.column))
}

/// Turns `fn Card(title: String, children: View) -> View` into a component used as
/// `<Card title="Hi">"body"</Card>` inside `view!`.
///
/// Every argument becomes a prop. Props are converted with `Into`, so a `String`
/// prop accepts a `&str` literal. A `children: View` argument receives the nested markup.
/// A link to a route of this app, checked at compile time against `app/`.
///
/// ```ignore
/// href!("/about")
/// href!("/blog/[slug]", slug = post.slug)          // a value for each `[param]`
/// href!("/docs/[...rest]", rest = &["guide", "intro"])
/// href!("/search", query = [("q", term)])          // and `fragment = "results"`
/// href!("/blog/hello#comments")                    // a concrete path works too
/// href!("/about", locale = "fr")                   // another locale (`[i18n]` in rusty.toml)
/// ```
///
/// A page link keeps the current request's locale (`/fr/about` on a French page).
///
/// Expands to a [`rusty::Href`]; every value is percent-encoded. An unknown route is
/// `RUSTY-E130` (with the nearest route), a missing or unknown parameter `RUSTY-E131`,
/// anything else `RUSTY-E132`. The route table comes from `rusty_build::generate()` in the
/// app's build.rs.
#[proc_macro]
pub fn href(input: TokenStream) -> TokenStream {
    href::expand(input.into()).into()
}

/// A translated message from `messages/{locale}.toml`, in the current request's locale.
///
/// ```ignore
/// t!("home.title")
/// t!("home.greeting", name = user.name)     // fills `{name}`
/// t!("cart.items", count = items.len())     // picks `one`/`other`/... by the locale's plural rules
/// ```
///
/// Checked at compile time against every locale in `rusty.toml`: an unknown key is
/// `RUSTY-E152`, a key missing from a locale `RUSTY-E153`, a placeholder without an argument
/// (or an argument no locale uses) `RUSTY-E154`, a plural message without `count`
/// `RUSTY-E155`. Expands to a `String`; `view!` escapes it like any text.
#[proc_macro]
pub fn t(input: TokenStream) -> TokenStream {
    t::expand(input.into()).into()
}

#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        let err = syn::Error::new(
            proc_macro2::Span::call_site(),
            "[RUSTY-V010] #[component] takes no arguments",
        );
        return err.to_compile_error().into();
    }
    match syn::parse::<syn::ItemFn>(item) {
        Ok(func) => component::expand(func).into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Turns `fn Counter(start: i32) -> View` into an island: a component that renders on the
/// server and hydrates in the browser from WASM, where its signals and `on:event` handlers run.
///
/// Islands live in `src/islands.rs` (or `src/islands/`), which `rusty dev` and `rusty build`
/// also compile to `wasm32`. Props must implement `serde::Serialize` and `Deserialize`: they
/// are serialized into the HTML (`data-props`) and read back in the browser.
#[proc_macro_attribute]
pub fn island(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        let err = syn::Error::new(
            proc_macro2::Span::call_site(),
            "[RUSTY-V019] #[island] takes no arguments",
        );
        return err.to_compile_error().into();
    }
    match syn::parse::<syn::ItemFn>(item) {
        Ok(func) => island::expand(func).into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Marks a `page.rs` function as a named Server Action: `POST ?/create` (or a
/// `_action=create` field) runs `#[action] pub async fn create(req: &Request) -> ActionResult`.
/// The page's plain `pub async fn action(..)` needs no attribute.
///
/// `#[action(csrf = false)]` lets cross-site posts in (a webhook); every other action
/// refuses them. `rusty-build` reads the attribute; the function is left as written.
#[proc_macro_attribute]
pub fn action(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr = proc_macro2::TokenStream::from(attr);
    if let Err(err) = check_action_args(attr) {
        let mut out = err.to_compile_error();
        out.extend(proc_macro2::TokenStream::from(item));
        return out.into();
    }
    match syn::parse::<syn::ItemFn>(item.clone()) {
        Ok(_) => item,
        Err(err) => syn::Error::new(
            err.span(),
            "[RUSTY-V021] #[action] goes on a `pub fn` (or `pub async fn`) in page.rs",
        )
        .to_compile_error()
        .into(),
    }
}

/// `#[action]` takes nothing or `csrf = true|false`.
fn check_action_args(attr: proc_macro2::TokenStream) -> syn::Result<()> {
    if attr.is_empty() {
        return Ok(());
    }
    let span = attr.clone().into_iter().next().map(|t| t.span());
    let bad = || {
        syn::Error::new(
            span.unwrap_or_else(proc_macro2::Span::call_site),
            "[RUSTY-V021] #[action] takes no arguments or `csrf = false`",
        )
    };
    let meta: syn::MetaNameValue = syn::parse2(attr).map_err(|_| bad())?;
    let is_bool = matches!(
        &meta.value,
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Bool(_),
            ..
        })
    );
    if !meta.path.is_ident("csrf") || !is_bool {
        return Err(syn::Error::new_spanned(
            &meta,
            "[RUSTY-V021] #[action] takes no arguments or `csrf = false`",
        ));
    }
    Ok(())
}
