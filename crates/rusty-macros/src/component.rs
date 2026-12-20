use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{FnArg, ItemFn, Pat};

/// `#[component] pub fn Card(title: String) -> View { .. }` becomes
///
/// ```ignore
/// pub struct Card { pub title: String }
/// impl rusty::Component for Card {
///     fn render(self) -> rusty::View { let Card { title } = self; .. }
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

    quote! {
        #(#attrs)*
        #[allow(non_camel_case_types)]
        #vis struct #name #generics #where_clause {
            #(#fields,)*
        }

        impl #impl_generics ::rusty::Component for #name #ty_generics #where_clause {
            fn render(self) -> ::rusty::View {
                #[allow(unused_variables)]
                let #name { #(#names),* } = self;
                let __rusty_out: #output = #body;
                ::rusty::IntoView::into_view(__rusty_out)
            }
        }
    }
}
