//! Islands: components that render on the server and hydrate in the browser from WASM.
//!
//! An `#[island]` component renders to
//!
//! ```html
//! <rusty-island data-island="Counter" data-props="{&quot;start&quot;:0}" style="display:contents">…</rusty-island>
//! ```
//!
//! Inside an island, components work like React components (see `fiber.rs`): the function
//! re-runs when its state changes, and the browser patches the DOM to match (see
//! `reconcile.rs`). The HTML carries internal markers, the same on both sides:
//!
//! * `data-rh="N.M"` on an element with an `on:event` handler (fiber N, element M),
//! * `<!--rc:N-->…<!--/rc:N-->` around a `#[component]` rendered inside the island,
//! * `data-rk="…"` on an element with `key=`.
//!
//! The browser runs the same component code (compiled to `wasm32` with the `hydrate`
//! feature). Its first render must produce the server's HTML (`RUSTY-H001` otherwise): the
//! existing nodes are then adopted as they are, and one delegated listener per event type
//! on the `<rusty-island>` calls the handlers of the latest render.

use std::fmt::Display;
use std::rc::Rc;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::fiber;
use crate::reactive::{Memo, Signal};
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
    value: String,
    #[cfg(not(feature = "hydrate"))]
    checked: bool,
    #[cfg(not(feature = "hydrate"))]
    key: String,
}

impl Event {
    /// Calls `preventDefault()` (for example on a form's `submit`).
    pub fn prevent_default(&self) {
        #[cfg(feature = "hydrate")]
        self.inner.prevent_default();
    }

    /// Calls `stopPropagation()`: handlers on enclosing elements do not run.
    pub fn stop_propagation(&self) {
        #[cfg(feature = "hydrate")]
        self.inner.stop_propagation();
    }

    /// `event.target.value` (inputs, selects, textareas), or `""`.
    pub fn value(&self) -> String {
        #[cfg(feature = "hydrate")]
        {
            self.target_prop("value")
                .and_then(|v| v.as_string())
                .unwrap_or_default()
        }
        #[cfg(not(feature = "hydrate"))]
        self.value.clone()
    }

    /// `event.target.checked` (checkboxes), or `false`.
    pub fn checked(&self) -> bool {
        #[cfg(feature = "hydrate")]
        {
            self.target_prop("checked")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        }
        #[cfg(not(feature = "hydrate"))]
        self.checked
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
        self.key.clone()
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
}

/// Logs `message`: to the browser console in an island, to stderr on the server.
/// Handy in effects and handlers, where `src/islands.rs` cannot use other crates.
pub fn log(message: &str) {
    #[cfg(feature = "hydrate")]
    web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(message));
    #[cfg(not(feature = "hydrate"))]
    eprintln!("{message}");
}

// ---------------------------------------------------------------- markers

/// Gives the element being written a `data-rh` marker (once). `None` outside an island.
#[doc(hidden)]
pub fn el_marker(buf: &mut String, slot: &mut Option<String>) -> Option<String> {
    if slot.is_none() {
        let id = fiber::next_marker()?;
        buf.push_str(" data-rh=\"");
        buf.push_str(&id);
        buf.push('"');
        *slot = Some(id);
    }
    slot.clone()
}

/// `on:event={handler}` in `view!`. Writes the element's marker inside an island; the
/// handler is kept in the browser and dropped on the server.
#[doc(hidden)]
pub fn on<F: FnMut(Event) + 'static>(
    buf: &mut String,
    slot: &mut Option<String>,
    event: &'static str,
    handler: F,
) {
    if let Some(marker) = el_marker(buf, slot) {
        fiber::add_handler(&marker, event, handler);
    }
}

/// `name={value}` in `view!`.
#[doc(hidden)]
pub fn attr_el<V: AttrValue>(buf: &mut String, _slot: &mut Option<String>, name: &str, value: V) {
    value.write_attr(name, buf);
}

/// `key={value}` on an element in `view!`: `data-rk` inside an island, nothing outside.
#[doc(hidden)]
pub fn key_attr<K: Display>(buf: &mut String, key: K) {
    if fiber::in_render() {
        buf.push_str(" data-rk=\"");
        escape_into(&key.to_string(), buf);
        buf.push('"');
    }
}

/// `<Comp key={value} ..>` in `view!`: the key identifies the component's state among its
/// siblings (inside an island).
#[doc(hidden)]
pub fn render_keyed<C: crate::Component, K: Display>(key: K, component: C) -> View {
    if !fiber::in_render() {
        return component.render();
    }
    fiber::set_pending_key(Some(key.to_string()));
    let view = component.render();
    fiber::set_pending_key(None);
    view
}

/// A `for` loop in `view!` whose items have no `key=`: warns once per loop in the browser
/// console when it renders inside an island (`RUSTY-V021`).
#[doc(hidden)]
#[inline]
pub fn unkeyed_list(site: &'static str) {
    #[cfg(feature = "hydrate")]
    if fiber::in_render() {
        thread_local! {
            static WARNED: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let first = WARNED.with(|w| {
            let mut w = w.borrow_mut();
            let first = !w.contains(&site);
            if first {
                w.push(site);
            }
            first
        });
        if first {
            web_sys::console::warn_1(&wasm_bindgen::JsValue::from_str(&format!(
                "[RUSTY-V021] the `for` loop at {site} renders items without `key=` inside an island: \
                 they are matched by position, so adding, removing or reordering them can move DOM \
                 state (focus, typed text) and component state between rows. Add a stable key: \
                 `<li key={{item.id}}>`"
            )));
        }
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = site;
}

/// `{move || …}` in `view!`: renders the closure's value. Inside an island, the signals it
/// reads subscribe the component, which re-renders when they change.
impl<F, T> IntoView for F
where
    F: Fn() -> T + 'static,
    T: IntoView,
{
    fn render_to(self, buf: &mut String) {
        self().render_to(buf);
    }
}

/// `{count}` in `view!`: same as `{count.get()}`.
impl<T: IntoView + Clone + 'static> IntoView for Signal<T> {
    fn render_to(self, buf: &mut String) {
        self.get().render_to(buf);
    }
}

impl<T: IntoView + Clone + 'static> IntoView for Memo<T> {
    fn render_to(self, buf: &mut String) {
        self.get().render_to(buf);
    }
}

/// `class={move || …}`: renders the closure's value.
impl<F, V> AttrValue for F
where
    F: Fn() -> V + 'static,
    V: AttrValue,
{
    fn write_attr(self, name: &str, buf: &mut String) {
        self().write_attr(name, buf);
    }
}

impl<T: AttrValue + Clone + 'static> AttrValue for Signal<T> {
    fn write_attr(self, name: &str, buf: &mut String) {
        self.get().write_attr(name, buf);
    }
}

impl<T: AttrValue + Clone + 'static> AttrValue for Memo<T> {
    fn write_attr(self, name: &str, buf: &mut String) {
        self.get().write_attr(name, buf);
    }
}

// ---------------------------------------------------------------- components

/// Whether a component renders inside an island (where it gets state and re-renders).
#[doc(hidden)]
#[inline]
pub fn in_island() -> bool {
    fiber::in_render()
}

/// A `#[component]` prop, probed for `Clone` (autoref specialization): when every prop
/// clones, the component keeps a re-render thunk and re-renders on its own.
#[doc(hidden)]
pub struct Probe<'a, T>(pub &'a T);

/// A prop that clones.
#[doc(hidden)]
pub trait ProbeClone {
    type Out;
    fn __rusty_clone(&self) -> Option<Self::Out>;
}

impl<T: Clone + 'static> ProbeClone for Probe<'_, T> {
    type Out = T;
    fn __rusty_clone(&self) -> Option<T> {
        Some(self.0.clone())
    }
}

/// Any other prop: a state change re-renders the nearest ancestor that can.
#[doc(hidden)]
pub trait ProbeNone {
    type Out;
    fn __rusty_clone(&self) -> Option<Self::Out> {
        None
    }
}

impl<T> ProbeNone for &Probe<'_, T> {
    type Out = T;
}

/// Renders a `#[component]` inside an island: its own fiber (state, hooks, re-renders).
#[doc(hidden)]
pub fn render_component<P>(
    name: &'static str,
    props: P,
    body: fn(P) -> View,
    rerender: Option<Rc<dyn Fn() -> View>>,
) -> View {
    fiber::render_child(
        std::any::type_name::<P>(),
        name,
        move || body(props),
        rerender,
    )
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
    // An island inside an island is a component of its parent: the parent hydrates it.
    if fiber::in_render() {
        let rerender = serde_json::to_string(&props)
            .ok()
            .map(|json| Rc::new(move || props_render::<I>(&json)) as Rc<dyn Fn() -> View>);
        return fiber::render_child(
            std::any::type_name::<I>(),
            I::NAME,
            move || props.render_body(),
            rerender,
        );
    }
    let json = serde_json::to_string(&props).unwrap_or_else(|e| {
        panic!(
            "[RUSTY-E058] the props of island <{}> do not serialize to JSON: {e}",
            I::NAME
        )
    });
    // The server renders once: no host, so effects are not queued and handlers dropped.
    struct Dispose(fiber::RootId);
    impl Drop for Dispose {
        fn drop(&mut self) {
            fiber::dispose_root(self.0);
        }
    }
    let root = Dispose(fiber::create_root(I::NAME, None, None));
    let html = fiber::render_root(root.0, move || props.render_body());
    drop(root);

    let mut buf = String::with_capacity(html.len() + json.len() + 96);
    buf.push_str("<rusty-island data-island=\"");
    escape_into(I::NAME, &mut buf);
    buf.push_str("\" data-props=\"");
    escape_into(&json, &mut buf);
    buf.push_str("\" style=\"display:contents\">");
    buf.push_str(&html);
    buf.push_str("</rusty-island>");
    View::from_trusted_html(buf)
}

/// Re-renders an island from its JSON props (the root's re-render thunk).
fn props_render<I: Island>(json: &str) -> View {
    serde_json::from_str::<I>(json)
        .map(I::render_body)
        .unwrap_or_default()
}

/// Replaces the region `<!--rc:N-->…<!--/rc:N-->` of `html` with `inner`.
#[cfg_attr(feature = "hydrate", allow(dead_code))]
fn splice_region(html: &mut String, id: u32, inner: &str) {
    let open = format!("<!--rc:{id}-->");
    let close = format!("<!--/rc:{id}-->");
    if let Some(start) = html.find(&open) {
        let from = start + open.len();
        if let Some(len) = html[from..].find(&close) {
            html.replace_range(from..from + len, inner);
        }
    }
}

/// Renders an island in a native test, the way the browser does: state changes re-render,
/// effects run, handlers can be fired. Used by Rusty's own tests.
#[cfg(not(feature = "hydrate"))]
#[doc(hidden)]
pub struct TestIsland {
    root: fiber::RootId,
    html: Rc<std::cell::RefCell<String>>,
}

#[cfg(not(feature = "hydrate"))]
struct StringHost(Rc<std::cell::RefCell<String>>);

#[cfg(not(feature = "hydrate"))]
impl fiber::Host for StringHost {
    fn commit(&self, fiber: Option<u32>, html: &str) {
        let mut out = self.0.borrow_mut();
        match fiber {
            None => *out = html.to_string(),
            Some(id) => splice_region(&mut out, id, html),
        }
    }
}

#[cfg(not(feature = "hydrate"))]
impl TestIsland {
    /// Renders `props` (first render, then the mount effects).
    pub fn new<I: Island>(props: I) -> Self {
        let json = serde_json::to_string(&props).expect("island props serialize");
        let html = Rc::new(std::cell::RefCell::new(String::new()));
        let host: Rc<dyn fiber::Host> = Rc::new(StringHost(html.clone()));
        let rerender: Rc<dyn Fn() -> View> = Rc::new(move || props_render::<I>(&json));
        let root = fiber::create_root(I::NAME, Some(host), Some(rerender));
        let first = fiber::render_root(root, move || props.render_body());
        *html.borrow_mut() = first;
        fiber::flush();
        TestIsland { root, html }
    }

    /// The island's current HTML (without the `<rusty-island>` wrapper).
    pub fn html(&self) -> String {
        self.html.borrow().clone()
    }

    /// Calls the `event` handler of the element marked `data-rh="{marker}"`. Returns
    /// whether it had one. Updates are batched: call [`flush`](Self::flush) to render.
    pub fn fire(&self, marker: &str, event: &str) -> bool {
        self.fire_with(marker, event, "")
    }

    /// Like [`fire`](Self::fire), with `event.value()` returning `value`.
    pub fn fire_with(&self, marker: &str, event: &str, value: &str) -> bool {
        let ev = Event {
            value: value.to_string(),
            checked: false,
            key: String::new(),
        };
        fiber::dispatch(self.root, marker, event, ev)
    }

    /// Runs pending re-renders and effects (the browser does it in a microtask).
    pub fn flush(&self) {
        fiber::flush();
    }

    /// The coded errors islands logged on this thread since the last call.
    pub fn errors() -> Vec<String> {
        fiber::take_errors()
    }
}

#[cfg(not(feature = "hydrate"))]
impl Drop for TestIsland {
    fn drop(&mut self) {
        fiber::dispose_root(self.root);
    }
}

#[cfg(feature = "hydrate")]
pub use client::hydrate_island;

#[cfg(feature = "hydrate")]
mod client {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{Document, Element, HtmlTemplateElement, Node};

    use super::{props_render, Event, Island};
    use crate::fiber::{self, Host, RootId};
    use crate::reconcile::{self, Dom, Kind, HANDLER_ATTR};

    const ELEMENT_NODE: u16 = 1;
    const TEXT_NODE: u16 = 3;
    const COMMENT_NODE: u16 = 8;

    /// Events that do not bubble: listened to in the capture phase, delivered to the target only.
    const NON_BUBBLING: &[&str] = &[
        "focus",
        "blur",
        "mouseenter",
        "mouseleave",
        "pointerenter",
        "pointerleave",
        "load",
        "error",
        "scroll",
        "abort",
        "toggle",
        "invalid",
        "play",
        "pause",
        "ended",
        "loadeddata",
        "loadedmetadata",
        "canplay",
        "timeupdate",
        "volumechange",
        "close",
        "cancel",
        "playing",
        "seeking",
        "seeked",
        "progress",
        "loadstart",
        "durationchange",
        "ratechange",
        "waiting",
        "canplaythrough",
        "scrollend",
        "beforetoggle",
    ];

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
                        && WebDom.attrs(&x) == WebDom.attrs(&y)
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

    /// The live DOM, for `reconcile`.
    struct WebDom;

    impl Dom for WebDom {
        type Node = Node;

        fn kind(&self, node: &Node) -> Kind {
            match node.node_type() {
                ELEMENT_NODE => Kind::Element,
                TEXT_NODE => Kind::Text,
                COMMENT_NODE => Kind::Comment,
                _ => Kind::Other,
            }
        }
        fn tag(&self, node: &Node) -> String {
            node.dyn_ref::<Element>()
                .map(|e| e.local_name())
                .unwrap_or_default()
        }
        fn text(&self, node: &Node) -> String {
            node.node_value().unwrap_or_default()
        }
        fn set_text(&self, node: &Node, value: &str) {
            node.set_node_value(Some(value));
        }
        fn attr(&self, node: &Node, name: &str) -> Option<String> {
            node.dyn_ref::<Element>()?.get_attribute(name)
        }
        fn attrs(&self, node: &Node) -> Vec<(String, String)> {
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
        fn set_attr(&self, node: &Node, name: &str, value: &str) {
            if let Some(el) = node.dyn_ref::<Element>() {
                let _ = el.set_attribute(name, value);
            }
        }
        fn remove_attr(&self, node: &Node, name: &str) {
            if let Some(el) = node.dyn_ref::<Element>() {
                let _ = el.remove_attribute(name);
            }
        }
        fn children(&self, node: &Node) -> Vec<Node> {
            let list = node.child_nodes();
            (0..list.length()).filter_map(|i| list.item(i)).collect()
        }
        fn insert_before(&self, parent: &Node, node: &Node, before: Option<&Node>) {
            let _ = parent.insert_before(node, before);
        }
        fn remove(&self, parent: &Node, node: &Node) {
            let _ = parent.remove_child(node);
        }
        fn value(&self, node: &Node) -> Option<String> {
            js_sys::Reflect::get(node, &"value".into())
                .ok()
                .and_then(|v| v.as_string())
        }
        fn set_value(&self, node: &Node, value: &str) {
            let _ = js_sys::Reflect::set(node, &"value".into(), &value.into());
        }
        fn set_flag(&self, node: &Node, name: &str, on: bool) {
            let _ = js_sys::Reflect::set(node, &name.into(), &on.into());
        }
    }

    /// The focused element and its selection, kept across a patch: moving a node (a keyed
    /// reorder) blurs it in browsers, so focus and caret are put back afterwards.
    struct Focus {
        el: Element,
        selection: Option<(JsValue, JsValue, JsValue)>,
    }

    impl Focus {
        fn save(root: &Element) -> Option<Focus> {
            let el = document().active_element()?;
            if !root.contains(Some(&el)) {
                return None;
            }
            let get = |name: &str| js_sys::Reflect::get(&el, &name.into()).ok();
            let selection = match (get("selectionStart"), get("selectionEnd")) {
                (Some(s), Some(e)) if s.as_f64().is_some() => {
                    Some((s, e, get("selectionDirection").unwrap_or(JsValue::NULL)))
                }
                _ => None,
            };
            Some(Focus { el, selection })
        }

        fn restore(self) {
            if !self.el.is_connected() || document().active_element().as_ref() == Some(&self.el) {
                return;
            }
            let call = |name: &str, args: &js_sys::Array| {
                if let Ok(f) = js_sys::Reflect::get(&self.el, &name.into()) {
                    if let Ok(f) = f.dyn_into::<js_sys::Function>() {
                        let _ = js_sys::Reflect::apply(&f, &self.el, args);
                    }
                }
            };
            let options = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&options, &"preventScroll".into(), &true.into());
            call("focus", &js_sys::Array::of1(&options));
            if let Some((start, end, dir)) = self.selection {
                call("setSelectionRange", &js_sys::Array::of3(&start, &end, &dir));
            }
        }
    }

    /// An event type, whether it listens in the capture phase, and the listener.
    type Listener = (&'static str, bool, Closure<dyn Fn(web_sys::Event)>);

    /// An island on the page: patches its DOM and delegates its events.
    struct DomHost {
        el: Element,
        root: Cell<Option<RootId>>,
        listeners: RefCell<Vec<Listener>>,
    }

    impl DomHost {
        fn morph(&self, fresh: &Node, fiber: Option<u32>) {
            let focus = Focus::save(&self.el);
            match fiber {
                None => reconcile::morph_children(&WebDom, self.el.as_ref(), fresh),
                Some(id) => match region(self.el.as_ref(), id) {
                    Some((parent, live, end)) => reconcile::morph_siblings(
                        &WebDom,
                        &parent,
                        live,
                        Some(&end),
                        WebDom.children(fresh),
                    ),
                    None => console_error(&format!(
                        "[RUSTY-H001] island component {id}: its markers are missing from the page"
                    )),
                },
            }
            if let Some(focus) = focus {
                focus.restore();
            }
        }

        /// One listener per event type the handlers use, on the `<rusty-island>`.
        fn sync_listeners(&self) {
            let Some(root) = self.root.get() else {
                return;
            };
            for event in fiber::root_events(root) {
                if self.listeners.borrow().iter().any(|(e, _, _)| *e == event) {
                    continue;
                }
                let capture = NON_BUBBLING.contains(&event);
                let el = self.el.clone();
                // `Fn`, not `FnMut`: a handler may trigger the same event type synchronously
                // (`input.click()`), which re-enters this listener.
                let closure: Closure<dyn Fn(web_sys::Event)> =
                    Closure::new(move |e: web_sys::Event| deliver(root, &el, e));
                if self
                    .el
                    .add_event_listener_with_callback_and_bool(
                        event,
                        closure.as_ref().unchecked_ref(),
                        capture,
                    )
                    .is_ok()
                {
                    self.listeners.borrow_mut().push((event, capture, closure));
                }
            }
        }
    }

    impl Host for DomHost {
        fn commit(&self, fiber: Option<u32>, html: &str) {
            self.morph(&parse(html), fiber);
        }
        fn after_flush(&self) {
            self.sync_listeners();
        }
    }

    impl Drop for DomHost {
        fn drop(&mut self) {
            for (event, capture, closure) in self.listeners.take() {
                let _ = self.el.remove_event_listener_with_callback_and_bool(
                    event,
                    closure.as_ref().unchecked_ref(),
                    capture,
                );
            }
        }
    }

    /// Calls the handlers for `e` from its target up to the island (target only for events
    /// that do not bubble), stopping at `stopPropagation()`.
    fn deliver(root: RootId, island: &Element, e: web_sys::Event) {
        let event = e.type_();
        let bubbles = e.bubbles();
        let island: &Node = island.as_ref();
        let mut node = e.target().and_then(|t| t.dyn_into::<Node>().ok());
        while let Some(n) = node {
            if &n == island {
                break;
            }
            if let Some(marker) = n
                .dyn_ref::<Element>()
                .and_then(|el| el.get_attribute(HANDLER_ATTR))
            {
                fiber::dispatch(root, &marker, &event, Event { inner: e.clone() });
                if e.cancel_bubble() {
                    break;
                }
            }
            if !bubbles {
                break;
            }
            node = n.parent_node();
        }
    }

    /// The nodes of component `id` inside `scope`: (parent, nodes, end marker).
    fn region(scope: &Node, id: u32) -> Option<(Node, Vec<Node>, Node)> {
        let start = find_comment(scope, &format!("rc:{id}"))?;
        let parent = start.parent_node()?;
        let close = format!("/rc:{id}");
        let mut nodes = Vec::new();
        let mut next = start.next_sibling();
        while let Some(n) = next {
            if n.node_type() == COMMENT_NODE && n.node_value().as_deref() == Some(close.as_str()) {
                return Some((parent, nodes, n));
            }
            next = n.next_sibling();
            nodes.push(n);
        }
        None
    }

    fn find_comment(node: &Node, data: &str) -> Option<Node> {
        let list = node.child_nodes();
        for i in 0..list.length() {
            let child = list.item(i)?;
            match child.node_type() {
                COMMENT_NODE if child.node_value().as_deref() == Some(data) => return Some(child),
                ELEMENT_NODE => {
                    if let Some(found) = find_comment(&child, data) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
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
        let json = el.get_attribute("data-props").unwrap_or_default();
        let props: I = match serde_json::from_str(&json) {
            Ok(p) => p,
            Err(e) => {
                console_error(&format!(
                    "[RUSTY-H002] island <{}>: its props do not deserialize ({e}); it stays static HTML",
                    I::NAME
                ));
                return;
            }
        };
        let host = Rc::new(DomHost {
            el: el.clone(),
            root: Cell::new(None),
            listeners: RefCell::new(Vec::new()),
        });
        let rerender: Rc<dyn Fn() -> crate::View> = Rc::new(move || props_render::<I>(&json));
        let root = fiber::create_root(I::NAME, Some(host.clone() as Rc<dyn Host>), Some(rerender));
        host.root.set(Some(root));
        // An island lives until client navigation removes it: the runtime then calls
        // `el.__rustyDispose()`, which unmounts it (effect cleanups, listeners).
        let dispose = Closure::once_into_js(move || fiber::dispose_root(root));
        let _ = js_sys::Reflect::set(&el, &"__rustyDispose".into(), &dispose);

        let html = fiber::render_root(root, move || props.render_body());
        let fresh = parse(&html);
        let el_node: &Node = el.as_ref();
        // Same HTML: the server's nodes are adopted as they are.
        if let Some(diff) = first_difference(el_node, &fresh, I::NAME) {
            console_error(&format!(
                "[RUSTY-H001] hydration mismatch in island <{name}> {diff}.\n\
                 The server and the browser rendered different HTML, so the browser patched the island \
                 to its own render.\n\
                 Render the same markup on both sides: no randomness, clocks or browser-only state while \
                 rendering (read those in use_effect and keep them in state), and props that survive a \
                 JSON round trip.\nserver:  {server}\nbrowser: {browser}",
                name = I::NAME,
                server = truncate(&el.inner_html()),
                browser = truncate(&html),
            ));
            let _ = el.set_attribute("data-rusty-mismatch", "");
            host.morph(&fresh, None);
        }
        host.sync_listeners();
        drop(host);
        let _ = el.set_attribute("data-hydrated", "");
        // Mount effects (and any updates they cause).
        fiber::flush();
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
