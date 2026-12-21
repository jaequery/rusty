//! Blog posts: `content/posts/<slug>.md`, each starting with front matter.
//!
//! ```text
//! ---
//! title: Hello, world
//! date: 2026-12-01
//! description: One sentence for the index, <meta name="description"> and link previews.
//! ---
//!
//! The body, in Markdown.
//! ```
//!
//! build.rs embeds every file at compile time (`POST_FILES`), so adding a post is
//! adding a file. `rusty dev` rebuilds when one changes.

include!(concat!(env!("OUT_DIR"), "/posts.rs"));

/// One post.
#[derive(Clone, Debug)]
pub struct Post {
    /// The file name without `.md`: the URL is `/blog/<slug>`.
    pub slug: String,
    pub title: String,
    /// `YYYY-MM-DD`; posts are listed newest first.
    pub date: String,
    pub description: String,
    /// The Markdown after the front matter.
    pub body: &'static str,
}

impl Post {
    /// The post's URL: `/blog/<slug>`, built by the generated `routes` module (checked
    /// against app/blog/[slug]/ at compile time, the slug percent-encoded).
    pub fn href(&self) -> String {
        crate::routes::blog::slug(&self.slug).into()
    }

    /// The body as HTML (see `crate::markdown`).
    pub fn html(&self) -> String {
        crate::markdown::to_html(self.body)
    }
}

/// Every post, newest first.
pub fn all() -> Vec<Post> {
    let mut posts: Vec<Post> = POST_FILES
        .iter()
        .map(|(slug, src)| parse(slug, src))
        .collect();
    posts.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.slug.cmp(&b.slug)));
    posts
}

/// The post with this slug.
pub fn find(slug: &str) -> Option<Post> {
    POST_FILES
        .iter()
        .find(|(s, _)| *s == slug)
        .map(|(s, src)| parse(s, src))
}

/// Splits front matter (`key: value` lines between `---` lines) from the body.
/// Missing fields fall back to the slug (title) or stay empty.
fn parse(slug: &str, src: &'static str) -> Post {
    let mut post = Post {
        slug: slug.to_string(),
        title: slug.replace('-', " "),
        date: String::new(),
        description: String::new(),
        body: src,
    };
    let Some(rest) = src
        .strip_prefix("---")
        .and_then(|r| r.strip_prefix('\n').or_else(|| r.strip_prefix("\r\n")))
    else {
        return post;
    };
    let Some(end) = rest.find("\n---") else {
        return post;
    };
    for line in rest[..end].lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        match key.trim() {
            "title" => post.title = value,
            "date" => post.date = value,
            "description" => post.description = value,
            _ => {}
        }
    }
    let body = &rest[end + 4..];
    post.body = body.split_once('\n').map(|(_, b)| b).unwrap_or("");
    post
}
