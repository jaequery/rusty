//! `t!("home.title", name = user)`: a message from `messages/{locale}.toml`, checked at
//! compile time against every locale in `rusty.toml`.
//!
//! The expansion holds every locale's text and picks one at run time by the current
//! locale (`rusty::i18n::current_locale`), so it needs no catalog at run time. Every
//! argument is evaluated once, formatted with `Display`, and the result is a `String`
//! (escaped by `view!` like any text).

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use rusty_build::i18n::{self, Catalog, Config, Message, Piece};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{Expr, Ident, LitStr, Token};

/// The argument that picks a plural form.
const COUNT: &str = "count";

struct Arg {
    name: Ident,
    value: Expr,
}

struct Input {
    key: LitStr,
    args: Vec<Arg>,
}

impl Parse for Input {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.is_empty() {
            return Err(input.error(
                "[RUSTY-E157] t! takes a message key: `t!(\"home.title\")` or `t!(\"home.greeting\", name = user)`",
            ));
        }
        let key: LitStr = input.parse().map_err(|e| {
            syn::Error::new(
                e.span(),
                "[RUSTY-E157] t! takes a string literal key first: `t!(\"home.title\")`",
            )
        })?;
        let mut args: Vec<Arg> = Vec::new();
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let name: Ident = input.parse().map_err(|e| {
                syn::Error::new(
                    e.span(),
                    "[RUSTY-E157] expected `name = value` (or a variable named like the placeholder)",
                )
            })?;
            let value = if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                input.parse::<Expr>()?
            } else {
                syn::parse_quote_spanned!(name.span()=> #name)
            };
            if args.iter().any(|a| a.name == name) {
                return Err(syn::Error::new(
                    name.span(),
                    format!("[RUSTY-E157] `{name}` is given twice"),
                ));
            }
            args.push(Arg { name, value });
        }
        Ok(Input { key, args })
    }
}

pub fn expand(input: TokenStream) -> TokenStream {
    match expand_inner(input) {
        Ok(ts) => ts,
        Err(e) => e.to_compile_error(),
    }
}

/// The app's config, found from the crate being compiled.
pub fn config(span: Span) -> syn::Result<Config> {
    let start = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    match i18n::find_config(std::path::Path::new(&start)) {
        Ok(Some(config)) => Ok(config),
        Ok(None) => Err(syn::Error::new(
            span,
            "[RUSTY-E157] this crate has no locales: add `rusty.toml` with `[i18n]\\nlocales = [\"en\", \"fr\"]` next to Cargo.toml",
        )),
        Err(e) => Err(syn::Error::new(span, e.to_string())),
    }
}

/// `const _: &[u8] = include_bytes!(..)` for each file, so rustc rebuilds when it changes.
pub fn track(files: impl IntoIterator<Item = std::path::PathBuf>) -> TokenStream {
    let mut out = TokenStream::new();
    for f in files {
        let p = f.to_string_lossy().to_string();
        out.extend(quote! { const _: &[u8] = ::core::include_bytes!(#p); });
    }
    out
}

fn expand_inner(input: TokenStream) -> syn::Result<TokenStream> {
    let input: Input = syn::parse2(input)?;
    let key_span = input.key.span();
    let key = input.key.value();
    let config = config(key_span)?;
    let catalogs = cached_catalogs(&config).map_err(|e| syn::Error::new(key_span, e))?;
    if catalogs.is_empty() {
        return Err(syn::Error::new(
            key_span,
            format!(
                "[RUSTY-E152] no message `{key}`: there is no messages/ folder; create messages/{}.toml",
                config.default_locale
            ),
        ));
    }

    // The key: known, and in every locale.
    let found: Vec<(&Catalog, &Message)> = catalogs
        .iter()
        .filter_map(|c| c.messages.get(&key).map(|m| (c, m)))
        .collect();
    if found.is_empty() {
        let mut msg = format!("[RUSTY-E152] no message `{key}` in messages/");
        if let Some(c) = catalogs.iter().find(|c| c.groups.contains(&key)) {
            let inside: Vec<String> = c
                .messages
                .keys()
                .filter(|k| k.starts_with(&format!("{key}.")))
                .take(5)
                .map(|k| format!("`{k}`"))
                .collect();
            msg = format!(
                "[RUSTY-E152] `{key}` is a group of messages in {}, not a message: name one of {}",
                c.file,
                inside.join(", ")
            );
        } else {
            let keys = catalogs.iter().flat_map(|c| c.messages.keys().cloned());
            let unique: std::collections::BTreeSet<String> = keys.collect();
            if let Some(s) = crate::href::suggest(&key, unique.into_iter()) {
                msg.push_str(&format!("; did you mean `{s}`?"));
            } else {
                msg.push_str(&format!(
                    "; add it to every file: {}",
                    catalogs
                        .iter()
                        .map(|c| c.file.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        return Err(syn::Error::new(key_span, msg));
    }
    let missing: Vec<&Catalog> = catalogs
        .iter()
        .filter(|c| !c.messages.contains_key(&key))
        .collect();
    if !missing.is_empty() {
        let (first, _) = found[0];
        return Err(syn::Error::new(
            key_span,
            format!(
                "[RUSTY-E153] message `{key}` (in {}) is missing from {} (locale {}): add it there",
                first.file,
                missing
                    .iter()
                    .map(|c| c.file.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                missing
                    .iter()
                    .map(|c| format!("`{}`", c.locale))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }

    // Placeholders and arguments.
    let given: Vec<String> = input.args.iter().map(|a| a.name.to_string()).collect();
    let mut used = std::collections::BTreeSet::new();
    let mut plural = false;
    for (catalog, message) in &found {
        if matches!(message, Message::Plural(_)) {
            plural = true;
            if !given.iter().any(|g| g == COUNT) {
                let line = catalog.lines.get(&key).copied().unwrap_or(0);
                return Err(syn::Error::new(
                    key_span,
                    format!(
                        "[RUSTY-E155] `{key}` is a plural message ({}:{line}): pass the number that picks the form, `t!(\"{key}\", count = n)`",
                        catalog.file
                    ),
                ));
            }
        }
        for arg in message.args() {
            if !given.contains(&arg) {
                let line = catalog.lines.get(&key).copied().unwrap_or(0);
                return Err(syn::Error::new(
                    key_span,
                    format!(
                        "[RUSTY-E154] message `{key}` uses `{{{arg}}}` in {}:{line}, but t! does not pass it: write `t!(\"{key}\", {arg} = …)`",
                        catalog.file
                    ),
                ));
            }
            used.insert(arg);
        }
    }
    for arg in &input.args {
        let name = arg.name.to_string();
        if !used.contains(&name) && !(plural && name == COUNT) {
            let all: Vec<String> = used.iter().map(|u| format!("`{{{u}}}`")).collect();
            let takes = if all.is_empty() {
                "it has no placeholders".to_string()
            } else {
                format!("it uses {}", all.join(", "))
            };
            return Err(syn::Error::new(
                arg.name.span(),
                format!(
                    "[RUSTY-E154] message `{key}` has no placeholder `{{{name}}}` in any locale ({takes}); remove the argument or add `{{{name}}}` to the messages"
                ),
            ));
        }
    }

    // The expansion.
    let bind = |name: &str| format_ident!("__rusty_t_{}", name, span = Span::mixed_site());
    let lets = input.args.iter().map(|a| {
        let id = bind(&a.name.to_string());
        let v = &a.value;
        quote_spanned! {v.span()=> let #id = &(#v); }
    });
    let text = |pieces: &[Piece]| -> TokenStream {
        let mut fmt = String::new();
        let mut args = Vec::new();
        for p in pieces {
            match p {
                Piece::Text(t) => fmt.push_str(&t.replace('{', "{{").replace('}', "}}")),
                Piece::Arg(a) => {
                    fmt.push_str("{}");
                    args.push(bind(a));
                }
            }
        }
        if args.is_empty() {
            let lit = pieces
                .iter()
                .map(|p| match p {
                    Piece::Text(t) => t.as_str(),
                    Piece::Arg(_) => "",
                })
                .collect::<String>();
            quote! { ::std::string::String::from(#lit) }
        } else {
            quote! { ::std::format!(#fmt, #(#args),*) }
        }
    };
    let body = |catalog: &Catalog, message: &Message| -> TokenStream {
        match message {
            Message::Text(p) => text(p),
            Message::Plural(forms) => {
                let count = bind(COUNT);
                let locale = &catalog.locale;
                let arms = forms.iter().filter(|(c, _)| *c != "other").map(|(cat, p)| {
                    let variant = format_ident!("{}", capitalize(cat));
                    let t = text(p);
                    quote! { ::rusty::__private::i18n::Plural::#variant => #t, }
                });
                let other = text(&forms["other"]);
                quote! {
                    match ::rusty::__private::i18n::plural(#locale, #count) {
                        #(#arms)*
                        _ => #other,
                    }
                }
            }
        }
    };
    let default = &config.default_locale;
    let mut arms = Vec::new();
    let mut fallback = quote! { ::std::string::String::new() };
    for (catalog, message) in &found {
        let b = body(catalog, message);
        if catalog.locale == *default {
            fallback = b;
        } else {
            let l = &catalog.locale;
            arms.push(quote! { #l => #b, });
        }
    }
    let mut files = vec![config.root.join(i18n::CONFIG_FILE)];
    files.extend(catalogs.iter().map(|c| c.abs.clone()));
    let track = track(files);
    Ok(quote! {
        {
            #track
            #(#lets)*
            match ::rusty::__private::i18n::locale_or(#default) {
                #(#arms)*
                _ => #fallback,
            }
        }
    })
}

/// The catalogs of `config`, parsed once per compiler process while the files are unchanged
/// (every `t!` of a crate would otherwise re-read and re-parse them).
fn cached_catalogs(config: &Config) -> Result<Vec<Catalog>, String> {
    use std::sync::Mutex;
    type Stamp = Vec<(std::path::PathBuf, Option<(std::time::SystemTime, u64)>)>;
    static CACHE: Mutex<Option<(Stamp, Vec<Catalog>)>> = Mutex::new(None);
    let stamp: Stamp = std::iter::once(config.root.join(i18n::MESSAGES_DIR))
        .chain(config.locales.iter().map(|l| {
            config
                .root
                .join(i18n::MESSAGES_DIR)
                .join(format!("{l}.toml"))
        }))
        .map(|p| {
            let meta = std::fs::metadata(&p)
                .ok()
                .and_then(|m| Some((m.modified().ok()?, m.len())));
            (p, meta)
        })
        .collect();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, catalogs)) = cache.as_ref() {
        if *s == stamp {
            return Ok(catalogs.clone());
        }
    }
    let catalogs = i18n::load_catalogs(config).map_err(|e| e.to_string())?;
    *cache = Some((stamp, catalogs.clone()));
    Ok(catalogs)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}
