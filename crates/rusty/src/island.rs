//! Islands: components that render on the server and hydrate in the browser from WASM.
//!
//! An `#[island]` component renders to
//!
//! ```html
//! <rusty-island data-island="Counter" data-props="{&quot;start&quot;:0}" style="display:contents">…</rusty-island>
//! ```
//!
//! Inside an island, `view!` adds deterministic hydration markers, numbered in render order:
//!
//! * `data-rh="N"` on an element with an `on:event` handler or a reactive attribute,
//! * `<!--rh:N-->…<!--/rh-->` around a reactive child (`{signal}`, `{move || …}`).
//!
//! The browser runs the same component code (compiled to `wasm32` with the `hydrate`
//! feature), so it produces the same markers in the same order. It checks that its HTML
//! matches the server's (`RUSTY-H001` on a mismatch), then attaches event listeners and
//! effects to the marked nodes.

use std::cell::RefCell;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::reactive::{self, Memo, Signal};
use crate::view::{escape_into, AttrValue, IntoView, View};

/// URL prefix the island assets are served under (from `.rusty/islands/`).
pub const ISLANDS_URL_PREFIX: &str = "/_rusty/islands/";

/// The browser assets for islands: the wasm-bindgen JavaScript glue and the WASM module.
///
/// `rusty dev` and `rusty build` write them, with content hashes in their names, to
/// `.rusty/islands/` (see `manifest.json` there), and the generated `app()` registers their
/// URLs. Any server serves them as static files under [`ISLANDS_URL_PREFIX`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct IslandAssets {
    /// URL of the JavaScript glue: `/_rusty/islands/rusty_islands-<hash>.js`.
    pub js: &'static str,
    /// URL of the WASM module: `/_rusty/islands/rusty_islands-<hash>.wasm`.
    pub wasm: &'static str,
}

/// The loader added before `</body>` on pages that contain an island (and only those).
///
/// It downloads the WASM when the first island scrolls into view, then hydrates each
/// island as it becomes visible. `<rusty-island>` is `display: contents` (it has no box),
/// so the observer watches the island's child elements. It sets
/// `window.__rustyIslands.scan()`, which client navigation calls after swapping in new
/// HTML so the islands in it hydrate too.
pub(crate) fn loader_script(assets: &IslandAssets) -> String {
    let js = serde_json::to_string(assets.js).unwrap_or_default();
    let wasm = serde_json::to_string(assets.wasm).unwrap_or_default();
    format!(
        "<script type=\"module\" data-rusty-islands>\
let w;const load=()=>w??=import({js}).then(m=>m.default({{module_or_path:{wasm}}})).catch(e=>{{w=null;throw e}});let n=0;\
const go=el=>{{if(el.dataset.rid)return;const id=n++;el.dataset.rid=id;load().then(x=>{{const f=x[\"__rusty_island_\"+el.dataset.island];\
if(f)f(id);else console.error(\"[RUSTY-H003] island <\"+el.dataset.island+\"> is not in \"+{js}+\": is it in src/islands.rs, and did the islands build finish?\")}},e=>console.error(\"[RUSTY-H003] cannot load the islands WASM:\",e))}};\
const io=\"IntersectionObserver\"in window?new IntersectionObserver(es=>{{for(const e of es)if(e.isIntersecting){{const el=e.target.closest(\"rusty-island\");for(const c of el.children)io.unobserve(c);go(el)}}}},{{rootMargin:\"200px\"}}):null;\
const scan=()=>{{for(const el of document.querySelectorAll(\"rusty-island:not([data-rid])\")){{if(el.parentElement.closest(\"rusty-island\"))continue;if(!io||!el.children.length)go(el);else for(const c of el.children)io.observe(c)}}}};\
window.__rustyIslands={{scan}};scan()\
</script>"
    )
}

// ---------------------------------------------------------------- events

/// A DOM event passed to `on:event` handlers in `view!`.
///
/// Handlers only run in the browser; on the server they are never called.
pub struct Event {
    #[cfg(feature = "hydrate")]
    inner: web_sys::Event,
    #[cfg(not(feature = "hydrate"))]
    _private: (),
}

impl Event {
    /// Calls `preventDefault()` (for example on a form's `submit`).
    pub fn prevent_default(&self) {
        #[cfg(feature = "hydrate")]
        self.inner.prevent_default();
    }

    /// Calls `stopPropagation()`.
    pub fn stop_propagation(&self) {
        #[cfg(feature = "hydrate")]
        self.inner.stop_propagation();
    }

    /// `event.target.value` (inputs, selects, textareas), or `""`.
    pub fn value(&self) -> String {
        self.target_prop("value")
            .and_then(|v| v.as_string())
            .unwrap_or_default()
    }

    /// `event.target.checked` (checkboxes), or `false`.
    pub fn checked(&self) -> bool {
        self.target_prop("checked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    /// `event.key` for keyboard events, or `""`.
    pub fn key(&self) -> String {
        #[cfg(feature = "hydrate")]
        {
            js_sys::Reflect::get(&self.inner, &"key".into())
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default()
        }
        #[cfg(not(feature = "hydrate"))]
        String::new()
    }

    /// The underlying `web_sys::Event` (browser builds only).
    #[cfg(feature = "hydrate")]
    pub fn as_web_sys(&self) -> &web_sys::Event {
        &self.inner
    }

    #[cfg(feature = "hydrate")]
    fn target_prop(&self, name: &str) -> Option<wasm_bindgen::JsValue> {
        let target = self.inner.target()?;
        js_sys::Reflect::get(&target, &name.into()).ok()
    }

    #[cfg(not(feature = "hydrate"))]
    fn target_prop(&self, _name: &str) -> Option<NoJs> {
        None
    }
}

#[cfg(not(feature = "hydrate"))]
struct NoJs;
#[cfg(not(feature = "hydrate"))]
impl NoJs {
    fn as_string(&self) -> Option<String> {
        None
    }
    fn as_bool(&self) -> Option<bool> {
        None
    }
}

// ---------------------------------------------------------------- hydration context

#[cfg(feature = "hydrate")]
type Render<T> = std::rc::Rc<dyn Fn() -> T>;

#[cfg(feature = "hydrate")]
enum Binding {
    Listener {
        id: u32,
        event: &'static str,
        handler: Box<dyn FnMut(Event)>,
    },
    Text {
        id: u32,
        render: Render<String>,
        /// Bindings rendered inside this child: owned by its effect, so a re-render drops them.
        children: Vec<Binding>,
    },
    Attr {
        id: u32,
        name: String,
        render: Render<Option<String>>,
    },
    /// An `effect()` created while rendering: runs once the DOM is bound.
    Effect(Box<dyn FnMut()>),
}

/// Set while an island renders: numbers the markers (and, in the browser, collects bindings).
#[derive(Default)]
struct Ctx {
    next: u32,
    #[cfg(feature = "hydrate")]
    bindings: Vec<Binding>,
}

thread_local! {
    static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
}

fn in_island() -> bool {
    CTX.with(|c| c.borrow().is_some())
}

/// Runs `f` with a fresh context, restoring the previous one afterwards (even if `f` panics).
fn with_ctx<R>(f: impl FnOnce() -> R) -> (R, Ctx) {
    struct Restore(Option<Option<Ctx>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(prev) = self.0.take() {
                CTX.with(|c| c.replace(prev));
            }
        }
    }
    let mut guard = Restore(Some(CTX.with(|c| c.replace(Some(Ctx::default())))));
    let out = f();
    let prev = guard.0.take().unwrap_or_default();
    let ctx = CTX.with(|c| c.replace(prev)).unwrap_or_default();
    (out, ctx)
}

/// The next marker id, or `None` outside an island.
fn next_marker() -> Option<u32> {
    CTX.with(|c| {
        c.borrow_mut().as_mut().map(|ctx| {
            let id = ctx.next;
            ctx.next += 1;
            id
        })
    })
}

#[cfg(feature = "hydrate")]
fn bind(binding: Binding) {
    CTX.with(|c| {
        if let Some(ctx) = c.borrow_mut().as_mut() {
            ctx.bindings.push(binding);
        }
    });
}

#[cfg(feature = "hydrate")]
fn bindings_len() -> usize {
    CTX.with(|c| c.borrow().as_ref().map_or(0, |ctx| ctx.bindings.len()))
}

#[cfg(feature = "hydrate")]
fn take_bindings(from: usize) -> Vec<Binding> {
    CTX.with(|c| {
        c.borrow_mut()
            .as_mut()
            .map(|ctx| ctx.bindings.split_off(from.min(ctx.bindings.len())))
            .unwrap_or_default()
    })
}

/// In the browser, an `effect()` created while an island renders waits until the DOM is
/// bound (so it cannot change the HTML being hydrated). Returns it back otherwise.
#[cfg(feature = "hydrate")]
pub(crate) fn defer_effect(f: Box<dyn FnMut()>) -> Option<Box<dyn FnMut()>> {
    CTX.with(|c| match c.borrow_mut().as_mut() {
        Some(ctx) => {
            ctx.bindings.push(Binding::Effect(f));
            None
        }
        None => Some(f),
    })
}

/// Gives the element being written a `data-rh` marker (once). `None` outside an island.
#[doc(hidden)]
pub fn el_marker(buf: &mut String, slot: &mut Option<u32>) -> Option<u32> {
    if slot.is_none() {
        let id = next_marker()?;
        buf.push_str(" data-rh=\"");
        buf.push_str(&id.to_string());
        buf.push('"');
        *slot = Some(id);
    }
    *slot
}

/// `on:event={handler}` in `view!`. Writes the element's marker inside an island; the
/// handler is attached in the browser and dropped on the server.
#[doc(hidden)]
pub fn on<F: FnMut(Event) + 'static>(
    buf: &mut String,
    slot: &mut Option<u32>,
    event: &'static str,
    handler: F,
) {
    let Some(_id) = el_marker(buf, slot) else {
        return;
    };
    #[cfg(feature = "hydrate")]
    bind(Binding::Listener {
        id: _id,
        event,
        handler: Box::new(handler),
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = (event, handler);
}

/// `name={value}` in `view!`, where the value may be reactive.
#[doc(hidden)]
pub fn attr_el<V: AttrValue>(buf: &mut String, slot: &mut Option<u32>, name: &str, value: V) {
    value.write_attr_el(name, buf, slot);
}

/// The attribute value `value` renders, unescaped: `None` when it renders nothing.
#[cfg(feature = "hydrate")]
fn attr_raw<V: AttrValue>(value: V) -> Option<String> {
    let mut buf = String::new();
    value.write_attr(" a", &mut buf);
    if buf.is_empty() {
        return None;
    }
    // A bare boolean attribute (`disabled={move || true}`).
    if buf == " a" {
        return Some(String::new());
    }
    let v = buf.strip_prefix(" a=\"")?.strip_suffix('"');
    Some(v.map(unescape).unwrap_or_default())
}

#[cfg(feature = "hydrate")]
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn reactive_child<T: IntoView>(f: impl Fn() -> T + 'static, buf: &mut String) {
    let Some(id) = next_marker() else {
        f().render_to(buf);
        return;
    };
    buf.push_str("<!--rh:");
    buf.push_str(&id.to_string());
    buf.push_str("-->");
    #[cfg(feature = "hydrate")]
    let start = bindings_len();
    f().render_to(buf);
    buf.push_str("<!--/rh-->");
    #[cfg(feature = "hydrate")]
    {
        let children = take_bindings(start);
        bind(Binding::Text {
            id,
            render: std::rc::Rc::new(move || f().into_view().into_string()),
            children,
        });
    }
}

fn reactive_attr<V: AttrValue>(
    f: impl Fn() -> V + 'static,
    name: &str,
    buf: &mut String,
    slot: &mut Option<u32>,
) {
    let Some(_id) = el_marker(buf, slot) else {
        f().write_attr(name, buf);
        return;
    };
    f().write_attr(name, buf);
    #[cfg(feature = "hydrate")]
    bind(Binding::Attr {
        id: _id,
        name: name.trim_start().to_string(),
        render: std::rc::Rc::new(move || attr_raw(f())),
    });
}

/// `{move || …}` in `view!`: inside an island, the text updates when the signals it reads change.
impl<F, T> IntoView for F
where
    F: Fn() -> T + 'static,
    T: IntoView,
{
    fn render_to(self, buf: &mut String) {
        reactive_child(self, buf);
    }
}

/// `{count}` in `view!`: same as `{move || count.get()}`.
impl<T: IntoView + Clone + 'static> IntoView for Signal<T> {
    fn render_to(self, buf: &mut String) {
        reactive_child(move || self.get(), buf);
    }
}

impl<T: IntoView + Clone + 'static> IntoView for Memo<T> {
    fn render_to(self, buf: &mut String) {
        reactive_child(move || self.get(), buf);
    }
}

/// `class={move || …}`: inside an island, the attribute updates when the signals it reads change.
impl<F, V> AttrValue for F
where
    F: Fn() -> V + 'static,
    V: AttrValue,
{
    fn write_attr(self, name: &str, buf: &mut String) {
        self().write_attr(name, buf);
    }
    fn write_attr_el(self, name: &str, buf: &mut String, slot: &mut Option<u32>) {
        reactive_attr(self, name, buf, slot);
    }
}

impl<T: AttrValue + Clone + 'static> AttrValue for Signal<T> {
    fn write_attr(self, name: &str, buf: &mut String) {
        self.get().write_attr(name, buf);
    }
    fn write_attr_el(self, name: &str, buf: &mut String, slot: &mut Option<u32>) {
        reactive_attr(move || self.get(), name, buf, slot);
    }
}

impl<T: AttrValue + Clone + 'static> AttrValue for Memo<T> {
    fn write_attr(self, name: &str, buf: &mut String) {
        self.get().write_attr(name, buf);
    }
    fn write_attr_el(self, name: &str, buf: &mut String, slot: &mut Option<u32>) {
        reactive_attr(move || self.get(), name, buf, slot);
    }
}

// ---------------------------------------------------------------- islands

/// Implemented by `#[island]` components. Not implemented by hand.
#[doc(hidden)]
pub trait Island: Serialize + DeserializeOwned + 'static {
    /// The component's name: `Counter`.
    const NAME: &'static str;
    /// Renders the component body (without the `<rusty-island>` wrapper).
    fn render_body(self) -> View;
}

/// Renders an island with its wrapper and serialized props.
#[doc(hidden)]
pub fn render_island<I: Island>(props: I) -> View {
    // An island inside an island is part of its parent: the parent hydrates it.
    if in_island() {
        return props.render_body();
    }
    let json = serde_json::to_string(&props).unwrap_or_else(|e| {
        panic!(
            "[RUSTY-E058] the props of island <{}> do not serialize to JSON: {e}",
            I::NAME
        )
    });
    struct Dispose(reactive::NodeId);
    impl Drop for Dispose {
        fn drop(&mut self) {
            reactive::dispose(self.0);
        }
    }
    let root = Dispose(reactive::create_root());
    let (view, _ctx) = reactive::with_owner(root.0, || with_ctx(|| props.render_body()));
    drop(root);

    let mut buf = String::with_capacity(view.as_str().len() + json.len() + 96);
    buf.push_str("<rusty-island data-island=\"");
    escape_into(I::NAME, &mut buf);
    buf.push_str("\" data-props=\"");
    escape_into(&json, &mut buf);
    buf.push_str("\" style=\"display:contents\">");
    buf.push_str(view.as_str());
    buf.push_str("</rusty-island>");
    View::from_trusted_html(buf)
}

#[cfg(feature = "hydrate")]
pub use client::hydrate_island;

#[cfg(feature = "hydrate")]
mod client {
    use std::collections::HashMap;
    use std::rc::Rc;

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{Document, Element, HtmlTemplateElement, Node};

    use super::{with_ctx, Binding, Event, Island};
    use crate::reactive::{self, on_cleanup, render_effect};

    const ELEMENT_NODE: u16 = 1;
    const COMMENT_NODE: u16 = 8;

    fn console_error(msg: &str) {
        web_sys::console::error_1(&JsValue::from_str(msg));
    }

    fn document() -> Document {
        web_sys::window()
            .and_then(|w| w.document())
            .expect("rusty: islands run in a browser document")
    }

    fn install_panic_hook() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            std::panic::set_hook(Box::new(|info| {
                console_error(&format!("[RUSTY-H005] an island panicked: {info}"));
            }));
        });
    }

    fn parse(html: &str) -> Node {
        let template: HtmlTemplateElement = document()
            .create_element("template")
            .expect("create <template>")
            .unchecked_into();
        template.set_inner_html(html);
        template.content().into()
    }

    fn truncate(s: &str) -> String {
        const MAX: usize = 400;
        if s.len() <= MAX {
            return s.to_string();
        }
        let mut end = MAX;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }

    fn describe(node: &Node) -> String {
        match node.node_type() {
            ELEMENT_NODE => format!("<{}>", node.node_name().to_lowercase()),
            COMMENT_NODE => format!("<!--{}-->", node.node_value().unwrap_or_default()),
            _ => format!("text {:?}", node.text_content().unwrap_or_default()),
        }
    }

    /// Where the server's nodes (`a`) and the browser's (`b`) first differ.
    fn first_difference(a: &Node, b: &Node, path: &str) -> Option<String> {
        let (ac, bc) = (a.child_nodes(), b.child_nodes());
        for i in 0..ac.length().max(bc.length()) {
            match (ac.item(i), bc.item(i)) {
                (Some(x), Some(y)) if x.is_equal_node(Some(&y)) => continue,
                (Some(x), Some(y)) => {
                    let here = format!("{path} > {}", describe(&x));
                    if x.node_type() == ELEMENT_NODE
                        && x.node_name() == y.node_name()
                        && attrs(&x) == attrs(&y)
                    {
                        if let Some(deeper) = first_difference(&x, &y, &here) {
                            return Some(deeper);
                        }
                    }
                    return Some(format!(
                        "at {here}: the server sent {}, the browser rendered {}",
                        describe(&x),
                        describe(&y)
                    ));
                }
                (Some(x), None) => {
                    return Some(format!(
                        "at {path}: the server sent an extra {}",
                        describe(&x)
                    ))
                }
                (None, Some(y)) => {
                    return Some(format!(
                        "at {path}: the browser rendered an extra {}",
                        describe(&y)
                    ))
                }
                (None, None) => break,
            }
        }
        None
    }

    fn attrs(node: &Node) -> Vec<(String, String)> {
        let Some(el) = node.dyn_ref::<Element>() else {
            return Vec::new();
        };
        let mut out: Vec<(String, String)> = el
            .get_attribute_names()
            .iter()
            .filter_map(|n| n.as_string())
            .map(|n| {
                let v = el.get_attribute(&n).unwrap_or_default();
                (n, v)
            })
            .collect();
        out.sort();
        out
    }

    /// Hydrates the `<rusty-island data-rid="{rid}">` element. Called by the loader through
    /// the `__rusty_island_<Name>` export that `#[island]` generates.
    pub fn hydrate_island<I: Island>(rid: u32) {
        install_panic_hook();
        let selector = format!("rusty-island[data-rid=\"{rid}\"]");
        let Some(el) = document().query_selector(&selector).ok().flatten() else {
            console_error(&format!(
                "[RUSTY-H003] island <{}>: no element matches {selector}",
                I::NAME
            ));
            return;
        };
        let props = el.get_attribute("data-props").unwrap_or_default();
        let props: I = match serde_json::from_str(&props) {
            Ok(p) => p,
            Err(e) => {
                console_error(&format!(
                    "[RUSTY-H002] island <{}>: its props do not deserialize ({e}); it stays static HTML",
                    I::NAME
                ));
                return;
            }
        };
        // An island lives until client navigation removes it: the runtime then calls
        // `el.__rustyDispose()`, which disposes its effects and listeners.
        let root = reactive::create_root();
        let dispose = Closure::once_into_js(move || reactive::dispose(root));
        let _ = js_sys::Reflect::set(&el, &"__rustyDispose".into(), &dispose);
        reactive::with_owner(root, || {
            let (view, ctx) = with_ctx(|| props.render_body());
            let html = view.into_string();
            let fresh = parse(&html);
            let el_node: &Node = el.as_ref();
            if let Some(diff) = first_difference(el_node, &fresh, I::NAME) {
                console_error(&format!(
                    "[RUSTY-H001] hydration mismatch in island <{name}> {diff}.\n\
                     The server and the browser rendered different HTML, so the browser re-rendered the island.\n\
                     Render the same markup on both sides: no randomness, clocks or browser-only state while \
                     rendering (use effect() for those), and props that survive a JSON round trip.\n\
                     server:  {server}\nbrowser: {browser}",
                    name = I::NAME,
                    server = truncate(&el.inner_html()),
                    browser = truncate(&html),
                ));
                let _ = el.set_attribute("data-rusty-mismatch", "");
                el.replace_children_with_node_1(&fresh);
            }
            apply(el_node, ctx.bindings, I::NAME);
        });
        let _ = el.set_attribute("data-hydrated", "");
    }

    /// Marked nodes under a scope, by marker id.
    #[derive(Default)]
    struct Marked {
        elements: HashMap<u32, Element>,
        comments: HashMap<u32, Node>,
    }

    /// Finds the marked nodes under `scope` and attaches `bindings` to them.
    fn apply(scope: &Node, bindings: Vec<Binding>, island: &'static str) {
        if bindings.is_empty() {
            return;
        }
        let mut marked = Marked::default();
        collect(scope, &mut marked.elements, &mut marked.comments);
        attach(&Rc::new(marked), bindings, island);
    }

    fn attach(marked: &Rc<Marked>, bindings: Vec<Binding>, island: &'static str) {
        let missing = |id: u32| {
            console_error(&format!(
                "[RUSTY-H001] hydration mismatch in island <{island}>: marker {id} is missing from the HTML"
            ));
        };
        let mut effects = Vec::new();
        for binding in bindings {
            match binding {
                Binding::Listener { id, event, handler } => {
                    let Some(el) = marked.elements.get(&id).cloned() else {
                        missing(id);
                        continue;
                    };
                    listen(el, event, handler);
                }
                Binding::Attr { id, name, render } => {
                    let Some(el) = marked.elements.get(&id).cloned() else {
                        missing(id);
                        continue;
                    };
                    let mut first = true;
                    render_effect(move || {
                        let value = render();
                        if std::mem::take(&mut first) {
                            return;
                        }
                        set_attr(&el, &name, value);
                    });
                }
                Binding::Text {
                    id,
                    render,
                    children,
                } => {
                    let Some(start) = marked.comments.get(&id).cloned() else {
                        missing(id);
                        continue;
                    };
                    let mut first = Some((marked.clone(), children));
                    render_effect(move || {
                        if let Some((marked, children)) = first.take() {
                            // Subscribe to what the child reads (the server HTML is already
                            // right), then bind what the server rendered inside it. Those
                            // bindings belong to this effect, so the next re-render drops them.
                            let _ = with_ctx(|| render());
                            attach(&marked, children, island);
                            return;
                        }
                        let (html, ctx) = with_ctx(|| render());
                        let fresh = parse(&html);
                        let mut new = Marked::default();
                        collect(&fresh, &mut new.elements, &mut new.comments);
                        replace_region(&start, &fresh);
                        attach(&Rc::new(new), ctx.bindings, island);
                    });
                }
                Binding::Effect(f) => effects.push(f),
            }
        }
        // Effects last: what they change must reach DOM bindings that are already attached.
        for f in effects {
            render_effect(f);
        }
    }

    fn collect(
        node: &Node,
        elements: &mut HashMap<u32, Element>,
        comments: &mut HashMap<u32, Node>,
    ) {
        let children = node.child_nodes();
        for i in 0..children.length() {
            let Some(child) = children.item(i) else {
                continue;
            };
            match child.node_type() {
                ELEMENT_NODE => {
                    let el: &Element = child.unchecked_ref();
                    if let Some(id) = el.get_attribute("data-rh").and_then(|v| v.parse().ok()) {
                        elements.insert(id, el.clone());
                    }
                    // A nested island hydrates by itself.
                    if el.tag_name() != "RUSTY-ISLAND" {
                        collect(&child, elements, comments);
                    }
                }
                COMMENT_NODE => {
                    let data = child.node_value().unwrap_or_default();
                    if let Some(id) = data.strip_prefix("rh:").and_then(|v| v.parse().ok()) {
                        comments.insert(id, child);
                    }
                }
                _ => {}
            }
        }
    }

    fn listen(el: Element, event: &'static str, mut handler: Box<dyn FnMut(Event)>) {
        let closure: Closure<dyn FnMut(web_sys::Event)> =
            Closure::new(move |e: web_sys::Event| handler(Event { inner: e }));
        if el
            .add_event_listener_with_callback(event, closure.as_ref().unchecked_ref())
            .is_err()
        {
            return;
        }
        on_cleanup(move || {
            let _ = el.remove_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
            drop(closure);
        });
    }

    fn set_attr(el: &Element, name: &str, value: Option<String>) {
        match &value {
            Some(v) => {
                let _ = el.set_attribute(name, v);
            }
            None => {
                let _ = el.remove_attribute(name);
            }
        }
        // Attributes only set the initial state of form controls; set the live property too.
        match name {
            "value" => {
                let _ =
                    js_sys::Reflect::set(el, &"value".into(), &value.unwrap_or_default().into());
            }
            "checked" | "selected" | "disabled" => {
                let _ = js_sys::Reflect::set(el, &name.into(), &value.is_some().into());
            }
            _ => {}
        }
    }

    /// Replaces the nodes between `start` (`<!--rh:N-->`) and its `<!--/rh-->` with `fresh`.
    fn replace_region(start: &Node, fresh: &Node) {
        let Some(parent) = start.parent_node() else {
            return;
        };
        let mut depth = 0u32;
        let mut next = start.next_sibling();
        while let Some(node) = next {
            next = node.next_sibling();
            if node.node_type() == COMMENT_NODE {
                let data = node.node_value().unwrap_or_default();
                if data == "/rh" {
                    if depth == 0 {
                        let _ = parent.insert_before(fresh, Some(&node));
                        return;
                    }
                    depth -= 1;
                } else if data.starts_with("rh:") {
                    depth += 1;
                }
            }
            let _ = parent.remove_child(&node);
        }
        let _ = parent.append_child(fresh);
    }
}

/// Generates the `__rusty_island_<Name>` WASM export the loader calls (browser builds only).
#[cfg(feature = "hydrate")]
#[doc(hidden)]
#[macro_export]
macro_rules! __island_export {
    ($name:ident, $export:literal) => {
        const _: () = {
            #[unsafe(export_name = $export)]
            extern "C" fn __rusty_hydrate(rid: u32) {
                $crate::__private::hydrate_island::<$name>(rid)
            }
        };
    };
}

/// Generates the `__rusty_island_<Name>` WASM export the loader calls (browser builds only).
#[cfg(not(feature = "hydrate"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __island_export {
    ($name:ident, $export:literal) => {};
}
