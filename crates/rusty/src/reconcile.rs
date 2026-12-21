//! Reconciliation: patches a live DOM tree so it matches a freshly rendered one.
//!
//! When an island component re-renders in the browser, its new HTML is parsed into a
//! detached fragment and [`morph_children`] / [`morph_siblings`] walk both trees together:
//!
//! * text and comments that differ get their data replaced,
//! * elements of the same tag are kept and only their changed attributes are written,
//! * keyed elements (`key=` in `view!`, rendered as `data-rk`) are matched by key, so a
//!   reordered list moves its existing nodes instead of re-creating them,
//! * unkeyed nodes are matched by position (with a short look-ahead, so removing an
//!   element before an `<input>` keeps the input),
//! * new nodes are moved in from the fragment, and leftovers are removed.
//!
//! Live nodes that stay keep their identity, so focus, caret, scroll position and the
//! value of uncontrolled inputs survive a re-render. Form controls get their live
//! `value` / `checked` / `selected` properties synced when the rendered attribute
//! changes (and `value` always, for elements with handlers: React's controlled inputs).
//!
//! The algorithm is written against the [`Dom`] trait: the browser implements it with
//! `web-sys`, the unit tests below with an in-memory tree.

// Only the browser (`hydrate`) and the unit tests below use it.
#![cfg_attr(not(feature = "hydrate"), allow(dead_code))]

use std::collections::HashMap;

/// The attribute `key=` renders to inside an island.
pub(crate) const KEY_ATTR: &str = "data-rk";
/// The attribute elements with `on:` handlers carry inside an island.
pub(crate) const HANDLER_ATTR: &str = "data-rh";

/// How far ahead an unkeyed node looks for a compatible live node.
const LOOK_AHEAD: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Element,
    Text,
    Comment,
    Other,
}

/// The DOM operations reconciliation needs.
pub(crate) trait Dom {
    type Node: Clone + PartialEq;

    fn kind(&self, node: &Self::Node) -> Kind;
    /// The lowercase tag name of an element.
    fn tag(&self, node: &Self::Node) -> String;
    /// The data of a text or comment node.
    fn text(&self, node: &Self::Node) -> String;
    fn set_text(&self, node: &Self::Node, value: &str);
    fn attr(&self, node: &Self::Node, name: &str) -> Option<String>;
    fn attrs(&self, node: &Self::Node) -> Vec<(String, String)>;
    fn set_attr(&self, node: &Self::Node, name: &str, value: &str);
    fn remove_attr(&self, node: &Self::Node, name: &str);
    fn children(&self, node: &Self::Node) -> Vec<Self::Node>;
    /// Inserts (or moves) `node` into `parent`, before `before` or at the end.
    fn insert_before(&self, parent: &Self::Node, node: &Self::Node, before: Option<&Self::Node>);
    fn remove(&self, parent: &Self::Node, node: &Self::Node);
    /// The live `value` property of a form control.
    fn value(&self, node: &Self::Node) -> Option<String>;
    fn set_value(&self, node: &Self::Node, value: &str);
    /// Sets a boolean property (`checked`, `selected`).
    fn set_flag(&self, node: &Self::Node, name: &str, on: bool);
}

fn key<D: Dom>(dom: &D, node: &D::Node) -> Option<String> {
    match dom.kind(node) {
        Kind::Element => dom.attr(node, KEY_ATTR),
        _ => None,
    }
}

fn compatible<D: Dom>(dom: &D, live: &D::Node, fresh: &D::Node) -> bool {
    let kind = dom.kind(live);
    kind == dom.kind(fresh) && (kind != Kind::Element || dom.tag(live) == dom.tag(fresh))
}

/// Makes the children of `live` match the children of `fresh`.
pub(crate) fn morph_children<D: Dom>(dom: &D, live: &D::Node, fresh: &D::Node) {
    let old = dom.children(live);
    let new = dom.children(fresh);
    morph_siblings(dom, live, old, None, new);
}

/// Makes the run of `live` nodes inside `parent` (ending before `end`, or at the end of
/// `parent`) match `fresh`. Fresh nodes that are not matched are moved into `parent`.
pub(crate) fn morph_siblings<D: Dom>(
    dom: &D,
    parent: &D::Node,
    live: Vec<D::Node>,
    end: Option<&D::Node>,
    fresh: Vec<D::Node>,
) {
    let live_keys: Vec<Option<String>> = live.iter().map(|n| key(dom, n)).collect();
    let fresh_keys: Vec<Option<String>> = fresh.iter().map(|n| key(dom, n)).collect();
    // The first live node for each key the fresh list wants. Duplicate keys are not
    // matched (they are removed and re-created), so a bad key never corrupts the order.
    let mut by_key: HashMap<&str, usize> = HashMap::new();
    for (i, k) in live_keys.iter().enumerate() {
        if let Some(k) = k {
            if fresh_keys.iter().any(|f| f.as_deref() == Some(k)) {
                by_key.entry(k.as_str()).or_insert(i);
            }
        }
    }
    let mut used = vec![false; live.len()];
    // Invariant: in the DOM, every placed node comes before every unused live node,
    // so "the first unused node" is where the next fresh node belongs.
    let first_unused = |used: &[bool]| used.iter().position(|u| !u);

    for (f, fk) in fresh.iter().zip(&fresh_keys) {
        // Keyed live nodes nobody wants any more go now, so they never force a move.
        while let Some(c) = first_unused(&used) {
            match &live_keys[c] {
                Some(k) if by_key.get(k.as_str()) != Some(&c) => {
                    dom.remove(parent, &live[c]);
                    used[c] = true;
                }
                _ => break,
            }
        }
        let cursor = first_unused(&used);
        let anchor = cursor.map(|c| &live[c]).or(end);
        match fk {
            Some(k) => match by_key.remove(k.as_str()) {
                Some(j) if compatible(dom, &live[j], f) => {
                    if cursor != Some(j) {
                        dom.insert_before(parent, &live[j], anchor);
                    }
                    used[j] = true;
                    morph_node(dom, &live[j], f);
                }
                _ => dom.insert_before(parent, f, anchor),
            },
            None => {
                let start = cursor.unwrap_or(live.len());
                let found = (start..live.len())
                    .filter(|&j| !used[j] && live_keys[j].is_none())
                    .take(LOOK_AHEAD)
                    .find(|&j| compatible(dom, &live[j], f));
                match found {
                    Some(j) => {
                        // Unkeyed nodes skipped over are gone (index order).
                        for s in start..j {
                            if !used[s] && live_keys[s].is_none() {
                                dom.remove(parent, &live[s]);
                                used[s] = true;
                            }
                        }
                        let cursor = first_unused(&used);
                        if cursor != Some(j) {
                            let anchor = cursor.map(|c| &live[c]).or(end);
                            dom.insert_before(parent, &live[j], anchor);
                        }
                        used[j] = true;
                        morph_node(dom, &live[j], f);
                    }
                    None => dom.insert_before(parent, f, anchor),
                }
            }
        }
    }
    for (node, used) in live.iter().zip(used) {
        if !used {
            dom.remove(parent, node);
        }
    }
}

/// Makes `live` match `fresh` (same kind, and the same tag for elements).
pub(crate) fn morph_node<D: Dom>(dom: &D, live: &D::Node, fresh: &D::Node) {
    match dom.kind(live) {
        Kind::Text | Kind::Comment => {
            let value = dom.text(fresh);
            if dom.text(live) != value {
                dom.set_text(live, &value);
            }
        }
        Kind::Element => morph_element(dom, live, fresh),
        Kind::Other => {}
    }
}

fn morph_element<D: Dom>(dom: &D, live: &D::Node, fresh: &D::Node) {
    let tag = dom.tag(live);
    let old: HashMap<String, String> = dom.attrs(live).into_iter().collect();
    let new = dom.attrs(fresh);
    let controlled = new.iter().any(|(n, _)| n == HANDLER_ATTR);
    for (name, value) in &new {
        if old.get(name) != Some(value) {
            dom.set_attr(live, name, value);
        }
    }
    for name in old.keys() {
        if !new.iter().any(|(n, _)| n == name) {
            dom.remove_attr(live, name);
        }
    }
    let new_value = |name: &str| new.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    let flag = |name: &str| {
        let now = new_value(name).is_some();
        if old.contains_key(name) != now {
            dom.set_flag(live, name, now);
        }
    };
    match tag.as_str() {
        "input" => {
            if let Some(v) = new_value("value") {
                sync_value(
                    dom,
                    live,
                    v,
                    controlled || old.get("value").map(String::as_str) != Some(v),
                );
            }
            flag("checked");
        }
        "option" => flag("selected"),
        "textarea" => {
            // A textarea's initial value is its text; the live value is a property.
            let before: String = dom.children(live).iter().map(|n| dom.text(n)).collect();
            let after: String = dom.children(fresh).iter().map(|n| dom.text(n)).collect();
            morph_children(dom, live, fresh);
            sync_value(dom, live, &after, controlled || before != after);
            return;
        }
        // A JS island's content belongs to its module (`mount`), not to this render.
        "rusty-js" => return,
        _ => {}
    }
    morph_children(dom, live, fresh);
}

fn sync_value<D: Dom>(dom: &D, live: &D::Node, value: &str, wanted: bool) {
    // Writing an equal value would still move the caret: only write a difference.
    if wanted && dom.value(live).as_deref() != Some(value) {
        dom.set_value(live, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// An in-memory DOM that counts the operations reconciliation performs.
    #[derive(Default)]
    struct Mock {
        nodes: RefCell<Vec<MockNode>>,
        ops: RefCell<Vec<String>>,
    }

    #[derive(Clone)]
    struct MockNode {
        kind: Kind,
        tag: String,
        text: String,
        attrs: Vec<(String, String)>,
        children: Vec<usize>,
        parent: Option<usize>,
        value: Option<String>,
        flags: Vec<(String, bool)>,
    }

    enum T {
        El(&'static str, Vec<(&'static str, &'static str)>, Vec<T>),
        Text(&'static str),
        Comment(&'static str),
    }

    fn el(tag: &'static str, attrs: &[(&'static str, &'static str)], children: Vec<T>) -> T {
        T::El(tag, attrs.to_vec(), children)
    }

    fn li(k: &'static str) -> T {
        el("li", &[("data-rk", k)], vec![T::Text(k)])
    }

    impl Mock {
        fn build(&self, t: &T, parent: Option<usize>) -> usize {
            let node = match t {
                T::El(tag, attrs, _) => MockNode {
                    kind: Kind::Element,
                    tag: tag.to_string(),
                    text: String::new(),
                    attrs: attrs
                        .iter()
                        .map(|(a, b)| (a.to_string(), b.to_string()))
                        .collect(),
                    children: vec![],
                    parent,
                    value: None,
                    flags: vec![],
                },
                T::Text(s) | T::Comment(s) => MockNode {
                    kind: if matches!(t, T::Text(_)) {
                        Kind::Text
                    } else {
                        Kind::Comment
                    },
                    tag: String::new(),
                    text: s.to_string(),
                    attrs: vec![],
                    children: vec![],
                    parent,
                    value: None,
                    flags: vec![],
                },
            };
            let id = {
                let mut nodes = self.nodes.borrow_mut();
                nodes.push(node);
                nodes.len() - 1
            };
            if let T::El(tag, attrs, children) = t {
                let kids: Vec<usize> = children.iter().map(|c| self.build(c, Some(id))).collect();
                let mut nodes = self.nodes.borrow_mut();
                nodes[id].children = kids;
                if *tag == "input" {
                    nodes[id].value = attrs
                        .iter()
                        .find(|(a, _)| *a == "value")
                        .map(|(_, v)| v.to_string())
                        .or(Some(String::new()));
                }
            }
            id
        }

        fn root(&self, children: Vec<T>) -> usize {
            self.build(&el("root", &[], children), None)
        }

        fn html(&self, id: usize) -> String {
            let n = self.nodes.borrow()[id].clone();
            match n.kind {
                Kind::Text => n.text,
                Kind::Comment => format!("<!--{}-->", n.text),
                Kind::Element => {
                    let attrs: String = n
                        .attrs
                        .iter()
                        .map(|(a, v)| format!(" {a}=\"{v}\""))
                        .collect();
                    let kids: String = n.children.iter().map(|c| self.html(*c)).collect();
                    format!("<{}{attrs}>{kids}</{}>", n.tag, n.tag)
                }
                Kind::Other => String::new(),
            }
        }

        fn inner(&self, id: usize) -> String {
            let kids = self.nodes.borrow()[id].children.clone();
            kids.iter().map(|c| self.html(*c)).collect()
        }

        fn child(&self, id: usize, i: usize) -> usize {
            self.nodes.borrow()[id].children[i]
        }

        fn ops(&self) -> Vec<String> {
            self.ops.take()
        }

        fn op(&self, s: String) {
            self.ops.borrow_mut().push(s);
        }

        fn morph(&self, live: usize, fresh: Vec<T>) -> Vec<String> {
            let fresh = self.root(fresh);
            self.ops();
            morph_children(self, &live, &fresh);
            self.ops()
        }
    }

    impl Dom for Mock {
        type Node = usize;
        fn kind(&self, n: &usize) -> Kind {
            self.nodes.borrow()[*n].kind
        }
        fn tag(&self, n: &usize) -> String {
            self.nodes.borrow()[*n].tag.clone()
        }
        fn text(&self, n: &usize) -> String {
            self.nodes.borrow()[*n].text.clone()
        }
        fn set_text(&self, n: &usize, v: &str) {
            self.op(format!("text {n} {v}"));
            self.nodes.borrow_mut()[*n].text = v.to_string();
        }
        fn attr(&self, n: &usize, name: &str) -> Option<String> {
            self.nodes.borrow()[*n]
                .attrs
                .iter()
                .find(|(a, _)| a == name)
                .map(|(_, v)| v.clone())
        }
        fn attrs(&self, n: &usize) -> Vec<(String, String)> {
            self.nodes.borrow()[*n].attrs.clone()
        }
        fn set_attr(&self, n: &usize, name: &str, value: &str) {
            self.op(format!("attr {n} {name}={value}"));
            let mut nodes = self.nodes.borrow_mut();
            let attrs = &mut nodes[*n].attrs;
            match attrs.iter_mut().find(|(a, _)| a == name) {
                Some(a) => a.1 = value.to_string(),
                None => attrs.push((name.to_string(), value.to_string())),
            }
        }
        fn remove_attr(&self, n: &usize, name: &str) {
            self.op(format!("unattr {n} {name}"));
            self.nodes.borrow_mut()[*n].attrs.retain(|(a, _)| a != name);
        }
        fn children(&self, n: &usize) -> Vec<usize> {
            self.nodes.borrow()[*n].children.clone()
        }
        fn insert_before(&self, parent: &usize, node: &usize, before: Option<&usize>) {
            self.op(format!("insert {node}"));
            let mut nodes = self.nodes.borrow_mut();
            if let Some(old) = nodes[*node].parent {
                nodes[old].children.retain(|c| c != node);
            }
            let kids = &mut nodes[*parent].children;
            let at = before
                .and_then(|b| kids.iter().position(|c| c == b))
                .unwrap_or(kids.len());
            kids.insert(at, *node);
            nodes[*node].parent = Some(*parent);
        }
        fn remove(&self, parent: &usize, node: &usize) {
            self.op(format!("remove {node}"));
            let mut nodes = self.nodes.borrow_mut();
            nodes[*parent].children.retain(|c| c != node);
            nodes[*node].parent = None;
        }
        fn value(&self, n: &usize) -> Option<String> {
            self.nodes.borrow()[*n].value.clone()
        }
        fn set_value(&self, n: &usize, v: &str) {
            self.op(format!("value {n} {v}"));
            self.nodes.borrow_mut()[*n].value = Some(v.to_string());
        }
        fn set_flag(&self, n: &usize, name: &str, on: bool) {
            self.op(format!("flag {n} {name}={on}"));
            self.nodes.borrow_mut()[*n]
                .flags
                .push((name.to_string(), on));
        }
    }

    #[test]
    fn identical_trees_touch_nothing() {
        let dom = Mock::default();
        let live = dom.root(vec![
            el("p", &[("class", "a")], vec![T::Text("hi")]),
            T::Comment("rc:1"),
        ]);
        let ops = dom.morph(
            live,
            vec![
                el("p", &[("class", "a")], vec![T::Text("hi")]),
                T::Comment("rc:1"),
            ],
        );
        assert!(ops.is_empty(), "{ops:?}");
    }

    #[test]
    fn text_and_attribute_patches_keep_the_nodes() {
        let dom = Mock::default();
        let live = dom.root(vec![el(
            "p",
            &[("class", "a"), ("title", "x")],
            vec![T::Text("1")],
        )]);
        let p = dom.child(live, 0);
        let text = dom.child(p, 0);
        let ops = dom.morph(
            live,
            vec![el("p", &[("class", "b"), ("id", "n")], vec![T::Text("2")])],
        );
        assert_eq!(dom.child(live, 0), p);
        assert_eq!(dom.child(p, 0), text);
        assert_eq!(dom.inner(live), "<p class=\"b\" id=\"n\">2</p>");
        assert_eq!(
            ops,
            [
                format!("attr {p} class=b"),
                format!("attr {p} id=n"),
                format!("unattr {p} title"),
                format!("text {text} 2")
            ]
        );
    }

    #[test]
    fn keyed_moves_reuse_nodes() {
        let dom = Mock::default();
        let live = dom.root(vec![el("ul", &[], vec![li("a"), li("b"), li("c")])]);
        let ul = dom.child(live, 0);
        let (a, b, c) = (dom.child(ul, 0), dom.child(ul, 1), dom.child(ul, 2));
        let ops = dom.morph(live, vec![el("ul", &[], vec![li("c"), li("a"), li("b")])]);
        assert_eq!(dom.children(&ul), vec![c, a, b]);
        // One move, nothing re-created.
        assert_eq!(ops, [format!("insert {c}")]);
    }

    #[test]
    fn keyed_inserts_and_removes() {
        let dom = Mock::default();
        let live = dom.root(vec![el("ul", &[], vec![li("a"), li("b"), li("c")])]);
        let ul = dom.child(live, 0);
        let (a, c) = (dom.child(ul, 0), dom.child(ul, 2));
        let ops = dom.morph(
            live,
            vec![el("ul", &[], vec![li("a"), li("x"), li("c"), li("d")])],
        );
        let kids = dom.children(&ul);
        assert_eq!(kids.len(), 4);
        assert_eq!((kids[0], kids[2]), (a, c));
        assert_eq!(
            dom.inner(ul),
            dom.inner(dom.root(vec![li("a"), li("x"), li("c"), li("d")]))
        );
        // b removed, x and d inserted; a and c untouched.
        assert_eq!(
            ops.iter().filter(|o| o.starts_with("insert")).count(),
            2,
            "{ops:?}"
        );
        assert_eq!(
            ops.iter().filter(|o| o.starts_with("remove")).count(),
            1,
            "{ops:?}"
        );
        assert!(!ops.iter().any(|o| o.starts_with("text")), "{ops:?}");
    }

    #[test]
    fn keyed_reverse_and_emptying() {
        let dom = Mock::default();
        let live = dom.root(vec![li("1"), li("2"), li("3"), li("4")]);
        let before = dom.children(&live);
        dom.morph(live, vec![li("4"), li("3"), li("2"), li("1")]);
        let mut after = dom.children(&live);
        after.reverse();
        assert_eq!(after, before);
        dom.morph(live, vec![]);
        assert!(dom.children(&live).is_empty());
    }

    #[test]
    fn duplicate_keys_still_render_the_fresh_list() {
        let dom = Mock::default();
        let live = dom.root(vec![li("a"), li("a"), li("b")]);
        dom.morph(live, vec![li("b"), li("a"), li("a")]);
        assert_eq!(
            dom.inner(live),
            dom.inner(dom.root(vec![li("b"), li("a"), li("a")]))
        );
    }

    #[test]
    fn unkeyed_lists_are_matched_by_index() {
        let dom = Mock::default();
        let live = dom.root(vec![
            el("li", &[], vec![T::Text("a")]),
            el("li", &[], vec![T::Text("b")]),
        ]);
        let first = dom.child(live, 0);
        let ops = dom.morph(
            live,
            vec![
                el("li", &[], vec![T::Text("b")]),
                el("li", &[], vec![T::Text("c")]),
                el("li", &[], vec![T::Text("d")]),
            ],
        );
        assert_eq!(dom.child(live, 0), first);
        assert_eq!(dom.inner(live), "<li>b</li><li>c</li><li>d</li>");
        assert_eq!(
            ops.iter().filter(|o| o.starts_with("insert")).count(),
            1,
            "{ops:?}"
        );
    }

    #[test]
    fn removing_a_conditional_element_keeps_the_next_one() {
        let dom = Mock::default();
        let live = dom.root(vec![
            el("p", &[], vec![T::Text("error")]),
            el("input", &[("data-rh", "0.0")], vec![]),
        ]);
        let input = dom.child(live, 1);
        let ops = dom.morph(live, vec![el("input", &[("data-rh", "0.0")], vec![])]);
        assert_eq!(dom.children(&live), vec![input]);
        assert!(!ops.iter().any(|o| o.starts_with("insert")), "{ops:?}");
        // And adding it back inserts only the paragraph.
        let ops = dom.morph(
            live,
            vec![
                el("p", &[], vec![T::Text("error")]),
                el("input", &[("data-rh", "0.0")], vec![]),
            ],
        );
        assert_eq!(dom.child(live, 1), input);
        assert_eq!(
            ops.iter().filter(|o| o.starts_with("insert")).count(),
            1,
            "{ops:?}"
        );
    }

    #[test]
    fn element_kind_or_tag_changes_replace_the_node() {
        let dom = Mock::default();
        let live = dom.root(vec![el("b", &[], vec![T::Text("x")])]);
        dom.morph(live, vec![el("i", &[], vec![T::Text("x")])]);
        assert_eq!(dom.inner(live), "<i>x</i>");
        dom.morph(live, vec![T::Text("plain")]);
        assert_eq!(dom.inner(live), "plain");
    }

    #[test]
    fn a_region_between_markers_is_morphed_in_place() {
        let dom = Mock::default();
        let live = dom.root(vec![
            el("h1", &[], vec![]),
            T::Comment("rc:1"),
            el("p", &[], vec![T::Text("old")]),
            T::Comment("/rc:1"),
            el("footer", &[], vec![]),
        ]);
        let kids = dom.children(&live);
        let fresh = dom.root(vec![
            el("p", &[], vec![T::Text("new")]),
            el("span", &[], vec![]),
        ]);
        morph_siblings(
            &dom,
            &live,
            vec![kids[2]],
            Some(&kids[3]),
            dom.children(&fresh),
        );
        assert_eq!(
            dom.inner(live),
            "<h1></h1><!--rc:1--><p>new</p><span></span><!--/rc:1--><footer></footer>"
        );
        assert_eq!(dom.child(live, 2), kids[2]);
    }

    #[test]
    fn controlled_inputs_sync_the_live_value_only_when_it_differs() {
        let dom = Mock::default();
        let live = dom.root(vec![el(
            "input",
            &[("data-rh", "0.1"), ("value", "")],
            vec![],
        )]);
        let input = dom.child(live, 0);
        // The person typed "ab"; the state follows: no write (the caret stays).
        dom.set_value(&input, "ab");
        dom.ops();
        let ops = dom.morph(
            live,
            vec![el("input", &[("data-rh", "0.1"), ("value", "ab")], vec![])],
        );
        assert_eq!(ops, [format!("attr {input} value=ab")]);
        // The state is cleared: the live value is reset.
        let ops = dom.morph(
            live,
            vec![el("input", &[("data-rh", "0.1"), ("value", "")], vec![])],
        );
        assert_eq!(
            ops,
            [format!("attr {input} value="), format!("value {input} ")]
        );
    }

    #[test]
    fn uncontrolled_inputs_keep_what_was_typed() {
        let dom = Mock::default();
        let live = dom.root(vec![
            el("input", &[("value", "start")], vec![]),
            el("p", &[], vec![T::Text("1")]),
        ]);
        let input = dom.child(live, 0);
        dom.set_value(&input, "typed");
        dom.ops();
        let ops = dom.morph(
            live,
            vec![
                el("input", &[("value", "start")], vec![]),
                el("p", &[], vec![T::Text("2")]),
            ],
        );
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert_eq!(dom.value(&input).as_deref(), Some("typed"));
    }

    #[test]
    fn checked_follows_the_attribute_when_it_changes() {
        let dom = Mock::default();
        let live = dom.root(vec![el("input", &[("type", "checkbox")], vec![])]);
        let input = dom.child(live, 0);
        let ops = dom.morph(
            live,
            vec![el(
                "input",
                &[("type", "checkbox"), ("checked", "")],
                vec![],
            )],
        );
        assert!(
            ops.contains(&format!("flag {input} checked=true")),
            "{ops:?}"
        );
        let ops = dom.morph(
            live,
            vec![el(
                "input",
                &[("type", "checkbox"), ("checked", "")],
                vec![],
            )],
        );
        assert!(ops.is_empty(), "{ops:?}");
    }

    #[test]
    fn js_islands_are_opaque() {
        let dom = Mock::default();
        let live = dom.root(vec![el(
            "rusty-js",
            &[("data-module", "chart")],
            vec![el("canvas", &[], vec![])],
        )]);
        let ops = dom.morph(
            live,
            vec![el(
                "rusty-js",
                &[("data-module", "chart")],
                vec![T::Text("fallback")],
            )],
        );
        assert!(ops.is_empty(), "{ops:?}");
        assert_eq!(
            dom.inner(live),
            "<rusty-js data-module=\"chart\"><canvas></canvas></rusty-js>"
        );
    }
}
