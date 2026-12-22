//! Posts: content/posts/<slug>.md, read when a page is rendered.
use rusty::prelude::*;

pub struct Post {
    pub slug: String,
    pub title: String,
    pub date: String,
    pub description: String,
    pub body: String,
}

/// Every post, newest first.
pub fn all() -> Result<Vec<Post>> {
    let mut posts = Vec::new();
    for entry in std::fs::read_dir("content/posts")? {
        let path = entry?.path();
        if path.extension().is_some_and(|x| x == "md") {
            let slug = path.file_stem().unwrap_or_default().to_string_lossy();
            posts.push(parse(&slug, &std::fs::read_to_string(&path)?));
        }
    }
    posts.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(posts)
}

pub fn find(slug: &str) -> Result<Post> {
    let found = all()?.into_iter().find(|p| p.slug == slug);
    found.ok_or_else(Error::not_found)
}

fn parse(slug: &str, source: &str) -> Post {
    let rest = source.strip_prefix("---\n").unwrap_or(source);
    let (head, body) = rest.split_once("\n---\n").unwrap_or(("", rest));
    let field = |name: &str| {
        let value = head
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'));
        value.unwrap_or_default().trim().to_string()
    };
    Post {
        slug: slug.to_string(),
        title: field("title"),
        date: field("date"),
        description: field("description"),
        body: body.to_string(),
    }
}

/// Markdown as HTML: headings, paragraphs, bulleted lists, fenced code, bold and links.
pub fn html(markdown: &str) -> String {
    let mut out = String::new();
    for (i, part) in markdown.split("```").enumerate() {
        if i % 2 == 1 {
            let code = part.split_once('\n').map_or("", |(_, code)| code);
            out += &format!("<pre><code>{}</code></pre>", escape(code));
            continue;
        }
        for block in part.split("\n\n").map(str::trim).filter(|b| !b.is_empty()) {
            let level = block.chars().take_while(|c| *c == '#').count();
            if level > 0 {
                let text = inline(block[level..].trim());
                out += &format!("<h{level}>{text}</h{level}>");
            } else if block.starts_with("- ") {
                let items = block
                    .lines()
                    .map(|l| format!("<li>{}</li>", inline(l.trim_start_matches("- "))));
                out += &format!("<ul>{}</ul>", items.collect::<String>());
            } else {
                out += &format!("<p>{}</p>", inline(block));
            }
        }
    }
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn inline(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in escape(text).split("**").enumerate() {
        let part = links(part);
        out += &if i % 2 == 1 {
            format!("<strong>{part}</strong>")
        } else {
            part
        };
    }
    out
}

fn links(text: &str) -> String {
    let link = || {
        let (before, rest) = text.split_once('[')?;
        let (label, rest) = rest.split_once("](")?;
        let (url, after) = rest.split_once(')')?;
        url.starts_with("http")
            .then(|| format!("{before}<a href=\"{url}\">{label}</a>{}", links(after)))
    };
    link().unwrap_or_else(|| text.to_string())
}
