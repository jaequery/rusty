//! The metadata API: `<head>` tags declared by `page.rs` and `layout.rs`.
//!
//! A page or layout exports `pub fn metadata(req: &Request) -> Metadata` (sync or
//! `async`, with or without the `req` argument, returning `Metadata` or
//! `Result<Metadata>`). Rusty merges the chain outermost layout first, page last,
//! and inserts the tags before the document's `</head>`.

use crate::error::{Error, Result};
use crate::view::escape;

/// `<head>` metadata for a page. Every field is optional; build it with
/// `Metadata { title: Some("Home".into()), ..Default::default() }` or the builder
/// methods: `Metadata::new().title("Home").description("…")`.
///
/// Merging (outermost layout → page): a field set by a deeper file replaces the one
/// above it. [`title_template`](Self::title_template) (`"%s · Site"`) applies to
/// titles set *below* the file that defines it; [`absolute_title`](Self::absolute_title)
/// skips templates. `open_graph` and `twitter` merge field by field. Lists
/// (`keywords`, `icons`) are replaced when the deeper file sets a non-empty list;
/// `other` merges by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// The page title. Templated by the nearest ancestor's `title_template`.
    pub title: Option<String>,
    /// A title that ignores every template.
    pub absolute_title: Option<String>,
    /// A template for titles set below this file: `"%s · My Site"`.
    pub title_template: Option<String>,
    /// `<meta name="description">`.
    pub description: Option<String>,
    /// `<meta name="keywords">`, joined with `, `.
    pub keywords: Vec<String>,
    /// `<meta name="robots">`: `"noindex, nofollow"`.
    pub robots: Option<String>,
    /// `<link rel="canonical">`.
    pub canonical: Option<String>,
    /// Open Graph (`og:*`) tags.
    pub open_graph: Option<OpenGraph>,
    /// Twitter card (`twitter:*`) tags.
    pub twitter: Option<Twitter>,
    /// `<link rel="icon">` and friends.
    pub icons: Vec<Icon>,
    /// Any other `<meta name=… content=…>`, merged by name.
    pub other: Vec<(String, String)>,
}

/// Open Graph tags (`og:*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenGraph {
    /// `og:title`.
    pub title: Option<String>,
    /// `og:description`.
    pub description: Option<String>,
    /// `og:url`.
    pub url: Option<String>,
    /// `og:site_name`.
    pub site_name: Option<String>,
    /// `og:type`: `"website"`, `"article"`.
    pub kind: Option<String>,
    /// `og:locale`: `"en_US"`.
    pub locale: Option<String>,
    /// `og:image` URLs, in order.
    pub images: Vec<String>,
}

/// Twitter card tags (`twitter:*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Twitter {
    /// `twitter:card`: `"summary"`, `"summary_large_image"`.
    pub card: Option<String>,
    /// `twitter:title`.
    pub title: Option<String>,
    /// `twitter:description`.
    pub description: Option<String>,
    /// `twitter:site`: `"@rusty"`.
    pub site: Option<String>,
    /// `twitter:creator`.
    pub creator: Option<String>,
    /// `twitter:image` URLs, in order.
    pub images: Vec<String>,
}

/// A `<link rel="icon">` (or `apple-touch-icon`, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    /// `rel`: `"icon"` by default.
    pub rel: String,
    /// `href`.
    pub href: String,
    /// `type`: `"image/svg+xml"`.
    pub mime: Option<String>,
    /// `sizes`: `"32x32"`.
    pub sizes: Option<String>,
}

impl Icon {
    /// `<link rel="icon" href=…>`.
    pub fn new(href: impl Into<String>) -> Self {
        Icon {
            rel: "icon".into(),
            href: href.into(),
            mime: None,
            sizes: None,
        }
    }

    /// Sets `rel` (`"apple-touch-icon"`).
    pub fn rel(mut self, rel: impl Into<String>) -> Self {
        self.rel = rel.into();
        self
    }

    /// Sets `type`.
    pub fn mime(mut self, mime: impl Into<String>) -> Self {
        self.mime = Some(mime.into());
        self
    }

    /// Sets `sizes`.
    pub fn sizes(mut self, sizes: impl Into<String>) -> Self {
        self.sizes = Some(sizes.into());
        self
    }
}

impl Metadata {
    /// Empty metadata.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets `title`.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets `absolute_title` (ignores templates).
    pub fn absolute_title(mut self, title: impl Into<String>) -> Self {
        self.absolute_title = Some(title.into());
        self
    }

    /// Sets `title_template`: `"%s · My Site"`.
    pub fn title_template(mut self, template: impl Into<String>) -> Self {
        self.title_template = Some(template.into());
        self
    }

    /// Sets `description`.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets `keywords`.
    pub fn keywords<I, S>(mut self, keywords: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    /// Sets `robots`.
    pub fn robots(mut self, robots: impl Into<String>) -> Self {
        self.robots = Some(robots.into());
        self
    }

    /// Sets `canonical`.
    pub fn canonical(mut self, url: impl Into<String>) -> Self {
        self.canonical = Some(url.into());
        self
    }

    /// Sets `open_graph`.
    pub fn open_graph(mut self, og: OpenGraph) -> Self {
        self.open_graph = Some(og);
        self
    }

    /// Sets `twitter`.
    pub fn twitter(mut self, twitter: Twitter) -> Self {
        self.twitter = Some(twitter);
        self
    }

    /// Adds an icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icons.push(icon);
        self
    }

    /// Adds `<meta name={name} content={content}>`.
    pub fn meta(mut self, name: impl Into<String>, content: impl Into<String>) -> Self {
        self.other.push((name.into(), content.into()));
        self
    }

    /// Merges `child` (a deeper layout or the page) over `self` (the resolved
    /// parents). Used by the generated code; see the type docs for the rules.
    pub fn merge(mut self, child: Metadata) -> Metadata {
        if let Some(title) = child.absolute_title {
            self.title = Some(title);
        } else if let Some(title) = child.title {
            self.title = Some(match &self.title_template {
                Some(template) => template.replace("%s", &title),
                None => title,
            });
        }
        if child.title_template.is_some() {
            self.title_template = child.title_template;
        }
        replace(&mut self.description, child.description);
        replace(&mut self.robots, child.robots);
        replace(&mut self.canonical, child.canonical);
        if !child.keywords.is_empty() {
            self.keywords = child.keywords;
        }
        if !child.icons.is_empty() {
            self.icons = child.icons;
        }
        for (name, content) in child.other {
            match self.other.iter_mut().find(|(n, _)| *n == name) {
                Some(slot) => slot.1 = content,
                None => self.other.push((name, content)),
            }
        }
        self.open_graph = match (self.open_graph, child.open_graph) {
            (Some(mut a), Some(b)) => {
                replace(&mut a.title, b.title);
                replace(&mut a.description, b.description);
                replace(&mut a.url, b.url);
                replace(&mut a.site_name, b.site_name);
                replace(&mut a.kind, b.kind);
                replace(&mut a.locale, b.locale);
                if !b.images.is_empty() {
                    a.images = b.images;
                }
                Some(a)
            }
            (a, b) => b.or(a),
        };
        self.twitter = match (self.twitter, child.twitter) {
            (Some(mut a), Some(b)) => {
                replace(&mut a.card, b.card);
                replace(&mut a.title, b.title);
                replace(&mut a.description, b.description);
                replace(&mut a.site, b.site);
                replace(&mut a.creator, b.creator);
                if !b.images.is_empty() {
                    a.images = b.images;
                }
                Some(a)
            }
            (a, b) => b.or(a),
        };
        self
    }

    /// Whether this renders no tags.
    pub fn is_empty(&self) -> bool {
        self.render().is_empty()
    }

    /// The `<head>` tags, HTML-escaped, in a stable order.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let title = self.absolute_title.as_ref().or(self.title.as_ref());
        if let Some(title) = title {
            out.push_str("<title>");
            out.push_str(&escape(title));
            out.push_str("</title>");
        }
        meta(&mut out, "name", "description", self.description.as_deref());
        if !self.keywords.is_empty() {
            meta(
                &mut out,
                "name",
                "keywords",
                Some(&self.keywords.join(", ")),
            );
        }
        meta(&mut out, "name", "robots", self.robots.as_deref());
        if let Some(href) = &self.canonical {
            out.push_str(&format!(
                "<link rel=\"canonical\" href=\"{}\">",
                escape(href)
            ));
        }
        if let Some(og) = &self.open_graph {
            meta(&mut out, "property", "og:title", og.title.as_deref());
            meta(
                &mut out,
                "property",
                "og:description",
                og.description.as_deref(),
            );
            meta(&mut out, "property", "og:url", og.url.as_deref());
            meta(
                &mut out,
                "property",
                "og:site_name",
                og.site_name.as_deref(),
            );
            meta(&mut out, "property", "og:type", og.kind.as_deref());
            meta(&mut out, "property", "og:locale", og.locale.as_deref());
            for image in &og.images {
                meta(&mut out, "property", "og:image", Some(image));
            }
        }
        if let Some(tw) = &self.twitter {
            meta(&mut out, "name", "twitter:card", tw.card.as_deref());
            meta(&mut out, "name", "twitter:title", tw.title.as_deref());
            meta(
                &mut out,
                "name",
                "twitter:description",
                tw.description.as_deref(),
            );
            meta(&mut out, "name", "twitter:site", tw.site.as_deref());
            meta(&mut out, "name", "twitter:creator", tw.creator.as_deref());
            for image in &tw.images {
                meta(&mut out, "name", "twitter:image", Some(image));
            }
        }
        for icon in &self.icons {
            out.push_str(&format!(
                "<link rel=\"{}\" href=\"{}\"",
                escape(&icon.rel),
                escape(&icon.href)
            ));
            if let Some(mime) = &icon.mime {
                out.push_str(&format!(" type=\"{}\"", escape(mime)));
            }
            if let Some(sizes) = &icon.sizes {
                out.push_str(&format!(" sizes=\"{}\"", escape(sizes)));
            }
            out.push('>');
        }
        for (name, content) in &self.other {
            meta(&mut out, "name", name, Some(content));
        }
        out
    }
}

fn replace(slot: &mut Option<String>, value: Option<String>) {
    if value.is_some() {
        *slot = value;
    }
}

fn meta(out: &mut String, attr: &str, key: &str, content: Option<&str>) {
    if let Some(content) = content {
        out.push_str(&format!(
            "<meta {attr}=\"{}\" content=\"{}\">",
            escape(key),
            escape(content)
        ));
    }
}

/// What a `metadata()` function may return: [`Metadata`] or `Result<Metadata, E>`.
pub trait IntoMetadata {
    /// Converts into `Result<Metadata>`.
    fn into_metadata(self) -> Result<Metadata>;
}

impl IntoMetadata for Metadata {
    fn into_metadata(self) -> Result<Metadata> {
        Ok(self)
    }
}

impl<E: Into<Error>> IntoMetadata for std::result::Result<Metadata, E> {
    fn into_metadata(self) -> Result<Metadata> {
        self.map_err(Into::into)
    }
}

/// Inserts `tags` before the first `</head>`. When `replace_title` is set, the
/// first `<title>…</title>` inside the head is removed first (the metadata's
/// title wins over the layout's literal one). Without a `</head>`, a `<head>` is
/// added after `<html …>`, or the tags are prepended to a fragment.
pub(crate) fn inject_head(html: &mut String, tags: &str, replace_title: bool) {
    if tags.is_empty() {
        return;
    }
    let lower = html.to_ascii_lowercase();
    if let Some(end) = lower.find("</head>") {
        let mut insert_at = end;
        if replace_title {
            if let Some(start) = lower[..end].find("<title") {
                if let Some(close) = lower[start..end].find("</title>") {
                    let stop = start + close + "</title>".len();
                    html.replace_range(start..stop, "");
                    insert_at -= stop - start;
                }
            }
        }
        html.insert_str(insert_at, tags);
        return;
    }
    if let Some(start) = lower.find("<html") {
        if let Some(gt) = lower[start..].find('>') {
            html.insert_str(start + gt + 1, &format!("<head>{tags}</head>"));
            return;
        }
    }
    html.insert_str(0, tags);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_applies_below_the_file_that_defines_it() {
        let root = Metadata::new()
            .title("Site")
            .title_template("%s · Site")
            .description("root");
        // The layout's own title is not templated by its own template.
        let resolved = Metadata::new().merge(root);
        assert_eq!(resolved.title.as_deref(), Some("Site"));
        let page = resolved.clone().merge(Metadata::new().title("Post"));
        assert_eq!(page.title.as_deref(), Some("Post · Site"));
        assert_eq!(page.description.as_deref(), Some("root"));
        let abs = resolved.merge(Metadata::new().absolute_title("Exact"));
        assert_eq!(abs.title.as_deref(), Some("Exact"));
    }

    #[test]
    fn injects_before_head_and_replaces_title() {
        let mut html =
            "<html><head><meta charset=\"utf-8\"><title>Old</title></head><body></body></html>"
                .to_string();
        inject_head(&mut html, "<title>New</title>", true);
        assert_eq!(
            html,
            "<html><head><meta charset=\"utf-8\"><title>New</title></head><body></body></html>"
        );
        let mut frag = "<h1>x</h1>".to_string();
        inject_head(&mut frag, "<title>T</title>", true);
        assert_eq!(frag, "<title>T</title><h1>x</h1>");
        let mut nohead = "<html lang=\"en\"><body></body></html>".to_string();
        inject_head(&mut nohead, "<title>T</title>", false);
        assert_eq!(
            nohead,
            "<html lang=\"en\"><head><title>T</title></head><body></body></html>"
        );
    }
}
