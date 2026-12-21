//! A small HTML tree and CSS selector engine for response assertions.
//!
//! The tree is built from the same tokenizer as the Markdown conversion: forgiving, no
//! dependencies, and good for the well-formed markup `view!` writes. Selectors cover what
//! tests ask for: `tag`, `*`, `#id`, `.class`, `[attr]`, `[attr=v]` (also `~=`, `^=`, `$=`,
//! `*=`), `:first-child`, `:last-child`, descendant (` `), child (`>`), sibling (`+`, `~`)
//! combinators and lists (`a, b`).

use crate::markdown::{decode_entities, tokenize, Token, VOID};

/// Elements whose content is raw text: never parsed for tags, never entity-decoded.
const RAW_TEXT: &[&str] = &["script", "style"];

#[derive(Debug)]
enum Kind {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
    },
    Text(String),
}

#[derive(Debug)]
struct Node {
    kind: Kind,
    parent: Option<usize>,
    children: Vec<usize>,
}

/// A parsed HTML document.
#[derive(Debug)]
pub(crate) struct Document {
    nodes: Vec<Node>,
}

impl Document {
    pub(crate) fn parse(html: &str) -> Document {
        let mut nodes = vec![Node {
            kind: Kind::Element {
                name: "#document".into(),
                attrs: Vec::new(),
            },
            parent: None,
            children: Vec::new(),
        }];
        let mut stack: Vec<usize> = vec![0];
        let push = |nodes: &mut Vec<Node>, parent: usize, kind: Kind| {
            let id = nodes.len();
            nodes.push(Node {
                kind,
                parent: Some(parent),
                children: Vec::new(),
            });
            nodes[parent].children.push(id);
            id
        };
        for token in tokenize(html) {
            let top = *stack.last().unwrap_or(&0);
            match token {
                Token::Text(text) => {
                    let raw = matches!(&nodes[top].kind, Kind::Element { name, .. } if RAW_TEXT.contains(&name.as_str()));
                    let text = if raw { text } else { decode_entities(&text) };
                    push(&mut nodes, top, Kind::Text(text));
                }
                Token::Start {
                    name,
                    attrs,
                    self_closing,
                } => {
                    // The optional end tags `view!` users leave out most: `<p>`, `<li>`, `<option>`.
                    if let Kind::Element { name: open, .. } = &nodes[top].kind {
                        if (open == "li" && name == "li")
                            || (open == "option" && name == "option")
                            || (open == "p" && is_block(&name))
                        {
                            stack.pop();
                        }
                    }
                    let parent = *stack.last().unwrap_or(&0);
                    let void = VOID.contains(&name.as_str()) || self_closing;
                    let id = push(&mut nodes, parent, Kind::Element { name, attrs });
                    if !void {
                        stack.push(id);
                    }
                }
                Token::End(name) => {
                    let open = stack.iter().rposition(|&id| {
                        matches!(&nodes[id].kind, Kind::Element { name: n, .. } if *n == name)
                    });
                    if let Some(at) = open.filter(|&at| at > 0) {
                        stack.truncate(at);
                    }
                }
            }
        }
        Document { nodes }
    }

    /// The elements matching `selector`, in document order.
    pub(crate) fn select(&self, selector: &Selector) -> Vec<usize> {
        (1..self.nodes.len())
            .filter(|&id| self.is_element(id) && selector.matches(self, id))
            .collect()
    }

    fn is_element(&self, id: usize) -> bool {
        matches!(self.nodes[id].kind, Kind::Element { .. })
    }

    fn name(&self, id: usize) -> &str {
        match &self.nodes[id].kind {
            Kind::Element { name, .. } => name,
            Kind::Text(_) => "",
        }
    }

    pub(crate) fn attr(&self, id: usize, attr: &str) -> Option<&str> {
        match &self.nodes[id].kind {
            Kind::Element { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(attr))
                .map(|(_, v)| v.as_str()),
            Kind::Text(_) => None,
        }
    }

    /// The element siblings before `id`, nearest first.
    fn prev_elements(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        let siblings: &[usize] = match self.nodes[id].parent {
            Some(p) => &self.nodes[p].children,
            None => &[],
        };
        let at = siblings.iter().position(|&c| c == id).unwrap_or(0);
        siblings[..at]
            .iter()
            .rev()
            .copied()
            .filter(|&c| self.is_element(c))
    }

    fn next_elements(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        let siblings: &[usize] = match self.nodes[id].parent {
            Some(p) => &self.nodes[p].children,
            None => &[],
        };
        let at = siblings.iter().position(|&c| c == id).map_or(0, |i| i + 1);
        siblings[at..]
            .iter()
            .copied()
            .filter(|&c| self.is_element(c))
    }

    /// The text content, whitespace collapsed and trimmed.
    pub(crate) fn text(&self, id: usize) -> String {
        let mut raw = String::new();
        self.collect_text(id, &mut raw);
        raw.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn collect_text(&self, id: usize, out: &mut String) {
        match &self.nodes[id].kind {
            Kind::Text(t) => out.push_str(t),
            Kind::Element { name, .. } => {
                if name == "script" || name == "style" || name == "template" {
                    return;
                }
                if name == "br" {
                    out.push('\n');
                }
                for &c in &self.nodes[id].children {
                    self.collect_text(c, out);
                }
            }
        }
    }

    /// The element's markup, re-serialized (attributes in source order, entities escaped).
    pub(crate) fn outer_html(&self, id: usize) -> String {
        let mut out = String::new();
        self.write_html(id, &mut out);
        out
    }

    /// The markup of the element's children.
    pub(crate) fn inner_html(&self, id: usize) -> String {
        let mut out = String::new();
        for &c in &self.nodes[id].children {
            self.write_html(c, &mut out);
        }
        out
    }

    fn write_html(&self, id: usize, out: &mut String) {
        match &self.nodes[id].kind {
            Kind::Text(t) => {
                let raw = self.nodes[id]
                    .parent
                    .is_some_and(|p| RAW_TEXT.contains(&self.name(p)));
                if raw {
                    out.push_str(t);
                } else {
                    out.push_str(&crate::view::escape(t));
                }
            }
            Kind::Element { name, attrs } => {
                out.push('<');
                out.push_str(name);
                for (k, v) in attrs {
                    out.push(' ');
                    out.push_str(k);
                    out.push_str("=\"");
                    out.push_str(&crate::view::escape(v));
                    out.push('"');
                }
                out.push('>');
                if VOID.contains(&name.as_str()) {
                    return;
                }
                for &c in &self.nodes[id].children {
                    self.write_html(c, out);
                }
                out.push_str("</");
                out.push_str(name);
                out.push('>');
            }
        }
    }

    /// A short outline of the document's elements (tag#id.class), for failure messages.
    pub(crate) fn outline(&self, max: usize) -> String {
        let mut lines = Vec::new();
        self.outline_into(0, 0, &mut lines, max);
        if lines.len() >= max {
            lines.push("  …".into());
        }
        lines.join("\n")
    }

    fn outline_into(&self, id: usize, depth: usize, lines: &mut Vec<String>, max: usize) {
        for &c in &self.nodes[id].children {
            if lines.len() >= max {
                return;
            }
            if let Kind::Element { name, .. } = &self.nodes[c].kind {
                if name == "head" || name == "script" || name == "style" {
                    continue;
                }
                let mut line = format!("{}{name}", "  ".repeat(depth + 1));
                if let Some(id) = self.attr(c, "id") {
                    line.push_str(&format!("#{id}"));
                }
                if let Some(class) = self.attr(c, "class") {
                    for cl in class.split_whitespace() {
                        line.push_str(&format!(".{cl}"));
                    }
                }
                lines.push(line);
                self.outline_into(c, depth + 1, lines, max);
            }
        }
    }
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "div"
            | "dl"
            | "fieldset"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "ul"
    )
}

// ------------------------------------------------------------------ selectors

#[derive(Clone, Debug, PartialEq)]
enum AttrOp {
    Exists,
    Equals(String),
    Word(String),
    Prefix(String),
    Suffix(String),
    Contains(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, AttrOp)>,
    first_child: bool,
    last_child: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

/// One selector of a list: compounds from left to right, each with the combinator that
/// joins it to the previous one.
#[derive(Clone, Debug, PartialEq)]
struct Complex(Vec<(Combinator, Compound)>);

/// A parsed selector list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Selector(Vec<Complex>);

impl Selector {
    /// Parses a selector; the error says what is not supported.
    pub(crate) fn parse(input: &str) -> Result<Selector, String> {
        let mut list = Vec::new();
        for part in split_list(input) {
            list.push(parse_complex(part.trim())?);
        }
        if list.is_empty() {
            return Err("the selector is empty".into());
        }
        Ok(Selector(list))
    }

    fn matches(&self, doc: &Document, id: usize) -> bool {
        self.0.iter().any(|c| matches_complex(doc, id, &c.0))
    }
}

/// Splits on commas outside `[...]` and quotes.
fn split_list(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut start) = (0, None, 0);
    for (i, c) in input.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => depth += 1,
            (None, ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

fn parse_complex(input: &str) -> Result<Complex, String> {
    if input.is_empty() {
        return Err("empty selector in a list (a stray `,`?)".into());
    }
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut out: Vec<(Combinator, Compound)> = Vec::new();
    let mut pending = Combinator::Descendant;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || matches!(c, '>' | '+' | '~') {
            let mut comb = Combinator::Descendant;
            while i < chars.len()
                && (chars[i].is_whitespace() || matches!(chars[i], '>' | '+' | '~'))
            {
                match chars[i] {
                    '>' => comb = Combinator::Child,
                    '+' => comb = Combinator::Adjacent,
                    '~' => comb = Combinator::Sibling,
                    _ => {}
                }
                i += 1;
            }
            if out.is_empty() || i >= chars.len() {
                return Err(format!(
                    "a combinator needs a selector on both sides in `{input}`"
                ));
            }
            pending = comb;
            continue;
        }
        let (compound, next) = parse_compound(&chars, i, input)?;
        out.push((pending, compound));
        i = next;
    }
    Ok(Complex(out))
}

fn ident(chars: &[char], mut i: usize) -> (String, usize) {
    let start = i;
    while i < chars.len() && (chars[i].is_alphanumeric() || matches!(chars[i], '-' | '_')) {
        i += 1;
    }
    (chars[start..i].iter().collect(), i)
}

fn parse_compound(chars: &[char], mut i: usize, input: &str) -> Result<(Compound, usize), String> {
    let mut c = Compound::default();
    let start = i;
    if chars[i] == '*' {
        i += 1;
    } else if chars[i].is_alphabetic() {
        let (name, next) = ident(chars, i);
        c.tag = Some(name.to_ascii_lowercase());
        i = next;
    }
    while i < chars.len() {
        match chars[i] {
            '#' => {
                let (name, next) = ident(chars, i + 1);
                if name.is_empty() {
                    return Err(format!("`#` needs an id in `{input}`"));
                }
                c.id = Some(name);
                i = next;
            }
            '.' => {
                let (name, next) = ident(chars, i + 1);
                if name.is_empty() {
                    return Err(format!("`.` needs a class name in `{input}`"));
                }
                c.classes.push(name);
                i = next;
            }
            '[' => {
                let close = chars[i..]
                    .iter()
                    .position(|&ch| ch == ']')
                    .map(|p| i + p)
                    .ok_or_else(|| format!("unclosed `[` in `{input}`"))?;
                let body: String = chars[i + 1..close].iter().collect();
                c.attrs.push(parse_attr(body.trim(), input)?);
                i = close + 1;
            }
            ':' => {
                let (name, next) = ident(chars, i + 1);
                match name.as_str() {
                    "first-child" => c.first_child = true,
                    "last-child" => c.last_child = true,
                    other => {
                        return Err(format!(
                            "`:{other}` is not supported in `{input}` (use :first-child, :last-child, or select and index)"
                        ))
                    }
                }
                i = next;
            }
            ch if ch.is_whitespace() || matches!(ch, '>' | '+' | '~') => break,
            ch => return Err(format!("unexpected `{ch}` in `{input}`")),
        }
    }
    if i == start {
        return Err(format!("unexpected `{}` in `{input}`", chars[i]));
    }
    Ok((c, i))
}

fn parse_attr(body: &str, input: &str) -> Result<(String, AttrOp), String> {
    let Some(eq) = body.find('=') else {
        if body.is_empty() {
            return Err(format!("`[]` needs an attribute name in `{input}`"));
        }
        return Ok((body.to_ascii_lowercase(), AttrOp::Exists));
    };
    let (name, op) = match body[..eq].chars().last() {
        Some(op @ ('~' | '^' | '$' | '*')) => (&body[..eq - 1], Some(op)),
        _ => (&body[..eq], None),
    };
    let raw = body[eq + 1..].trim();
    let value = match raw.chars().next() {
        Some(q @ ('"' | '\'')) if raw.len() >= 2 && raw.ends_with(q) => {
            raw[1..raw.len() - 1].to_string()
        }
        _ => raw.to_string(),
    };
    let op = match op {
        None => AttrOp::Equals(value),
        Some('~') => AttrOp::Word(value),
        Some('^') => AttrOp::Prefix(value),
        Some('$') => AttrOp::Suffix(value),
        _ => AttrOp::Contains(value),
    };
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty() {
        return Err(format!("`[=...]` needs an attribute name in `{input}`"));
    }
    Ok((name, op))
}

fn matches_compound(doc: &Document, id: usize, c: &Compound) -> bool {
    if !doc.is_element(id) {
        return false;
    }
    if c.tag.as_deref().is_some_and(|t| t != doc.name(id)) {
        return false;
    }
    if let Some(want) = &c.id {
        if doc.attr(id, "id") != Some(want.as_str()) {
            return false;
        }
    }
    if !c.classes.is_empty() {
        let class = doc.attr(id, "class").unwrap_or("");
        if !c
            .classes
            .iter()
            .all(|want| class.split_whitespace().any(|have| have == want))
        {
            return false;
        }
    }
    for (name, op) in &c.attrs {
        let Some(v) = doc.attr(id, name) else {
            return false;
        };
        let ok = match op {
            AttrOp::Exists => true,
            AttrOp::Equals(w) => v == w,
            AttrOp::Word(w) => v.split_whitespace().any(|x| x == w),
            AttrOp::Prefix(w) => !w.is_empty() && v.starts_with(w.as_str()),
            AttrOp::Suffix(w) => !w.is_empty() && v.ends_with(w.as_str()),
            AttrOp::Contains(w) => !w.is_empty() && v.contains(w.as_str()),
        };
        if !ok {
            return false;
        }
    }
    if c.first_child && doc.prev_elements(id).next().is_some() {
        return false;
    }
    if c.last_child && doc.next_elements(id).next().is_some() {
        return false;
    }
    true
}

/// Right to left: the last compound must match `id`, then each combinator walks back.
fn matches_complex(doc: &Document, id: usize, parts: &[(Combinator, Compound)]) -> bool {
    let Some(((comb, last), rest)) = parts.split_last() else {
        return false;
    };
    if !matches_compound(doc, id, last) {
        return false;
    }
    if rest.is_empty() {
        return true;
    }
    let ancestors = || {
        std::iter::successors(doc.nodes[id].parent, |&p| doc.nodes[p].parent).filter(|&p| p != 0)
    };
    match comb {
        Combinator::Descendant => ancestors().any(|a| matches_complex(doc, a, rest)),
        Combinator::Child => ancestors()
            .next()
            .is_some_and(|p| matches_complex(doc, p, rest)),
        Combinator::Adjacent => doc
            .prev_elements(id)
            .next()
            .is_some_and(|s| matches_complex(doc, s, rest)),
        Combinator::Sibling => doc.prev_elements(id).any(|s| matches_complex(doc, s, rest)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(html: &str, sel: &str) -> Vec<String> {
        let doc = Document::parse(html);
        doc.select(&Selector::parse(sel).unwrap())
            .into_iter()
            .map(|id| doc.text(id))
            .collect()
    }

    const PAGE: &str = r#"<!DOCTYPE html><html><head><title>T</title></head><body>
        <main id="m"><h1 class="title big">Hello &amp; welcome</h1>
        <ul class="list"><li>a<li data-k="2">b</li><li class="x">c</li></ul>
        <p>one<p>two <b>bold</b></p>
        <a href="/blog/x" rel="next prev">x</a><input name="q" value="&lt;1&gt;">
        <script>if (a < b) {}</script></main><footer><h1>f</h1></footer></body></html>"#;

    #[test]
    fn selects_by_tag_class_id_and_attributes() {
        assert_eq!(texts(PAGE, "h1"), ["Hello & welcome", "f"]);
        assert_eq!(texts(PAGE, "h1.title.big"), ["Hello & welcome"]);
        assert_eq!(texts(PAGE, "#m > h1"), ["Hello & welcome"]);
        assert_eq!(texts(PAGE, "main h1, footer h1"), ["Hello & welcome", "f"]);
        assert_eq!(texts(PAGE, "li"), ["a", "b", "c"]);
        assert_eq!(texts(PAGE, "li[data-k=\"2\"]"), ["b"]);
        assert_eq!(texts(PAGE, "li:first-child"), ["a"]);
        assert_eq!(texts(PAGE, "li:last-child"), ["c"]);
        assert_eq!(texts(PAGE, "li + li.x"), ["c"]);
        assert_eq!(texts(PAGE, "a[href^='/blog'][rel~=prev]"), ["x"]);
        assert_eq!(texts(PAGE, "p"), ["one", "two bold"]);
        assert_eq!(texts(PAGE, "ul > *"), ["a", "b", "c"]);
        assert!(texts(PAGE, "footer > li").is_empty());
        let doc = Document::parse(PAGE);
        let input = doc.select(&Selector::parse("input[name=q]").unwrap())[0];
        assert_eq!(doc.attr(input, "value"), Some("<1>"));
        assert_eq!(
            doc.outer_html(input),
            "<input name=\"q\" value=\"&lt;1&gt;\">"
        );
        let script = doc.select(&Selector::parse("script").unwrap())[0];
        assert_eq!(doc.inner_html(script), "if (a < b) {}");
    }

    #[test]
    fn rejects_what_it_does_not_support() {
        assert!(Selector::parse("li:nth-child(2)")
            .unwrap_err()
            .contains(":nth-child"));
        assert!(Selector::parse("a,").is_err());
        assert!(Selector::parse("> a").is_err());
        assert!(Selector::parse("[x").is_err());
        assert!(Selector::parse("").is_err());
    }
}
