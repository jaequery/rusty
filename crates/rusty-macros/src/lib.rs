//! Procedural macros for Rusty.
//!
//! * [`view!`] turns JSX-like markup into a `rusty::View` (HTML rendered on the server).
//! * [`#[component]`](macro@component) turns a function into a component usable as `<Name prop=value />`.
//! * [`#[island]`](macro@island) makes a component interactive: server-rendered, hydrated from WASM.
//!
//! Use them through the `rusty` crate (`use rusty::prelude::*;`), not directly.

mod component;
mod island;
mod view;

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
        Ok(nodes) => view::expand(&nodes).into(),
        Err(err) => {
            // A block, so several errors still form one valid expression.
            let errors = err.to_compile_error();
            quote::quote!({ #errors ::rusty::View::empty() }).into()
        }
    }
}

/// Turns `fn Card(title: String, children: View) -> View` into a component used as
/// `<Card title="Hi">"body"</Card>` inside `view!`.
///
/// Every argument becomes a prop. Props are converted with `Into`, so a `String`
/// prop accepts a `&str` literal. A `children: View` argument receives the nested markup.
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
