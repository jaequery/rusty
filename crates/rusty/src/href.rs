//! Typed links: [`Href`], built by the generated `routes` module and the `href!` macro.
//!
//! `rusty-build` writes a `routes` module next to `app()`: one function per page or API
//! route (`routes::home()`, `routes::blog::slug("hello")`, `routes::docs::rest(&["a", "b"])`),
//! and a params struct per dynamic route (`routes::blog::SlugParams`) that a page can take
//! instead of reading `req.param("slug")` ([`FromRequest`]). `href!("/blog/[slug]", slug = s)`
//! checks a path against the same route table at compile time.

use std::borrow::Cow;
use std::fmt;

use crate::view::{AttrValue, IntoView};
use crate::{Error, Request};

/// A link to a route of this app: a path, an optional query and an optional fragment, with
/// every dynamic value percent-encoded.
///
/// Built by `routes::…` functions and `href!`. Renders as text in `view!` (`href={link}`),
/// prints with `Display`, and converts into a `String` for redirects:
/// `Next::Redirect(routes::login().into())`, `Response::redirect(&routes::home())`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Href(String);

impl Href {
    /// A link from an already-encoded path (`/blog/hello`). Prefer `routes::…` or `href!`,
    /// which check the path against `app/`.
    pub fn from_encoded(path: impl Into<String>) -> Self {
        Href(path.into())
    }

    /// The link as a string: `/blog/hello?page=2#top`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The link as an owned string.
    pub fn into_string(self) -> String {
        self.0
    }

    /// The same link in `locale` (for an app with `[i18n]` in `rusty.toml`): the locale
    /// prefix it has is replaced, `/fr/about` → `/about` for the unprefixed default locale.
    /// Page links from `routes::…` and `href!` already carry the current locale; use this
    /// for a language switcher: `routes::home().locale("fr")`. An unknown locale, or an app
    /// without locales, leaves the link as it is (an unknown locale is logged, `RUSTY-E157`).
    pub fn locale(self, locale: &str) -> Self {
        let Some(config) = crate::i18n::current()
            .map(|(c, _)| c)
            .or_else(crate::i18n::config)
        else {
            return self;
        };
        let Some(locale) = config.find(locale) else {
            eprintln!(
                "rusty: [RUSTY-E157] Href::locale: `{}` is not one of the app's locales {:?}; the link is unchanged",
                locale.escape_debug(),
                config.locales()
            );
            return self;
        };
        Href(config.localize(&self.0, locale))
    }

    /// The path, without query or fragment.
    pub fn path(&self) -> &str {
        let end = self.0.find(['?', '#']).unwrap_or(self.0.len());
        &self.0[..end]
    }

    /// Appends `key=value` to the query string (both percent-encoded), before any fragment.
    pub fn query(mut self, key: impl fmt::Display, value: impl fmt::Display) -> Self {
        let (head, frag) = match self.0.find('#') {
            Some(i) => (self.0[..i].to_string(), Some(self.0[i..].to_string())),
            None => (std::mem::take(&mut self.0), None),
        };
        let mut s = head;
        s.push(if s.contains('?') { '&' } else { '?' });
        encode_into(&key.to_string(), QUERY, &mut s);
        s.push('=');
        encode_into(&value.to_string(), QUERY, &mut s);
        if let Some(f) = frag {
            s.push_str(&f);
        }
        self.0 = s;
        self
    }

    /// Appends every `(key, value)` pair to the query string.
    pub fn query_pairs<I, K, V>(self, pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: fmt::Display,
        V: fmt::Display,
    {
        pairs.into_iter().fold(self, |h, (k, v)| h.query(k, v))
    }

    /// Sets the fragment (`#id`, percent-encoded), replacing any previous one.
    pub fn fragment(mut self, fragment: impl fmt::Display) -> Self {
        if let Some(i) = self.0.find('#') {
            self.0.truncate(i);
        }
        self.0.push('#');
        encode_into(&fragment.to_string(), QUERY, &mut self.0);
        self
    }
}

impl fmt::Display for Href {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::ops::Deref for Href {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for Href {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<Href> for String {
    fn from(h: Href) -> String {
        h.0
    }
}

impl From<&Href> for String {
    fn from(h: &Href) -> String {
        h.0.clone()
    }
}

impl From<Href> for Cow<'static, str> {
    fn from(h: Href) -> Self {
        Cow::Owned(h.0)
    }
}

impl PartialEq<str> for Href {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Href {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl AttrValue for Href {
    fn write_attr(self, name: &str, buf: &mut String) {
        self.0.write_attr(name, buf);
    }
}

impl AttrValue for &Href {
    fn write_attr(self, name: &str, buf: &mut String) {
        self.0.as_str().write_attr(name, buf);
    }
}

impl IntoView for Href {
    fn render_to(self, buf: &mut String) {
        self.0.render_to(buf);
    }
}

impl IntoView for &Href {
    fn render_to(self, buf: &mut String) {
        self.0.as_str().render_to(buf);
    }
}

/// Bytes kept as is in a path segment: RFC 3986 unreserved characters plus the sub-delims
/// and `:`/`@` that are safe inside a segment. Everything else (including `/`, `?`, `#`,
/// `%` and spaces) is percent-encoded.
const SEGMENT: &[u8] = b"-._~!$&'()*+,;=:@";
/// Bytes kept as is in a query key/value or a fragment: unreserved characters only, plus
/// `/`, `:` and `@` (common in values and safe there).
const QUERY: &[u8] = b"-._~/:@!$'()*,;";

fn encode_into(value: &str, keep: &[u8], out: &mut String) {
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || keep.contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(
                char::from_digit(u32::from(b >> 4), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
            out.push(
                char::from_digit(u32::from(b & 15), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
        }
    }
}

/// Percent-encodes one path segment: `hello world/x` → `hello%20world%2Fx`.
pub fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    encode_into(value, SEGMENT, &mut out);
    out
}

/// A value a page (or its `metadata`) can take as an argument, built from the request:
/// `&Request` itself, or a generated `routes::…::XParams` struct.
///
/// ```ignore
/// // app/blog/[slug]/page.rs
/// pub fn page(params: crate::routes::blog::SlugParams) -> View {
///     view! { <h1>{params.slug}</h1> }
/// }
/// ```
pub trait FromRequest<'a>: Sized {
    /// Builds the argument. An `Err` renders the nearest `error.rs`.
    fn from_request(req: &'a Request) -> Result<Self, Error>;
}

impl<'a> FromRequest<'a> for &'a Request {
    fn from_request(req: &'a Request) -> Result<Self, Error> {
        Ok(req)
    }
}

/// Used by the generated `routes` module and by `href!`.
#[doc(hidden)]
pub mod private {
    use super::*;

    /// Starts a link with a static (already valid) prefix.
    #[inline]
    pub fn start(prefix: &str) -> String {
        prefix.to_string()
    }

    /// Appends one encoded dynamic segment.
    #[inline]
    pub fn seg<T: fmt::Display + ?Sized>(buf: &mut String, value: &T) {
        encode_into(&value.to_string(), SEGMENT, buf);
    }

    /// Appends a catch-all: every item encoded, joined with `/`.
    pub fn rest<I>(buf: &mut String, values: I)
    where
        I: IntoIterator,
        I::Item: fmt::Display,
    {
        for (i, v) in values.into_iter().enumerate() {
            if i > 0 {
                buf.push('/');
            }
            encode_into(&v.to_string(), SEGMENT, buf);
        }
    }

    /// Finishes a link.
    #[inline]
    pub fn finish(buf: String) -> Href {
        Href(buf)
    }

    /// Finishes a link to a page: in the current locale, for an app with locales.
    pub fn finish_page(buf: String) -> Href {
        match crate::i18n::current() {
            Some((config, locale)) => Href(config.localize(&buf, locale)),
            None => Href(buf),
        }
    }

    /// Finishes a link to a page in `locale` (`href!(.., locale = "fr")`).
    pub fn finish_page_in(buf: String, locale: &str) -> Href {
        Href(buf).locale(locale)
    }

    /// A dynamic segment of the current request, for the generated params structs.
    pub fn param(req: &Request, name: &str) -> Result<String, Error> {
        req.param(name).map(str::to_string).ok_or_else(|| {
            Error::internal(format!(
                "[RUSTY-E133] this route has no `{name}` parameter: the page takes a params struct of another route"
            ))
        })
    }

    /// A catch-all segment of the current request, split on `/`.
    pub fn param_rest(req: &Request, name: &str) -> Result<Vec<String>, Error> {
        Ok(param(req, name)?.split('/').map(str::to_string).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::private::*;
    use super::*;

    #[test]
    fn encodes_segments_and_queries() {
        let mut b = start("/blog/");
        seg(&mut b, "hello world/é?#");
        let h = finish(b).query("q", "a b&c=d").fragment("top part");
        assert_eq!(
            h.as_str(),
            "/blog/hello%20world%2F%C3%A9%3F%23?q=a%20b%26c%3Dd#top%20part"
        );
        assert_eq!(h.path(), "/blog/hello%20world%2F%C3%A9%3F%23");
        let mut b = start("/docs/");
        rest(&mut b, ["a", "b c"]);
        assert_eq!(finish(b), "/docs/a/b%20c");
        // A query added after a fragment goes before it.
        let h = Href::from_encoded("/s?x=1#f").query("y", 2);
        assert_eq!(h, "/s?x=1&y=2#f");
        assert_eq!(encode_segment("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn renders_escaped() {
        let h = Href::from_encoded("/a?x=1&y=2");
        assert_eq!(
            crate::view! { <a href={&h}>{&h}</a> }.into_string(),
            "<a href=\"/a?x=1&amp;y=2\">/a?x=1&amp;y=2</a>"
        );
        let s: String = h.into();
        assert_eq!(s, "/a?x=1&y=2");
    }
}
