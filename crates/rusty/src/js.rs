//! JS islands: server-rendered elements that a bundled JavaScript module (from the app's
//! `js/` folder, npm packages included) mounts in the browser.
//!
//! `<JsIsland module="chart" props={data}>` (or [`JsIsland::new`]) renders
//!
//! ```html
//! <rusty-js data-module="chart" data-props="{&quot;labels&quot;:[..]}" style="display:block">…</rusty-js>
//! ```
//!
//! The children are the server-rendered fallback, shown until the module mounts. A page
//! that renders a `<rusty-js>` gets one small module loader before `</body>`. When an
//! element comes within 200 px of the viewport, the loader imports its module from
//! `/_rusty/js/` and calls the module's `mount(el, props)` export. Pages without a JS island
//! get no JavaScript.

use serde::Serialize;

use crate::view::{escape_into, Component, IntoView, View};

/// URL prefix the JS bundles are served under (from `.rusty/js/`).
pub const JS_URL_PREFIX: &str = "/_rusty/js/";

/// One bundled entry point: `js/chart.ts` → `JsModule { name: "chart", url: "/_rusty/js/chart-<hash>.js" }`.
///
/// `rusty dev` and `rusty build` bundle every `js/<name>.{js,mjs,jsx,ts,tsx}` into
/// `.rusty/js/` (see `manifest.json` there), and the generated `app()` registers them with
/// [`App::with_js_modules`](crate::App::with_js_modules).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct JsModule {
    /// The entry's name: the file stem in `js/`.
    pub name: &'static str,
    /// Its URL under [`JS_URL_PREFIX`].
    pub url: &'static str,
    /// The stylesheet esbuild wrote for the CSS it imports (`import "x/dist/x.css"`), if any.
    /// The loader adds it as a `<link>` before it mounts the module.
    pub css: Option<&'static str>,
}

/// A server-rendered element that a JavaScript module from `js/` mounts in the browser.
///
/// In `view!`:
///
/// ```ignore
/// <JsIsland module="chart" props={ChartData { labels, values }} class="h-64">
///     <p>"Loading the chart…"</p>
/// </JsIsland>
/// ```
///
/// `props` (any `Serialize` value, optional) reaches `mount(el, props)` as parsed JSON.
/// The children render on the server and stay until the module replaces them.
pub struct JsIsland {
    module: String,
    props: String,
    class: Option<String>,
    children: Option<View>,
}

impl JsIsland {
    /// A JS island for `js/<module>.{js,ts,..}` with these props.
    ///
    /// # Panics
    /// With `RUSTY-E058` if `props` does not serialize to JSON (e.g. a map with non-string keys).
    pub fn new(module: impl Into<String>, props: &impl Serialize) -> Self {
        let module = module.into();
        let props = serde_json::to_string(props).unwrap_or_else(|e| {
            panic!("[RUSTY-E058] the props of JS island \"{module}\" do not serialize to JSON: {e}")
        });
        JsIsland {
            module,
            props,
            class: None,
            children: None,
        }
    }

    /// Adds a `class` attribute to the `<rusty-js>` element (it is `display:block`).
    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = Some(class.into());
        self
    }

    /// Server-rendered content shown until the module mounts (and when JavaScript is off).
    pub fn children(mut self, children: impl IntoView) -> Self {
        self.children = Some(children.into_view());
        self
    }
}

impl Component for JsIsland {
    fn render(self) -> View {
        let children = self.children.map(View::into_string).unwrap_or_default();
        let mut buf = String::with_capacity(children.len() + self.props.len() + 96);
        buf.push_str("<rusty-js data-module=\"");
        escape_into(&self.module, &mut buf);
        buf.push_str("\" data-props=\"");
        escape_into(&self.props, &mut buf);
        buf.push('"');
        if let Some(class) = &self.class {
            buf.push_str(" class=\"");
            escape_into(class, &mut buf);
            buf.push('"');
        }
        buf.push_str(" style=\"display:block\">");
        buf.push_str(&children);
        buf.push_str("</rusty-js>");
        View::from_trusted_html(buf)
    }
}

impl IntoView for JsIsland {
    fn render_to(self, buf: &mut String) {
        buf.push_str(self.render().as_str());
    }
}

/// The marker the loader looks for (and the reason a page gets it).
pub(crate) const MARKER: &str = "<rusty-js ";

/// The JS island loader: imports each module when its element nears the viewport and
/// calls `mount(el, props)`. It also defines `window.rustyJs.mount(root)` /
/// `window.rustyJs.unmount(root)` for client-side navigation: `unmount` calls each mounted
/// module's `unmount(el)` export (and the function `mount` returned, if any).
pub(crate) fn loader_script(modules: &[JsModule]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = modules
        .iter()
        .map(|m| (m.name.to_string(), serde_json::json!([m.url, m.css])))
        .collect();
    // Safe inside <script>: no `<` survives (`</script>` cannot appear).
    let map = serde_json::to_string(&map)
        .unwrap_or_default()
        .replace('<', "\\u003c");
    format!(
        "<script type=\"module\" data-rusty-js>\
const R=window.rustyJs??={{modules:{{}},mounted:new Set}};Object.assign(R.modules,{map});\
if(!R.mount){{let io;const err=(c,m,e)=>console.error(\"[\"+c+\"] \"+m,e??\"\");\
const go=el=>{{if(el.__rjs)return;el.__rjs=1;io&&io.unobserve(el);const n=el.dataset.module,[u,css]=R.modules[n]??[];\
if(!u)return err(\"RUSTY-H007\",\"JS island module \\\"\"+n+\"\\\" is not bundled: add js/\"+n+\".js (or .ts) and rebuild\");\
let p;try{{p=JSON.parse(el.dataset.props??\"null\")}}catch(e){{return err(\"RUSTY-H007\",\"cannot read the props of JS island \\\"\"+n+\"\\\":\",e)}}\
if(css&&!document.querySelector(\"link[href='\"+css+\"']\")){{const l=document.createElement(\"link\");l.rel=\"stylesheet\";l.href=css;document.head.append(l)}}\
import(u).then(m=>{{if(typeof m.mount!==\"function\")return err(\"RUSTY-H007\",\"js/\"+n+\" has no `export function mount(el, props)`\");\
if(!el.isConnected||!el.__rjs)return;el.__rjsm=m;R.mounted.add(el);\
try{{const c=m.mount(el,p);el.__rjsc=typeof c===\"function\"?c:null}}catch(e){{err(\"RUSTY-H008\",\"mount() of js/\"+n+\" threw:\",e)}}}},\
e=>err(\"RUSTY-H007\",\"cannot load JS island module \\\"\"+n+\"\\\" from \"+u+\":\",e))}};\
R.mount=(root=document)=>{{const els=[...root.querySelectorAll(\"rusty-js\")];if(!(\"IntersectionObserver\"in window))return els.forEach(go);\
io??=new IntersectionObserver(es=>{{for(const e of es)if(e.isIntersecting)go(e.target)}},{{rootMargin:\"200px\"}});els.forEach(el=>el.__rjs||io.observe(el))}};\
R.unmount=(root=document)=>{{for(const el of root.querySelectorAll(\"rusty-js\")){{io&&io.unobserve(el);el.__rjs=0}}\
for(const el of [...R.mounted])if(root===el||root.contains(el)){{R.mounted.delete(el);\
try{{el.__rjsm.unmount?.(el);el.__rjsc?.()}}catch(e){{err(\"RUSTY-H008\",\"unmount() of js/\"+el.dataset.module+\" threw:\",e)}}}}}}}}\
R.mount();\
</script>"
    )
}

/// Adds the loader to a complete HTML page that renders a JS island.
pub(crate) fn inject_loader(html: &mut String, modules: &[JsModule]) {
    if !html.contains(MARKER) {
        return;
    }
    let script = loader_script(modules);
    match html.rfind("</body>") {
        Some(i) => html.insert_str(i, &script),
        None => html.push_str(&script),
    }
}

/// The browser scripts an app may add to a page: the WASM islands loader and the JS
/// islands loader, each only on pages that render one of its elements.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scripts {
    pub islands: Option<crate::IslandAssets>,
    pub js: &'static [JsModule],
}

impl Scripts {
    /// Adds the loaders a complete page needs.
    pub fn inject(&self, html: &mut String) {
        if let Some(assets) = &self.islands {
            crate::island::inject_loader(html, assets);
        }
        // Without modules the loader would only log errors: unbundled names still warn.
        inject_loader(html, self.js);
    }

    /// Which loaders `chunk` asks for: (WASM islands, JS islands).
    pub fn wanted(&self, chunk: &str) -> (bool, bool) {
        (
            self.islands.is_some() && chunk.contains("<rusty-island"),
            chunk.contains(MARKER),
        )
    }

    /// The loader scripts for a streamed page, given what its chunks rendered.
    pub fn loaders(&self, island: bool, js: bool) -> String {
        let mut out = String::new();
        if let Some(assets) = self.islands.as_ref().filter(|_| island) {
            out.push_str(&crate::island::loader_script(assets));
        }
        if js {
            out.push_str(&loader_script(self.js));
        }
        out
    }
}
