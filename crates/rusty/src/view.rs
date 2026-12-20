use std::borrow::Cow;
use std::fmt;

/// Rendered, safe HTML. Built by [`view!`](crate::view) or [`raw`].
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct View(String);

impl View {
    /// An empty view.
    pub fn empty() -> Self {
        View(String::new())
    }

    /// The HTML as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The HTML as an owned string.
    pub fn into_string(self) -> String {
        self.0
    }

    /// Whether nothing was rendered.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Wraps HTML that the `view!` macro already escaped. Not part of the public API:
    /// use [`raw`] when you mean "trust this HTML".
    #[doc(hidden)]
    pub fn from_trusted_html(html: String) -> Self {
        View(html)
    }
}

impl fmt::Display for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("View").field(&self.0).finish()
    }
}

impl<T: IntoView> FromIterator<T> for View {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut buf = String::new();
        for item in iter {
            item.render_to(&mut buf);
        }
        View(buf)
    }
}

/// Inserts `html` without escaping. The explicit escape hatch: only pass HTML you trust.
///
/// ```
/// use rusty::prelude::*;
/// let icon = raw("<svg viewBox=\"0 0 1 1\"></svg>");
/// assert_eq!(view! { <i>{icon}</i> }.as_str(), "<i><svg viewBox=\"0 0 1 1\"></svg></i>");
/// ```
pub fn raw(html: impl Into<String>) -> View {
    View(html.into())
}

/// HTML-escapes `&`, `<`, `>`, `"` and `'`.
pub fn escape(s: &str) -> Cow<'_, str> {
    if !s.contains(['&', '<', '>', '"', '\'']) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    escape_into(s, &mut out);
    Cow::Owned(out)
}

pub(crate) fn escape_into(s: &str, out: &mut String) {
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
}

/// Anything that can appear as `{value}` inside `view!`. Strings and numbers are
/// escaped; a [`View`] is inserted as is.
pub trait IntoView {
    /// Appends the HTML for `self` to `buf`.
    fn render_to(self, buf: &mut String);

    /// Renders `self` into a [`View`].
    fn into_view(self) -> View
    where
        Self: Sized,
    {
        let mut buf = String::new();
        self.render_to(&mut buf);
        View(buf)
    }
}

/// `()` renders nothing, so `{save().await}` can sit in `view!` for its effect.
impl IntoView for () {
    fn render_to(self, _buf: &mut String) {}
}

impl IntoView for View {
    fn render_to(self, buf: &mut String) {
        buf.push_str(&self.0);
    }
    fn into_view(self) -> View {
        self
    }
}

impl IntoView for &View {
    fn render_to(self, buf: &mut String) {
        buf.push_str(&self.0);
    }
}

impl IntoView for String {
    fn render_to(self, buf: &mut String) {
        escape_into(&self, buf);
    }
}

impl IntoView for &String {
    fn render_to(self, buf: &mut String) {
        escape_into(self, buf);
    }
}

impl IntoView for &str {
    fn render_to(self, buf: &mut String) {
        escape_into(self, buf);
    }
}

impl IntoView for &&str {
    fn render_to(self, buf: &mut String) {
        escape_into(self, buf);
    }
}

impl IntoView for Cow<'_, str> {
    fn render_to(self, buf: &mut String) {
        escape_into(&self, buf);
    }
}

impl IntoView for char {
    fn render_to(self, buf: &mut String) {
        let mut tmp = [0u8; 4];
        escape_into(self.encode_utf8(&mut tmp), buf);
    }
}

macro_rules! display_views {
    ($($t:ty),*) => {$(
        impl IntoView for $t {
            fn render_to(self, buf: &mut String) {
                use std::fmt::Write;
                let _ = write!(buf, "{}", self);
            }
        }
        impl IntoView for &$t {
            fn render_to(self, buf: &mut String) {
                use std::fmt::Write;
                let _ = write!(buf, "{}", self);
            }
        }
    )*};
}
display_views!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64);

impl<T: IntoView> IntoView for Option<T> {
    fn render_to(self, buf: &mut String) {
        if let Some(v) = self {
            v.render_to(buf);
        }
    }
}

impl<T: IntoView> IntoView for Vec<T> {
    fn render_to(self, buf: &mut String) {
        for v in self {
            v.render_to(buf);
        }
    }
}

impl<T: IntoView, const N: usize> IntoView for [T; N] {
    fn render_to(self, buf: &mut String) {
        for v in self {
            v.render_to(buf);
        }
    }
}

macro_rules! iter_views {
    ($($name:ident<$($g:ident),*>;)*) => {$(
        impl<$($g),*> IntoView for std::iter::$name<$($g),*>
        where
            std::iter::$name<$($g),*>: Iterator,
            <std::iter::$name<$($g),*> as Iterator>::Item: IntoView,
        {
            fn render_to(self, buf: &mut String) {
                for v in self {
                    v.render_to(buf);
                }
            }
        }
    )*};
}
iter_views! {
    Map<I, F>;
    FilterMap<I, F>;
    Filter<I, P>;
    Take<I>;
    Skip<I>;
    Rev<I>;
    Chain<A, B>;
}

/// A component made with [`#[component]`](crate::component). Use it in `view!` as `<Name prop=value />`.
pub trait Component {
    /// Renders the component.
    fn render(self) -> View;
}

/// A value for a dynamic attribute: `class={name}`.
///
/// Strings and numbers render as `name="escaped"`. `bool` renders the bare
/// attribute when `true` and nothing when `false`. `None` renders nothing.
pub trait AttrValue {
    /// Appends ` name="value"` (or nothing) to `buf`. `name` includes the leading space.
    fn write_attr(self, name: &str, buf: &mut String);

    /// Like [`write_attr`](AttrValue::write_attr), for an element that may carry a hydration
    /// marker (`slot`). Reactive values (closures, signals) override it; others need not.
    #[doc(hidden)]
    fn write_attr_el(self, name: &str, buf: &mut String, slot: &mut Option<u32>)
    where
        Self: Sized,
    {
        let _ = slot;
        self.write_attr(name, buf);
    }
}

fn write_kv(name: &str, value: &str, buf: &mut String) {
    buf.push_str(name);
    buf.push_str("=\"");
    escape_into(value, buf);
    buf.push('"');
}

impl AttrValue for &str {
    fn write_attr(self, name: &str, buf: &mut String) {
        write_kv(name, self, buf);
    }
}
impl AttrValue for String {
    fn write_attr(self, name: &str, buf: &mut String) {
        write_kv(name, &self, buf);
    }
}
impl AttrValue for &String {
    fn write_attr(self, name: &str, buf: &mut String) {
        write_kv(name, self, buf);
    }
}
impl AttrValue for Cow<'_, str> {
    fn write_attr(self, name: &str, buf: &mut String) {
        write_kv(name, &self, buf);
    }
}
impl AttrValue for bool {
    fn write_attr(self, name: &str, buf: &mut String) {
        if self {
            buf.push_str(name);
        }
    }
}
impl<T: AttrValue> AttrValue for Option<T> {
    fn write_attr(self, name: &str, buf: &mut String) {
        if let Some(v) = self {
            v.write_attr(name, buf);
        }
    }
}
macro_rules! display_attrs {
    ($($t:ty),*) => {$(
        impl AttrValue for $t {
            fn write_attr(self, name: &str, buf: &mut String) {
                write_kv(name, &self.to_string(), buf);
            }
        }
        impl AttrValue for &$t {
            fn write_attr(self, name: &str, buf: &mut String) {
                write_kv(name, &self.to_string(), buf);
            }
        }
    )*};
}
display_attrs!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64, char);

/// Used by `view!` for `{expr}` children.
#[doc(hidden)]
#[inline]
pub fn push<T: IntoView>(buf: &mut String, value: T) {
    value.render_to(buf);
}

/// Used by `view!` for `name={expr}` attributes.
#[doc(hidden)]
#[inline]
pub fn attr<T: AttrValue>(buf: &mut String, name: &str, value: T) {
    value.write_attr(name, buf);
}
