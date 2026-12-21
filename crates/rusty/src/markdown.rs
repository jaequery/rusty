//! HTML to Markdown, for pages requested with `Accept: text/markdown`.
//!
//! Small and dependency-free (it runs on every runtime, wasm32 included). It keeps what
//! an agent reads: headings, paragraphs, links, images, lists, tables, code, quotes and
//! emphasis. It drops `<head>`, `<script>`, `<style>`, `<svg>`, `<template>` and
//! `<noscript>`, and ignores attributes other than `href`, `src`, `alt` and the code language.

/// Converts an HTML document or fragment to Markdown.
pub fn html_to_markdown(html: &str) -> String {
    let mut w = Writer::default();
    for token in tokenize(html) {
        w.token(token);
    }
    w.finish()
}

#[derive(Debug, PartialEq)]
pub(crate) enum Token {
    Start {
        name: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    End(String),
    Text(String),
}

pub(crate) const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];
/// Elements whose content is dropped.
const SKIP: &[&str] = &[
    "head", "script", "style", "svg", "template", "noscript", "title", "iframe", "canvas",
    "select", "button",
];
/// Elements whose content is raw text (no tags inside).
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];

pub(crate) fn tokenize(html: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0;
    let mut text_start = 0;
    let flush = |tokens: &mut Vec<Token>, from: usize, to: usize| {
        if to > from {
            tokens.push(Token::Text(html[from..to].to_string()));
        }
    };
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &html[i..];
        if rest.starts_with("<!--") {
            flush(&mut tokens, text_start, i);
            i = rest.find("-->").map(|e| i + e + 3).unwrap_or(bytes.len());
            text_start = i;
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            flush(&mut tokens, text_start, i);
            i = rest.find('>').map(|e| i + e + 1).unwrap_or(bytes.len());
            text_start = i;
        } else if rest.starts_with("</") && rest[2..].starts_with(|c: char| c.is_ascii_alphabetic())
        {
            flush(&mut tokens, text_start, i);
            let end = rest.find('>').map(|e| i + e).unwrap_or(bytes.len());
            let name = html[i + 2..end]
                .trim()
                .to_ascii_lowercase()
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            tokens.push(Token::End(name));
            i = (end + 1).min(bytes.len());
            text_start = i;
        } else if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            flush(&mut tokens, text_start, i);
            let (token, next) = parse_tag(html, i);
            i = next;
            if let Token::Start {
                name,
                self_closing: false,
                ..
            } = &token
            {
                if RAW_TEXT.contains(&name.as_str()) {
                    let close = format!("</{name}");
                    let lower = html[i..].to_ascii_lowercase();
                    let end = lower.find(&close).map(|e| i + e).unwrap_or(bytes.len());
                    let name = name.clone();
                    tokens.push(token);
                    if end > i {
                        tokens.push(Token::Text(html[i..end].to_string()));
                    }
                    tokens.push(Token::End(name));
                    i = html[end..]
                        .find('>')
                        .map(|e| end + e + 1)
                        .unwrap_or(bytes.len());
                    text_start = i;
                    continue;
                }
            }
            tokens.push(token);
            text_start = i;
        } else {
            i += 1;
        }
    }
    flush(&mut tokens, text_start, bytes.len());
    tokens
}

/// Parses `<name attr="v" ...>` starting at `start` (the `<`). Returns the token and the index after `>`.
fn parse_tag(html: &str, start: usize) -> (Token, usize) {
    let bytes = html.as_bytes();
    let mut i = start + 1;
    let name_start = i;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/'
    {
        i += 1;
    }
    let name = html[name_start..i].to_ascii_lowercase();
    let mut attrs = Vec::new();
    let mut self_closing = false;
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b'>' => {
                i += 1;
                break;
            }
            b'/' => {
                self_closing = true;
                i += 1;
                continue;
            }
            _ => {}
        }
        let key_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && !matches!(bytes[i], b'=' | b'>' | b'/')
        {
            i += 1;
        }
        let key = html[key_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                let v_start = i + 1;
                i = v_start;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = decode_entities(&html[v_start..i.min(bytes.len())]);
                i = (i + 1).min(bytes.len());
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                value = decode_entities(&html[v_start..i]);
            }
        }
        if !key.is_empty() {
            attrs.push((key, value));
        } else {
            i += 1;
        }
    }
    (
        Token::Start {
            name,
            attrs,
            self_closing,
        },
        i,
    )
}

pub(crate) fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[..rest.len().min(12)].find(';');
        let decoded = end.and_then(|e| {
            let entity = &rest[1..e];
            let c = if let Some(num) = entity.strip_prefix('#') {
                let n = match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse().ok(),
                };
                n.and_then(char::from_u32)
            } else {
                match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some('\u{a0}'),
                    "mdash" => Some('—'),
                    "ndash" => Some('–'),
                    "hellip" => Some('…'),
                    "copy" => Some('©'),
                    "middot" => Some('·'),
                    _ => None,
                }
            };
            c.map(|c| (c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

struct List {
    ordered: bool,
    next: usize,
}

#[derive(Default)]
struct Table {
    /// Where the table starts in the output.
    start: usize,
    rows: Vec<Vec<String>>,
    header: bool,
    /// Start of the current cell in the output.
    cell: Option<usize>,
}

#[derive(Default)]
struct Writer {
    out: String,
    /// Inside a dropped element: (name, nesting depth).
    skip: Option<(String, usize)>,
    lists: Vec<List>,
    /// Open links: (output position, href).
    links: Vec<(usize, Option<String>)>,
    /// Open `<pre>`: (output position, language).
    pre: Option<(usize, String)>,
    /// Open blockquotes: output positions.
    quotes: Vec<usize>,
    tables: Vec<Table>,
    heading: bool,
    /// A link or span just closed: separate it from a following word, the way
    /// adjacent inline boxes look separate in a browser.
    pending_space: bool,
}

const BLOCKS: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "main",
    "header",
    "footer",
    "nav",
    "aside",
    "form",
    "figure",
    "figcaption",
    "details",
    "summary",
    "dl",
    "dt",
    "dd",
    "address",
    "fieldset",
    "body",
    "html",
];

impl Writer {
    fn indent(&self) -> String {
        "   ".repeat(self.lists.len())
    }

    fn at_line_start(&self) -> bool {
        self.out.is_empty() || self.out.ends_with('\n')
    }

    fn trim_trailing_spaces(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
    }

    fn newline(&mut self) {
        self.pending_space = false;
        self.trim_trailing_spaces();
        if !self.at_line_start() {
            self.out.push('\n');
        }
    }

    /// Starts a new block: a blank line, or a plain line break inside lists and tables.
    fn block(&mut self) {
        self.newline();
        if self.out.is_empty() || !self.lists.is_empty() || !self.tables.is_empty() {
            return;
        }
        if !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    fn push(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if std::mem::take(&mut self.pending_space)
            && !self.at_line_start()
            && !self.out.ends_with(char::is_whitespace)
            && !s.starts_with(|c: char| c.is_whitespace() || ".,;:!?)]}'\"".contains(c))
        {
            self.out.push(' ');
        }
        if self.at_line_start() && !self.lists.is_empty() && self.tables.is_empty() {
            let indent = self.indent();
            self.out.push_str(&indent);
        }
        self.out.push_str(s);
    }

    fn text(&mut self, raw: &str) {
        let decoded = decode_entities(raw);
        if self.pre.is_some() {
            self.out.push_str(&decoded);
            return;
        }
        let mut collapsed = String::with_capacity(decoded.len());
        let mut space = false;
        for c in decoded.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                space = true;
            } else {
                if space {
                    collapsed.push(' ');
                }
                space = false;
                collapsed.push(if c == '\u{a0}' { ' ' } else { c });
            }
        }
        if space {
            collapsed.push(' ');
        }
        let leading_ok = !(self.at_line_start() || self.out.ends_with(' '));
        let collapsed = if leading_ok {
            collapsed.as_str()
        } else {
            collapsed.trim_start()
        };
        self.push(collapsed);
    }

    fn token(&mut self, token: Token) {
        if let Some((skip, depth)) = &mut self.skip {
            match &token {
                Token::Start {
                    name,
                    self_closing: false,
                    ..
                } if name == skip => *depth += 1,
                Token::End(name) if name == skip => {
                    *depth -= 1;
                    if *depth == 0 {
                        self.skip = None;
                    }
                }
                _ => {}
            }
            return;
        }
        match token {
            Token::Text(t) => self.text(&t),
            Token::Start {
                name,
                attrs,
                self_closing,
            } => {
                if SKIP.contains(&name.as_str()) {
                    if !self_closing && !VOID.contains(&name.as_str()) {
                        self.skip = Some((name, 1));
                    }
                    return;
                }
                self.start(&name, &attrs);
                if self_closing && !VOID.contains(&name.as_str()) {
                    self.end(&name);
                }
            }
            Token::End(name) => self.end(&name),
        }
    }

    fn start(&mut self, name: &str, attrs: &[(String, String)]) {
        if self.pre.is_some() {
            if name == "code" {
                if let (Some((_, lang)), Some(class)) = (&mut self.pre, attr(attrs, "class")) {
                    if let Some(l) = class
                        .split_whitespace()
                        .find_map(|c| c.strip_prefix("language-"))
                    {
                        *lang = l.to_string();
                    }
                }
            }
            if name == "br" {
                self.out.push('\n');
            }
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.block();
                let level = name[1..].parse::<usize>().unwrap_or(1);
                self.push(&"#".repeat(level));
                self.out.push(' ');
                self.heading = true;
            }
            "ul" | "ol" => {
                if self.lists.is_empty() {
                    self.block();
                } else {
                    self.newline();
                }
                let start = attr(attrs, "start")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1);
                self.lists.push(List {
                    ordered: name == "ol",
                    next: start,
                });
            }
            "li" => {
                self.newline();
                let depth = self.lists.len().max(1) - 1;
                let marker = match self.lists.last_mut() {
                    Some(list) if list.ordered => {
                        list.next += 1;
                        format!("{}. ", list.next - 1)
                    }
                    _ => "- ".to_string(),
                };
                self.out.push_str(&"   ".repeat(depth));
                self.out.push_str(&marker);
            }
            "a" => {
                let href = attr(attrs, "href")
                    .filter(|h| !h.is_empty() && !h.starts_with("javascript:"))
                    .map(str::to_string);
                if self.at_line_start() && !self.lists.is_empty() && self.tables.is_empty() {
                    let indent = self.indent();
                    self.out.push_str(&indent);
                } else if !self.at_line_start()
                    && !self
                        .out
                        .ends_with(|c: char| c.is_whitespace() || "([`*_".contains(c))
                {
                    self.out.push(' ');
                }
                self.pending_space = false;
                self.links.push((self.out.len(), href));
            }
            "img" => {
                let alt = attr(attrs, "alt").unwrap_or("");
                if let Some(src) = attr(attrs, "src") {
                    self.push(&format!("![{alt}]({src})"));
                }
            }
            "br" => {
                if self.heading || !self.tables.is_empty() {
                    self.out.push(' ');
                } else {
                    self.out.push('\n');
                }
            }
            "hr" => {
                self.block();
                self.out.push_str("---");
                self.block();
            }
            "strong" | "b" => self.push("**"),
            "em" | "i" => self.push("_"),
            "del" | "s" => self.push("~~"),
            "code" | "kbd" | "samp" => self.push("`"),
            "pre" => {
                self.block();
                self.pre = Some((self.out.len(), String::new()));
            }
            "blockquote" => {
                self.block();
                self.quotes.push(self.out.len());
            }
            "table" => {
                self.block();
                self.tables.push(Table {
                    start: self.out.len(),
                    ..Table::default()
                });
            }
            "tr" => {
                if let Some(t) = self.tables.last_mut() {
                    t.rows.push(Vec::new());
                }
            }
            "th" | "td" => {
                let pos = self.out.len();
                if let Some(t) = self.tables.last_mut() {
                    if name == "th" && t.rows.len() <= 1 {
                        t.header = true;
                    }
                    if t.rows.is_empty() {
                        t.rows.push(Vec::new());
                    }
                    t.cell = Some(pos);
                }
            }
            _ if BLOCKS.contains(&name) => self.block(),
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        if let Some((start, lang)) = &self.pre {
            if name != "pre" {
                return;
            }
            let (start, lang) = (*start, lang.clone());
            let code = self.out.split_off(start);
            let code = code.trim_matches('\n');
            let fence = if code.contains("```") { "````" } else { "```" };
            self.out
                .push_str(&format!("{fence}{lang}\n{code}\n{fence}"));
            self.pre = None;
            self.block();
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.heading = false;
                self.block();
            }
            "ul" | "ol" => {
                self.lists.pop();
                if self.lists.is_empty() {
                    self.block();
                } else {
                    self.newline();
                }
            }
            "li" => self.newline(),
            "a" => {
                let Some((start, href)) = self.links.pop() else {
                    return;
                };
                let text = self.out.split_off(start.min(self.out.len()));
                let label = text.trim();
                match href {
                    Some(href) if !label.is_empty() => {
                        let lead = if text.starts_with(' ') { " " } else { "" };
                        self.out.push_str(&format!("{lead}[{label}]({href})"));
                        if text.ends_with(' ') {
                            self.out.push(' ');
                        }
                    }
                    _ => self.out.push_str(&text),
                }
                self.pending_space = true;
            }
            "span" => self.pending_space = true,
            "strong" | "b" => {
                self.trim_trailing_spaces();
                self.out.push_str("**");
            }
            "em" | "i" => {
                self.trim_trailing_spaces();
                self.out.push('_');
            }
            "del" | "s" => self.out.push_str("~~"),
            "code" | "kbd" | "samp" => {
                self.trim_trailing_spaces();
                self.out.push('`');
            }
            "blockquote" => {
                let Some(start) = self.quotes.pop() else {
                    return;
                };
                let inner = self.out.split_off(start.min(self.out.len()));
                let quoted: Vec<String> = inner
                    .trim()
                    .lines()
                    .map(|l| {
                        if l.is_empty() {
                            ">".to_string()
                        } else {
                            format!("> {l}")
                        }
                    })
                    .collect();
                self.out.push_str(&quoted.join("\n"));
                self.block();
            }
            "th" | "td" => {
                let Some(t) = self.tables.last_mut() else {
                    return;
                };
                let Some(pos) = t.cell.take() else { return };
                let text = self.out.split_off(pos.min(self.out.len()));
                let cell = text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace('|', "\\|");
                if let Some(row) = self.tables.last_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(cell);
                }
            }
            "table" => {
                let Some(t) = self.tables.pop() else { return };
                self.out.truncate(t.start.min(self.out.len()));
                let rows: Vec<&Vec<String>> = t.rows.iter().filter(|r| !r.is_empty()).collect();
                let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                if cols > 0 {
                    let line = |cells: &[String]| {
                        let mut padded: Vec<String> = cells.to_vec();
                        padded.resize(cols, String::new());
                        format!("| {} |", padded.join(" | "))
                    };
                    let (head, body): (Vec<String>, &[&Vec<String>]) = if t.header {
                        (rows[0].to_vec(), &rows[1..])
                    } else {
                        (vec![String::new(); cols], &rows[..])
                    };
                    let mut lines = vec![line(&head), format!("|{}", " --- |".repeat(cols))];
                    lines.extend(body.iter().map(|r| line(r)));
                    self.out.push_str(&lines.join("\n"));
                }
                self.block();
            }
            _ if BLOCKS.contains(&name) => self.block(),
            _ => {}
        }
    }

    fn finish(self) -> String {
        let mut lines: Vec<&str> = Vec::new();
        let mut blank = 0;
        for line in self.out.lines() {
            let line = line.trim_end_matches(' ');
            let line = if line.trim().is_empty() { "" } else { line };
            if line.is_empty() {
                blank += 1;
                if blank > 1 || lines.is_empty() {
                    continue;
                }
            } else {
                blank = 0;
            }
            lines.push(line);
        }
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        let mut out = String::new();
        for (i, line) in lines.iter().enumerate() {
            out.push_str(line);
            if i + 1 < lines.len() {
                out.push('\n');
            }
        }
        out.push('\n');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_paragraphs_and_links() {
        let md = html_to_markdown(
            "<!DOCTYPE html><html><head><title>T</title><style>p{}</style></head><body>\
             <h1>Hello &amp; welcome</h1><p>Read <a href=\"/docs\">the   docs</a> now.</p>\
             <script>alert(1)</script><svg><path d=\"M0\"/></svg></body></html>",
        );
        assert_eq!(md, "# Hello & welcome\n\nRead [the docs](/docs) now.\n");
    }

    #[test]
    fn lists_nested_and_ordered() {
        let md = html_to_markdown(
            "<ul><li>one</li><li>two<ul><li>inner</li></ul></li></ul><ol><li>a</li><li>b</li></ol>",
        );
        assert_eq!(md, "- one\n- two\n   - inner\n\n1. a\n2. b\n");
    }

    #[test]
    fn tables_code_and_emphasis() {
        let md = html_to_markdown(
            "<table><thead><tr><th>Path</th><th>Kind</th></tr></thead>\
             <tbody><tr><td><code>/</code></td><td>page</td></tr><tr><td>a|b</td><td>x</td></tr></tbody></table>\
             <pre><code class=\"language-rust\">fn main() {\n    &lt;x&gt;\n}</code></pre>\
             <p><strong>bold</strong> and <em>em</em></p>",
        );
        assert_eq!(
            md,
            "| Path | Kind |\n| --- | --- |\n| `/` | page |\n| a\\|b | x |\n\n\
             ```rust\nfn main() {\n    <x>\n}\n```\n\n**bold** and _em_\n"
        );
    }

    #[test]
    fn adjacent_inline_elements_stay_separate_words() {
        let md = html_to_markdown(
            "<nav><a href=\"/a\">A</a><a href=\"/b\">B</a></nav>\
             <p><span>▶</span>app/</p><p><a href=\"/\">/</a><span>200</span></p>\
             <p><a href=\"/x\">x</a>, then <span>y</span>.</p>",
        );
        assert_eq!(
            md,
            "[A](/a) [B](/b)\n\n▶ app/\n\n[/](/) 200\n\n[x](/x), then y.\n"
        );
    }

    #[test]
    fn quotes_images_and_breaks() {
        let md = html_to_markdown(
            "<blockquote><p>quoted</p></blockquote><p><img src=\"/a.png\" alt=\"A\"></p><h2>One<br>Two</h2>",
        );
        assert_eq!(md, "> quoted\n\n![A](/a.png)\n\n## One Two\n");
    }
}
