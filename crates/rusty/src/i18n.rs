//! Internationalization: locale-prefixed routing, locale detection, plural rules and the
//! runtime side of `t!`.
//!
//! An app turns it on in `rusty.toml` at the crate root:
//!
//! ```toml
//! [i18n]
//! locales = ["en", "fr"]      # the first one is the default unless `default_locale` says otherwise
//! default_locale = "en"
//! prefix_default = false      # true: every page lives under /{locale}/, `/` redirects
//! base_url = "https://example.com"  # optional: absolute hreflang URLs
//! ```
//!
//! `rusty-build` bakes it into the generated `app()` ([`crate::App::with_i18n`]). Every page
//! is then served under `/{locale}/…` as well (the default locale unprefixed unless
//! `prefix_default`), [`Request::locale`] gives the active locale (path, then the
//! `rusty-locale` cookie, then `Accept-Language`, then the default), page links from
//! `routes::…` and `href!` keep it, and every page gets `<html lang>`, `hreflang`
//! alternates and `og:locale`. Messages live in `messages/{locale}.toml` and are read with
//! `t!("home.title", name = user)`, checked at compile time.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::sync::RwLock;
use std::task::{Context, Poll};

use crate::http::Request;

/// The cookie that remembers a visitor's chosen locale (`rusty-locale=fr`).
pub const LOCALE_COOKIE: &str = "rusty-locale";

/// The locales of an app, from `[i18n]` in `rusty.toml` (set by the generated `app()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct I18n {
    locales: &'static [&'static str],
    default_locale: &'static str,
    prefix_default: bool,
    base_url: Option<&'static str>,
}

impl I18n {
    /// `locales` with `default_locale` (one of them) served without a prefix.
    pub const fn new(locales: &'static [&'static str], default_locale: &'static str) -> Self {
        I18n {
            locales,
            default_locale,
            prefix_default: false,
            base_url: None,
        }
    }

    /// Whether the default locale gets a prefix too (`/en/about`); unprefixed page URLs
    /// then redirect to the detected locale.
    pub const fn prefix_default(mut self, on: bool) -> Self {
        self.prefix_default = on;
        self
    }

    /// The site's origin (`https://example.com`), for absolute `hreflang` URLs.
    pub const fn base_url(mut self, url: &'static str) -> Self {
        self.base_url = Some(url);
        self
    }

    /// Every locale, the default included, in `rusty.toml` order.
    pub fn locales(&self) -> &'static [&'static str] {
        self.locales
    }

    /// The default locale.
    pub fn default_locale(&self) -> &'static str {
        self.default_locale
    }

    /// Whether the default locale is prefixed too.
    pub fn prefixes_default(&self) -> bool {
        self.prefix_default
    }

    /// `base_url` from `rusty.toml`, without a trailing `/`.
    pub fn site_url(&self) -> Option<&'static str> {
        self.base_url.map(|u| u.trim_end_matches('/'))
    }

    /// The configured locale equal to `tag` (exactly), if any.
    pub fn find(&self, tag: &str) -> Option<&'static str> {
        self.locales.iter().copied().find(|l| *l == tag)
    }

    /// The URL prefix of `locale` (`/fr`), or `""` for the unprefixed default.
    pub fn prefix(&self, locale: &str) -> String {
        if locale == self.default_locale && !self.prefix_default {
            String::new()
        } else {
            format!("/{locale}")
        }
    }

    /// Splits a leading locale segment off `path`: `/fr/about` → `(Some("fr"), "/about")`,
    /// `/fr` → `(Some("fr"), "/")`, `/about` → `(None, "/about")`.
    pub fn split<'p>(&self, path: &'p str) -> (Option<&'static str>, &'p str) {
        let trimmed = path.trim_start_matches('/');
        let first = trimmed.split(['/', '?', '#']).next().unwrap_or("");
        let Some(locale) = self.find(first) else {
            return (None, path);
        };
        let rest = &trimmed[first.len()..];
        if rest.is_empty() || rest.starts_with(['?', '#']) {
            // `/fr` → `/`; `/fr?x` → `?x` (`localize` puts the `/` back).
            return (Some(locale), if rest.is_empty() { "/" } else { rest });
        }
        (Some(locale), rest)
    }

    /// `path` (a root-relative URL, maybe with a query or fragment) in `locale`: any locale
    /// prefix it has is replaced. `/about` → `/fr/about`, `/` → `/fr`.
    pub fn localize(&self, path: &str, locale: &str) -> String {
        let (_, bare) = self.split(path);
        let prefix = self.prefix(locale);
        if prefix.is_empty() {
            return if bare.starts_with('/') {
                bare.to_string()
            } else {
                format!("/{bare}")
            };
        }
        if bare == "/" {
            return prefix;
        }
        if bare.starts_with(['?', '#']) || bare.starts_with("/?") || bare.starts_with("/#") {
            return format!("{prefix}{}", bare.trim_start_matches('/'));
        }
        format!("{prefix}{bare}")
    }

    /// The locale for a request without one in its path: the `rusty-locale` cookie, then
    /// `Accept-Language`, then the default. Reads nothing that marks a page personal: the
    /// page cache keys by locale instead.
    pub(crate) fn detect(&self, req: &Request) -> &'static str {
        if let Some(locale) = req
            .cookie_untracked(LOCALE_COOKIE)
            .and_then(|v| self.find(v.trim()))
        {
            return locale;
        }
        if let Some(locale) = req
            .header_untracked("accept-language")
            .and_then(|h| self.negotiate(h))
        {
            return locale;
        }
        self.default_locale
    }

    /// The best configured locale for an `Accept-Language` header: by `q`, an exact tag
    /// first, then the same language (`fr-CH` → `fr`, `pt` → `pt-BR`).
    pub fn negotiate(&self, header: &str) -> Option<&'static str> {
        let mut ranges: Vec<(f32, usize, String)> = header
            .split(',')
            .enumerate()
            .filter_map(|(i, part)| {
                let mut pieces = part.split(';');
                let tag = pieces.next()?.trim().to_ascii_lowercase();
                if tag.is_empty() || tag == "*" {
                    return None;
                }
                let q = pieces
                    .filter_map(|p| p.trim().strip_prefix("q="))
                    .find_map(|q| q.trim().parse::<f32>().ok())
                    .unwrap_or(1.0);
                (q > 0.0).then_some((q, i, tag))
            })
            .collect();
        ranges.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let lang = |t: &str| {
            t.split(['-', '_'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
        };
        for (_, _, tag) in &ranges {
            if let Some(l) = self.locales.iter().find(|l| l.eq_ignore_ascii_case(tag)) {
                return Some(l);
            }
            if let Some(l) = self.locales.iter().find(|l| lang(l) == lang(tag)) {
                return Some(l);
            }
        }
        None
    }
}

static CONFIG: RwLock<Option<&'static I18n>> = RwLock::new(None);

/// Records the app's locales for links built outside a request ([`crate::Href::locale`]).
pub(crate) fn install(config: &'static I18n) {
    *CONFIG.write().unwrap_or_else(|e| e.into_inner()) = Some(config);
}

/// The app's locales, if it has any.
pub fn config() -> Option<&'static I18n> {
    *CONFIG.read().unwrap_or_else(|e| e.into_inner())
}

/// The app's locales and the active one, while a request is answered.
pub(crate) type Active = (&'static I18n, &'static str);

thread_local! {
    static CURRENT: Cell<Option<Active>> = const { Cell::new(None) };
}

/// The app's config and locale of the request answered on this thread.
pub(crate) fn current() -> Option<Active> {
    CURRENT.with(Cell::get)
}

/// The locale of the request being answered on this thread (set while pages, layouts,
/// middleware, handlers and `<Suspense>` sections run). In the browser (islands), the
/// page's `<html lang>`. `None` outside a request, or when the app has no locales.
pub fn current_locale() -> Option<&'static str> {
    if let Some((_, l)) = current() {
        return Some(l);
    }
    #[cfg(feature = "hydrate")]
    {
        browser_locale()
    }
    #[cfg(not(feature = "hydrate"))]
    {
        None
    }
}

#[cfg(feature = "hydrate")]
fn browser_locale() -> Option<&'static str> {
    thread_local! {
        static LANG: Option<&'static str> = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
            .and_then(|e| e.get_attribute("lang"))
            .filter(|l| !l.is_empty())
            .map(|l| &*Box::leak(l.into_boxed_str()));
    }
    LANG.with(|l| *l)
}

/// The current locale, or `default` (used by `t!`).
#[doc(hidden)]
pub fn locale_or(default: &'static str) -> &'static str {
    current_locale().unwrap_or(default)
}

/// Runs `f` with `locale` as the current locale (restored afterwards).
pub(crate) fn with_locale<R>(active: Option<Active>, f: impl FnOnce() -> R) -> R {
    let prev = CURRENT.with(|c| c.replace(active));
    struct Restore(Option<Active>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(prev);
    f()
}

/// Polls `inner` with `locale` as the current locale.
pub(crate) struct WithLocale<F> {
    locale: Option<Active>,
    inner: Pin<Box<F>>,
}

impl<F: Future> WithLocale<F> {
    pub(crate) fn new(locale: Option<Active>, inner: F) -> Self {
        WithLocale {
            locale,
            inner: Box::pin(inner),
        }
    }
}

impl<F: Future> Future for WithLocale<F> {
    type Output = F::Output;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let locale = self.locale;
        with_locale(locale, || self.inner.as_mut().poll(cx))
    }
}

/// A CLDR plural category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plural {
    /// `zero`
    Zero,
    /// `one`
    One,
    /// `two`
    Two,
    /// `few`
    Few,
    /// `many`
    Many,
    /// `other` (every locale has it; the fallback for a missing category).
    Other,
}

/// A number a plural message can be chosen by (`t!("cart.items", count = n)`).
pub trait PluralCount {
    /// The absolute value when it is a whole number, else `None` (always `other`).
    fn whole(&self) -> Option<u64>;
}

macro_rules! unsigned_count {
    ($($t:ty),*) => {$(
        impl PluralCount for $t {
            fn whole(&self) -> Option<u64> {
                u64::try_from(*self).ok()
            }
        }
    )*};
}
macro_rules! signed_count {
    ($($t:ty),*) => {$(
        impl PluralCount for $t {
            fn whole(&self) -> Option<u64> {
                u64::try_from(self.unsigned_abs()).ok()
            }
        }
    )*};
}
unsigned_count!(u8, u16, u32, u64, u128, usize);
signed_count!(i8, i16, i32, i64, i128, isize);

impl PluralCount for f64 {
    fn whole(&self) -> Option<u64> {
        (self.is_finite() && self.fract() == 0.0 && self.abs() < 1e18).then(|| self.abs() as u64)
    }
}

impl PluralCount for f32 {
    fn whole(&self) -> Option<u64> {
        f64::from(*self).whole()
    }
}

impl<T: PluralCount + ?Sized> PluralCount for &T {
    fn whole(&self) -> Option<u64> {
        (**self).whole()
    }
}

/// The plural category of `count` in `locale` (the CLDR cardinal rules for whole numbers,
/// by language: `fr-CA` uses the `fr` rules). A fraction is always [`Plural::Other`].
pub fn plural(locale: &str, count: &(impl PluralCount + ?Sized)) -> Plural {
    let Some(n) = count.whole() else {
        return Plural::Other;
    };
    let lang = locale
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let (n10, n100) = (n % 10, n % 100);
    match lang.as_str() {
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" | "lo" | "my" | "km" | "yue" => {
            Plural::Other
        }
        "fr" => match n {
            0 | 1 => Plural::One,
            _ if n % 1_000_000 == 0 => Plural::Many,
            _ => Plural::Other,
        },
        "pt" | "hi" | "bn" | "fa" | "gu" | "kn" | "zu" | "am" => match n {
            0 | 1 => Plural::One,
            _ => Plural::Other,
        },
        "ru" | "uk" | "be" => {
            if n10 == 1 && n100 != 11 {
                Plural::One
            } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
                Plural::Few
            } else {
                Plural::Many
            }
        }
        "pl" => {
            if n == 1 {
                Plural::One
            } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
                Plural::Few
            } else {
                Plural::Many
            }
        }
        "cs" | "sk" => match n {
            1 => Plural::One,
            2..=4 => Plural::Few,
            _ => Plural::Other,
        },
        "ar" => match (n, n100) {
            (0, _) => Plural::Zero,
            (1, _) => Plural::One,
            (2, _) => Plural::Two,
            (_, 3..=10) => Plural::Few,
            (_, 11..=99) => Plural::Many,
            _ => Plural::Other,
        },
        "he" | "iw" => match n {
            1 => Plural::One,
            2 => Plural::Two,
            _ => Plural::Other,
        },
        "cy" => match n {
            0 => Plural::Zero,
            1 => Plural::One,
            2 => Plural::Two,
            3 => Plural::Few,
            6 => Plural::Many,
            _ => Plural::Other,
        },
        "ga" => match n {
            1 => Plural::One,
            2 => Plural::Two,
            3..=6 => Plural::Few,
            7..=10 => Plural::Many,
            _ => Plural::Other,
        },
        "lv" => {
            if n10 == 0 || (11..=19).contains(&n100) {
                Plural::Zero
            } else if n10 == 1 && n100 != 11 {
                Plural::One
            } else {
                Plural::Other
            }
        }
        "lt" => {
            if n10 == 1 && !(11..=19).contains(&n100) {
                Plural::One
            } else if (2..=9).contains(&n10) && !(11..=19).contains(&n100) {
                Plural::Few
            } else {
                Plural::Other
            }
        }
        "ro" => {
            if n == 1 {
                Plural::One
            } else if n == 0 || (1..=19).contains(&n100) {
                Plural::Few
            } else {
                Plural::Other
            }
        }
        "hr" | "sr" | "bs" => {
            if n10 == 1 && n100 != 11 {
                Plural::One
            } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
                Plural::Few
            } else {
                Plural::Other
            }
        }
        "sl" => match n100 {
            1 => Plural::One,
            2 => Plural::Two,
            3 | 4 => Plural::Few,
            _ => Plural::Other,
        },
        _ => {
            if n == 1 {
                Plural::One
            } else {
                Plural::Other
            }
        }
    }
}

/// The `<head>` tags for a page in `locale` at the unprefixed `path` (with its `query`):
/// one `hreflang` alternate per locale plus `x-default`, and `og:locale` with its
/// alternates (unless the page set `og:locale` itself).
pub(crate) fn head_tags(
    config: &I18n,
    locale: &str,
    path: &str,
    query: &str,
    og_locale_set: bool,
) -> String {
    let base = config.site_url().unwrap_or("");
    let query = if query.is_empty() {
        String::new()
    } else {
        format!("?{query}")
    };
    let url = |l: &str| {
        let local = config.localize(path, l);
        crate::escape(&format!("{base}{local}{query}")).to_string()
    };
    let mut out = String::new();
    for l in config.locales {
        out.push_str(&format!(
            "<link rel=\"alternate\" hreflang=\"{}\" href=\"{}\">",
            crate::escape(l),
            url(l)
        ));
    }
    out.push_str(&format!(
        "<link rel=\"alternate\" hreflang=\"x-default\" href=\"{}\">",
        url(config.default_locale)
    ));
    if !og_locale_set {
        let og = |l: &str| crate::escape(&l.replace('-', "_")).to_string();
        out.push_str(&format!(
            "<meta property=\"og:locale\" content=\"{}\">",
            og(locale)
        ));
        for l in config.locales.iter().filter(|l| **l != locale) {
            out.push_str(&format!(
                "<meta property=\"og:locale:alternate\" content=\"{}\">",
                og(l)
            ));
        }
    }
    out
}

/// Sets `lang="{locale}"` on the document's `<html>` tag (replacing the one it has).
pub(crate) fn set_html_lang(html: &mut String, locale: &str) {
    let Some(start) = find_html_tag(html) else {
        return;
    };
    let Some(len) = html[start..].find('>') else {
        return;
    };
    let tag_end = start + len;
    let tag = &html[start..tag_end];
    let lang = format!(" lang=\"{}\"", crate::escape(locale));
    // An existing `lang="…"` (or `lang='…'`) is replaced.
    let lower = tag.to_ascii_lowercase();
    if let Some(i) = lower.find(" lang=") {
        let value_start = i + " lang=".len();
        let quote = tag[value_start..].chars().next();
        let value_end = match quote {
            Some(q @ ('"' | '\'')) => tag[value_start + 1..]
                .find(q)
                .map(|e| value_start + 1 + e + 1),
            _ => Some(
                tag[value_start..]
                    .find([' ', '/'])
                    .map_or(tag.len(), |e| value_start + e),
            ),
        };
        if let Some(value_end) = value_end {
            html.replace_range(start + i..start + value_end, &lang);
            return;
        }
    }
    html.insert_str(start + "<html".len(), &lang);
}

fn find_html_tag(html: &str) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<html") {
        let at = from + i;
        let next = lower.as_bytes().get(at + 5).copied();
        if matches!(next, Some(b' ' | b'>' | b'\n' | b'\t' | b'\r' | b'/')) {
            return Some(at);
        }
        from = at + 5;
    }
    None
}

/// Rewrites the links of the `/llms.txt` index for `locale`: `](/about)` → `](/fr/about)`.
pub(crate) fn localize_llms_txt(config: &I18n, text: &str, locale: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("](/") {
        out.push_str(&rest[..i + 2]);
        rest = &rest[i + 2..];
        let end = rest.find(')').unwrap_or(rest.len());
        let link = &rest[..end];
        if link.starts_with("/_rusty/") || link == "/AGENTS.md" || link == "/llms.txt" {
            out.push_str(link);
        } else {
            out.push_str(&config.localize(link, locale));
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: I18n = I18n::new(&["en", "fr", "pt-BR"], "en");

    #[test]
    fn splits_and_localizes_paths() {
        assert_eq!(CFG.split("/fr/about"), (Some("fr"), "/about"));
        assert_eq!(CFG.split("/fr"), (Some("fr"), "/"));
        assert_eq!(CFG.split("/fr/"), (Some("fr"), "/"));
        assert_eq!(CFG.split("/about"), (None, "/about"));
        assert_eq!(CFG.split("/french"), (None, "/french"));
        assert_eq!(CFG.localize("/about", "fr"), "/fr/about");
        assert_eq!(CFG.localize("/", "fr"), "/fr");
        assert_eq!(CFG.localize("/?q=1", "fr"), "/fr?q=1");
        assert_eq!(CFG.localize("/fr/about", "en"), "/about");
        assert_eq!(CFG.localize("/fr", "en"), "/");
        assert_eq!(
            CFG.localize("/fr/about?x=1#t", "pt-BR"),
            "/pt-BR/about?x=1#t"
        );
        let all = CFG.prefix_default(true);
        assert_eq!(all.localize("/", "en"), "/en");
        assert_eq!(all.localize("/fr/x", "en"), "/en/x");
    }

    #[test]
    fn negotiates_accept_language() {
        assert_eq!(CFG.negotiate("fr-CH, fr;q=0.9, en;q=0.8"), Some("fr"));
        assert_eq!(CFG.negotiate("de, en;q=0.5"), Some("en"));
        assert_eq!(CFG.negotiate("en;q=0.2, fr;q=0.9"), Some("fr"));
        assert_eq!(CFG.negotiate("pt"), Some("pt-BR"));
        assert_eq!(CFG.negotiate("de, *"), None);
        assert_eq!(CFG.negotiate("fr;q=0"), None);
    }

    #[test]
    fn plural_rules() {
        assert_eq!(plural("en", &1), Plural::One);
        assert_eq!(plural("en", &0), Plural::Other);
        assert_eq!(plural("en-GB", &2), Plural::Other);
        assert_eq!(plural("fr", &0), Plural::One);
        assert_eq!(plural("fr", &1), Plural::One);
        assert_eq!(plural("fr", &2), Plural::Other);
        assert_eq!(plural("ru", &21), Plural::One);
        assert_eq!(plural("ru", &3), Plural::Few);
        assert_eq!(plural("ru", &11), Plural::Many);
        assert_eq!(plural("pl", &22), Plural::Few);
        assert_eq!(plural("pl", &25), Plural::Many);
        assert_eq!(plural("ar", &0), Plural::Zero);
        assert_eq!(plural("ar", &105), Plural::Few);
        assert_eq!(plural("ja", &1), Plural::Other);
        assert_eq!(plural("en", &1.5), Plural::Other);
        assert_eq!(plural("en", &-1), Plural::One);
    }

    #[test]
    fn sets_html_lang() {
        let mut h = "<!DOCTYPE html><html lang=\"en\" class=\"x\"><head>".to_string();
        set_html_lang(&mut h, "fr");
        assert_eq!(h, "<!DOCTYPE html><html lang=\"fr\" class=\"x\"><head>");
        let mut h = "<html><body>".to_string();
        set_html_lang(&mut h, "pt-BR");
        assert_eq!(h, "<html lang=\"pt-BR\"><body>");
        let mut h = "<htmlx><p>no</p>".to_string();
        set_html_lang(&mut h, "fr");
        assert_eq!(h, "<htmlx><p>no</p>");
    }

    #[test]
    fn head_tags_list_every_locale() {
        let tags = head_tags(&CFG.base_url("https://x.dev/"), "fr", "/about", "", false);
        assert!(
            tags.contains(r#"hreflang="en" href="https://x.dev/about""#),
            "{tags}"
        );
        assert!(
            tags.contains(r#"hreflang="fr" href="https://x.dev/fr/about""#),
            "{tags}"
        );
        assert!(
            tags.contains(r#"hreflang="x-default" href="https://x.dev/about""#),
            "{tags}"
        );
        assert!(
            tags.contains(r#"property="og:locale" content="fr""#),
            "{tags}"
        );
        assert!(
            tags.contains(r#"og:locale:alternate" content="pt_BR""#),
            "{tags}"
        );
    }

    #[test]
    fn localizes_llms_txt_links() {
        let text = "- [/about](/about): app/about/page.rs\n- [AGENTS.md](/AGENTS.md): docs\n";
        assert_eq!(
            localize_llms_txt(&CFG, text, "fr"),
            "- [/about](/fr/about): app/about/page.rs\n- [AGENTS.md](/AGENTS.md): docs\n"
        );
    }
}
