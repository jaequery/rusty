use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, LitStr, Pat};

/// `#[island] pub fn Counter(start: i32) -> View { .. }` becomes
///
/// ```ignore
/// #[derive(Serialize, Deserialize)]
/// pub struct Counter { pub start: i32 }
/// impl rusty::__private::Island for Counter { const NAME = "Counter"; fn render_body(self) -> View { .. } }
/// impl rusty::Component for Counter { fn render(self) -> View { render_island(self) } }
/// rusty::__island_export!(Counter, "__rusty_island_Counter"); // the WASM entry point
/// ```
pub fn expand(func: ItemFn) -> TokenStream {
    let vis = &func.vis;
    let name = &func.sig.ident;
    let attrs = &func.attrs;

    if let Some(asyncness) = &func.sig.asyncness {
        return syn::Error::new(
            asyncness.span(),
            "[RUSTY-V018] islands cannot be async; load data in the page and pass it as a prop",
        )
        .to_compile_error();
    }
    if !func.sig.generics.params.is_empty() {
        return syn::Error::new(
            func.sig.generics.span(),
            "[RUSTY-V017] islands cannot be generic: the browser looks them up by name",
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
                if ident == "children" {
                    return syn::Error::new(
                        ident.span(),
                        "[RUSTY-V016] islands cannot take `children`: the browser re-renders an island \
                         from its props alone. Pass data as props, or wrap the island in a #[component]",
                    )
                    .to_compile_error();
                }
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
    let name_str = LitStr::new(&name.to_string(), name.span());
    let export = LitStr::new(&format!("__rusty_island_{name}"), name.span());

    quote! {
        #(#attrs)*
        #[derive(::rusty::serde::Serialize, ::rusty::serde::Deserialize)]
        #[serde(crate = "::rusty::serde")]
        #[allow(non_camel_case_types)]
        #vis struct #name {
            #(#fields,)*
        }

        impl ::rusty::__private::Island for #name {
            const NAME: &'static str = #name_str;
            fn render_body(self) -> ::rusty::View {
                #[allow(unused_variables)]
                let #name { #(#names),* } = self;
                let __rusty_out: #output = #body;
                ::rusty::IntoView::into_view(__rusty_out)
            }
        }

        impl ::rusty::Component for #name {
            fn render(self) -> ::rusty::View {
                ::rusty::__private::render_island(self)
            }
        }

        ::rusty::__island_export!(#name, #export);
    }
}
