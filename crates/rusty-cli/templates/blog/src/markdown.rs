//! A small Markdown → HTML renderer for post bodies, with Tailwind classes on every
//! element (no typography plugin, no extra crate). It handles headings, paragraphs,
//! `-`/`*` and `1.` lists, `>` quotes, fenced code blocks, `---` rules, `inline code`,
//! **bold**, *italic*, and [links](https://example.com).
//!
//! Every piece of text is HTML-escaped: raw HTML in a post shows as text. Links to
//! `javascript:` URLs render as plain text. Restyle posts by editing the classes below.

const H2: &str = "mt-12 text-2xl font-medium tracking-tight text-paper";
const H3: &str = "mt-8 text-xl font-medium text-paper";
const H4: &str = "mt-8 font-mono text-xs tracking-[0.14em] text-muted uppercase";
const P: &str = "mt-5 text-[17px] leading-relaxed text-paper/85";
const UL: &str =
    "mt-5 list-disc space-y-2 pl-6 text-[17px] leading-relaxed text-paper/85 marker:text-accent";
const OL: &str =
    "mt-5 list-decimal space-y-2 pl-6 text-[17px] leading-relaxed text-paper/85 marker:text-accent";
const QUOTE: &str =
    "mt-6 border-l-2 border-accent pl-5 text-[17px] leading-relaxed text-muted italic";
const PRE: &str = "mt-6 overflow-x-auto rounded-card border border-line bg-panel p-5 font-mono text-sm leading-relaxed text-paper";
const HR: &str = "my-10 border-line";
const CODE: &str = "rounded bg-panel px-1.5 py-0.5 font-mono text-[0.85em] text-accent";
const LINK: &str = "text-accent underline underline-offset-4 hover:text-paper";
const STRONG: &str = "font-semibold text-paper";

/// Renders Markdown to HTML.
pub fn to_html(md: &str) -> String {
    let mut out = String::new();
    let mut para: Vec<&str> = Vec::new();
    let mut lines = md.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let block_start = trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("```")
            || trimmed.starts_with('>')
            || is_rule(trimmed)
            || list_item(trimmed).is_some();
        if !block_start {
            para.push(trimmed);
            continue;
        }
        flush_paragraph(&mut out, &mut para);
        if trimmed.is_empty() {
            continue;
        }
        if let Some(fence) = trimmed.strip_prefix("```") {
            let _ = fence; // the language tag is ignored
            let mut code = String::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                code.push_str(l);
                code.push('\n');
            }
            out.push_str(&format!(
                "<pre class=\"{PRE}\"><code>{}</code></pre>\n",
                escape(&code)
            ));
        } else if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            let text = trimmed[level..].trim();
            let (tag, class) = match level {
                1 | 2 => ("h2", H2),
                3 => ("h3", H3),
                _ => ("h4", H4),
            };
            out.push_str(&format!(
                "<{tag} class=\"{class}\">{}</{tag}>\n",
                inline(text)
            ));
        } else if is_rule(trimmed) {
            out.push_str(&format!("<hr class=\"{HR}\">\n"));
        } else if trimmed.starts_with('>') {
            let mut text = vec![trimmed.trim_start_matches('>').trim()];
            while let Some(next) = lines.peek().map(|l| l.trim()) {
                if !next.starts_with('>') {
                    break;
                }
                text.push(next.trim_start_matches('>').trim());
                lines.next();
            }
            out.push_str(&format!(
                "<blockquote class=\"{QUOTE}\">{}</blockquote>\n",
                inline(&text.join(" "))
            ));
        } else if let Some((ordered, first)) = list_item(trimmed) {
            let (tag, class) = if ordered { ("ol", OL) } else { ("ul", UL) };
            out.push_str(&format!("<{tag} class=\"{class}\">"));
            out.push_str(&format!("<li>{}</li>", inline(first)));
            while let Some(next) = lines.peek().map(|l| l.trim()) {
                match list_item(next) {
                    Some((o, item)) if o == ordered => {
                        out.push_str(&format!("<li>{}</li>", inline(item)));
                        lines.next();
                    }
                    _ => break,
                }
            }
            out.push_str(&format!("</{tag}>\n"));
        }
    }
    flush_paragraph(&mut out, &mut para);
    out
}

fn flush_paragraph(out: &mut String, para: &mut Vec<&str>) {
    if !para.is_empty() {
        out.push_str(&format!(
            "<p class=\"{P}\">{}</p>\n",
            inline(&para.join(" "))
        ));
        para.clear();
    }
}

fn is_rule(line: &str) -> bool {
    line.len() >= 3 && (line.chars().all(|c| c == '-') || line.chars().all(|c| c == '*'))
}

/// `- item`, `* item` or `1. item`: (ordered, text).
fn list_item(line: &str) -> Option<(bool, &str)> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some((false, rest.trim()));
    }
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        if let Some(rest) = line[digits..].strip_prefix(". ") {
            return Some((true, rest.trim()));
        }
    }
    None
}

/// Inline Markdown: `code` first (its contents are literal), then emphasis and links.
fn inline(text: &str) -> String {
    let parts: Vec<&str> = text.split('`').collect();
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        let is_code = i % 2 == 1 && i + 1 < parts.len();
        if is_code {
            out.push_str(&format!("<code class=\"{CODE}\">{}</code>", escape(part)));
        } else {
            if i % 2 == 1 {
                out.push('`'); // an unmatched backtick
            }
            out.push_str(&spans(part));
        }
    }
    out
}

/// `**bold**`, `*italic*` / `_italic_` and `[label](url)`, escaping everything else.
fn spans(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    let mut prev: Option<char> = None;
    while let Some(c) = rest.chars().next() {
        if let Some(inner) = rest.strip_prefix("**") {
            if let Some(end) = inner.find("**").filter(|e| *e > 0) {
                out.push_str(&format!(
                    "<strong class=\"{STRONG}\">{}</strong>",
                    spans(&inner[..end])
                ));
                rest = &inner[end + 2..];
                prev = Some('*');
                continue;
            }
        }
        let word_start = prev.is_none_or(|p| !p.is_alphanumeric());
        if (c == '*' || c == '_') && word_start {
            let inner = &rest[1..];
            if let Some(end) = inner.find(c).filter(|e| *e > 0 && !inner.starts_with(' ')) {
                out.push_str(&format!("<em>{}</em>", spans(&inner[..end])));
                rest = &inner[end + 1..];
                prev = Some(c);
                continue;
            }
        }
        if c == '[' {
            if let Some((label, url, after)) = link(rest) {
                let lower = url.trim().to_ascii_lowercase();
                if lower.starts_with("javascript:")
                    || lower.starts_with("data:")
                    || lower.starts_with("vbscript:")
                {
                    out.push_str(&spans(label));
                } else {
                    out.push_str(&format!(
                        "<a href=\"{}\" class=\"{LINK}\">{}</a>",
                        escape(url.trim()),
                        spans(label)
                    ));
                }
                rest = after;
                prev = Some(')');
                continue;
            }
        }
        out.push_str(&escape(&rest[..c.len_utf8()]));
        rest = &rest[c.len_utf8()..];
        prev = Some(c);
    }
    out
}

/// `[label](url)` at the start of `text`: (label, url, the rest).
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let close = text.find("](")?;
    let label = &text[1..close];
    let after = &text[close + 2..];
    let end = after.find(')')?;
    Some((label, &after[..end], &after[end + 1..]))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}
