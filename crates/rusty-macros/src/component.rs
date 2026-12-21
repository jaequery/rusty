use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, Pat};

/// `#[component] pub fn Card(title: String) -> View { .. }` becomes
///
/// ```ignore
/// pub struct Card { pub title: String }
/// impl rusty::Component for Card {
///     fn render(self) -> rusty::View {
///         let body: fn(Self) -> View = |props| { let Card { title } = props; .. };
///         // Outside an island: just the body. Inside one: its own fiber (state, re-renders),
///         // with a re-render thunk when the props are `Clone` (autoref specialization).
///     }
/// }
/// ```
pub fn expand(func: ItemFn) -> TokenStream {
    let vis = &func.vis;
    let name = &func.sig.ident;
    let attrs = &func.attrs;
    let (impl_generics, ty_generics, where_clause) = func.sig.generics.split_for_impl();
    let generics = &func.sig.generics;

    if func.sig.asyncness.is_some() {
        return syn::Error::new(
            func.sig.asyncness.span(),
            "[RUSTY-V011] components cannot be async; load data in the page and pass it as a prop",
        )
        .to_compile_error();
    }

    let mut fields = Vec::new();
    let mut names = Vec::new();
    for arg in &func.sig.inputs {
        match arg {
            FnArg::Receiver(r) => {
                return syn::Error::new(r.span(), "[RUSTY-V012] a component cannot take `self`")
                    .to_compile_error();
            }
            FnArg::Typed(pt) => {
                let ident = match &*pt.pat {
                    Pat::Ident(pi) => &pi.ident,
                    other => {
                        return syn::Error::new(
                            other.span(),
                            "[RUSTY-V013] component props must be plain names, like `title: String`",
                        )
                        .to_compile_error();
                    }
                };
                let ty = &pt.ty;
                let field_attrs = &pt.attrs;
                fields.push(quote! { #(#field_attrs)* pub #ident: #ty });
                names.push(ident.clone());
            }
        }
    }

    let output = match &func.sig.output {
        syn::ReturnType::Default => quote_spanned! { func.sig.span()=> ::rusty::View },
        syn::ReturnType::Type(_, ty) => quote! { #ty },
    };
    let body = &func.block;
    let name_str = syn::LitStr::new(&name.to_string(), name.span());
    // Inside an island, a component whose props all clone keeps a thunk to re-render on its
    // own. Generic components cannot box a closure over their type parameters: their
    // updates re-render the nearest ancestor that can.
    // A `View` prop (`children`) is markup the parent rendered, components inside it
    // included: re-rendering alone would show a stale copy, so such components re-render
    // through their parent.
    let takes_view = func.sig.inputs.iter().any(|arg| match arg {
        FnArg::Typed(pt) => names_view(&pt.ty),
        FnArg::Receiver(_) => false,
    });
    let thunk = if func.sig.generics.params.is_empty() && !takes_view {
        let fresh: Vec<_> = names
            .iter()
            // Through the probe again: a direct `Clone::clone` would not compile for props
            // that do not clone, even in this arm (which then never runs).
            .map(|n| quote! { ::core::option::Option::unwrap((&::rusty::__private::Probe(&#n)).__rusty_clone()) })
            .collect();
        quote! {
            #[allow(unused_imports)]
            use ::rusty::__private::{ProbeClone as _, ProbeNone as _};
            let #name { #(#names),* } = &self;
            #[allow(unreachable_patterns, unused_variables)]
            let __rusty_thunk: ::core::option::Option<::std::rc::Rc<dyn ::core::ops::Fn() -> ::rusty::View>> =
                match ( #( (&::rusty::__private::Probe(#names)).__rusty_clone(), )* ) {
                    ( #( ::core::option::Option::Some(#names), )* ) => ::core::option::Option::Some(
                        ::std::rc::Rc::new(move || __rusty_body(#name { #(#names: #fresh),* })),
                    ),
                    _ => ::core::option::Option::None,
                };
            let __rusty_props = self;
        }
    } else {
        quote! {
            let __rusty_thunk = ::core::option::Option::None;
            let __rusty_props = self;
        }
    };

    quote! {
        #(#attrs)*
        #[allow(non_camel_case_types)]
        #vis struct #name #generics #where_clause {
            #(#fields,)*
        }

        impl #impl_generics ::rusty::Component for #name #ty_generics #where_clause {
            fn render(self) -> ::rusty::View {
                let __rusty_body: fn(Self) -> ::rusty::View = |__rusty_props| {
                    #[allow(unused_variables)]
                    let #name { #(#names),* } = __rusty_props;
                    let __rusty_out: #output = #body;
                    ::rusty::IntoView::into_view(__rusty_out)
                };
                if !::rusty::__private::in_island() {
                    return __rusty_body(self);
                }
                #thunk
                ::rusty::__private::render_component(#name_str, __rusty_props, __rusty_body, __rusty_thunk)
            }
        }
    }
}

/// Whether `ty` mentions `View` (`View`, `rusty::View`, `Option<View>`, `(View, i32)`, ...).
fn names_view(ty: &syn::Type) -> bool {
    fn walk(ts: proc_macro2::TokenStream) -> bool {
        ts.into_iter().any(|t| match t {
            proc_macro2::TokenTree::Ident(i) => i == "View",
            proc_macro2::TokenTree::Group(g) => walk(g.stream()),
            _ => false,
        })
    }
    walk(quote::ToTokens::to_token_stream(ty))
}
