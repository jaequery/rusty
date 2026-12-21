//! Components inside islands behave like React components: fibers, hooks and batched updates.
//!
//! Every island root, and every `#[component]` rendered inside an island, gets a *fiber*:
//! its hook slots (by call order), its child fibers (matched by component type plus `key`
//! or position), its `on:` handlers for this render, and a reactive subscriber.
//!
//! * A render runs the component function with the fiber as the current one. Hooks
//!   ([`use_state`], [`use_effect`], ..., and `signal`/`memo`/`effect`) read and write the
//!   fiber's slots. Signals read during the render subscribe the fiber.
//! * Writing state marks the fiber dirty and schedules one flush (a microtask in the
//!   browser), so several writes in one event handler cause one re-render. A flush renders
//!   dirty fibers parents first, hands each result to the root's [`Host`] (the browser
//!   morphs the DOM, see `reconcile.rs`), then runs the effects those renders queued.
//! * A child fiber re-renders on its own when its props can be cloned (`#[component]`
//!   keeps a re-render thunk); otherwise its nearest ancestor that can re-renders.
//! * Inside an island, a child component's HTML is wrapped in `<!--rc:N-->…<!--/rc:N-->`,
//!   and elements with handlers carry `data-rh="N.M"` (fiber N, element M of its render).
//!
//! On the server an island renders once through the same code (so the markers match), with
//! no host: effects are not queued and handlers are dropped.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::island::Event;
use crate::reactive::{self, NodeId, Signal};
use crate::view::View;

/// Re-renders a component from its props.
pub(crate) type Thunk = Rc<dyn Fn() -> View>;
type Handler = Rc<RefCell<Box<dyn FnMut(Event)>>>;
type CleanupCell = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;
type EffectRun = Box<dyn FnOnce() -> Option<Box<dyn FnOnce()>>>;
type Reducer<T, A> = Rc<dyn Fn(&T, A) -> T>;

/// How many flush passes (renders caused by effects or renders) before giving up.
const MAX_PASSES: u32 = 50;

/// Where a root's renders go: the browser DOM, or a string in tests.
pub(crate) trait Host {
    /// Writes `html`, the new output of fiber `fiber` (`None`: the root), to the page.
    fn commit(&self, fiber: Option<u32>, html: &str);
    /// Called after a flush, so the host can listen for new event types.
    fn after_flush(&self) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct FiberId {
    index: u32,
    generation: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct RootId(usize);

#[derive(Clone, PartialEq, Eq)]
struct ChildKey {
    ty: &'static str,
    key: Result<String, u32>,
}

struct Hook {
    kind: &'static str,
    ty: &'static str,
    value: Rc<dyn Any>,
    cleanup: Option<CleanupCell>,
}

enum Pending {
    /// `use_effect`: run the previous cleanup, then the effect, and keep its cleanup.
    Effect(CleanupCell, EffectRun),
    /// `effect()` inside a render: starts a reactive effect owned by the fiber.
    Reactive(Box<dyn FnMut()>),
}

struct Fiber {
    root: RootId,
    /// Its number in the root: the `N` of `rc:N` and `data-rh="N.M"`.
    id: u32,
    parent: Option<FiberId>,
    depth: u32,
    name: &'static str,
    hooks: Vec<Hook>,
    hook_index: usize,
    hook_error: bool,
    rendered: bool,
    marker: u32,
    children: Vec<(ChildKey, FiberId)>,
    seen: Vec<(ChildKey, FiberId)>,
    counts: HashMap<&'static str, u32>,
    rerender: Option<Thunk>,
    handlers: Vec<(u32, &'static str, Handler)>,
    owner: NodeId,
    subscriber: NodeId,
    effects: Vec<Pending>,
    dirty: bool,
}

struct Slot {
    generation: u32,
    fiber: Option<Fiber>,
}

struct Root {
    host: Option<Rc<dyn Host>>,
    fiber: FiberId,
    next_id: u32,
    by_id: HashMap<u32, FiberId>,
}

#[derive(Default)]
struct Runtime {
    slots: Vec<Slot>,
    free: Vec<u32>,
    roots: Vec<Option<Root>>,
    /// The fibers rendering now, innermost last.
    stack: Vec<FiberId>,
    dirty: Vec<FiberId>,
    scheduled: bool,
    flushing: bool,
    queue: Vec<(FiberId, Pending)>,
    pending_key: Option<String>,
    #[cfg(not(feature = "hydrate"))]
    errors: Vec<String>,
}

thread_local! {
    static RT: RefCell<Runtime> = RefCell::new(Runtime::default());
}

fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    RT.with(|rt| f(&mut rt.borrow_mut()))
}

impl Runtime {
    fn fiber(&self, id: FiberId) -> Option<&Fiber> {
        self.slots
            .get(id.index as usize)
            .filter(|s| s.generation == id.generation)
            .and_then(|s| s.fiber.as_ref())
    }

    fn fiber_mut(&mut self, id: FiberId) -> Option<&mut Fiber> {
        self.slots
            .get_mut(id.index as usize)
            .filter(|s| s.generation == id.generation)
            .and_then(|s| s.fiber.as_mut())
    }

    fn live(&self, root: RootId) -> bool {
        self.roots
            .get(root.0)
            .and_then(|r| r.as_ref())
            .is_some_and(|r| r.host.is_some())
    }
}

/// Logs a coded error: the browser console, or (natively) the list tests read.
pub(crate) fn report(message: String) {
    #[cfg(feature = "hydrate")]
    web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&message));
    #[cfg(not(feature = "hydrate"))]
    with(|rt| rt.errors.push(message));
}

/// Whether a component is rendering (inside an island).
pub(crate) fn in_render() -> bool {
    with(|rt| !rt.stack.is_empty())
}

fn current() -> Option<FiberId> {
    with(|rt| rt.stack.last().copied())
}

fn new_fiber(
    rt: &mut Runtime,
    root: RootId,
    parent: Option<FiberId>,
    name: &'static str,
) -> FiberId {
    let depth = parent.and_then(|p| rt.fiber(p)).map_or(0, |p| p.depth + 1);
    let r = rt.roots[root.0].as_mut().expect("live root");
    let id = r.next_id;
    r.next_id += 1;
    let owner = reactive::create_root();
    let index = match rt.free.pop() {
        Some(i) => i,
        None => {
            rt.slots.push(Slot {
                generation: 0,
                fiber: None,
            });
            (rt.slots.len() - 1) as u32
        }
    };
    let slot = &mut rt.slots[index as usize];
    slot.generation = slot.generation.wrapping_add(1);
    let fid = FiberId {
        index,
        generation: slot.generation,
    };
    // Writing a signal this fiber read schedules a re-render.
    let subscriber = reactive::create_subscriber(owner, move || schedule(fid));
    slot.fiber = Some(Fiber {
        root,
        id,
        parent,
        depth,
        name,
        hooks: Vec::new(),
        hook_index: 0,
        hook_error: false,
        rendered: false,
        marker: 0,
        children: Vec::new(),
        seen: Vec::new(),
        counts: HashMap::new(),
        rerender: None,
        handlers: Vec::new(),
        owner,
        subscriber,
        effects: Vec::new(),
        dirty: false,
    });
    if let Some(r) = rt.roots[root.0].as_mut() {
        r.by_id.insert(id, fid);
    }
    fid
}

/// Creates an island root. With a `host` (the browser, tests) it is live: effects run,
/// handlers are kept and state changes re-render; without one (the server) it renders once.
pub(crate) fn create_root(
    name: &'static str,
    host: Option<Rc<dyn Host>>,
    rerender: Option<Thunk>,
) -> RootId {
    with(|rt| {
        let index = rt
            .roots
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                rt.roots.push(None);
                rt.roots.len() - 1
            });
        let root = RootId(index);
        rt.roots[index] = Some(Root {
            host,
            fiber: FiberId {
                index: u32::MAX,
                generation: 0,
            },
            next_id: 0,
            by_id: HashMap::new(),
        });
        let fid = new_fiber(rt, root, None, name);
        if let Some(f) = rt.fiber_mut(fid) {
            f.rerender = rerender;
        }
        if let Some(r) = rt.roots[index].as_mut() {
            r.fiber = fid;
        }
        root
    })
}

/// Renders the root fiber of `root` with `body` (its first render). Returns its HTML.
pub(crate) fn render_root(root: RootId, body: impl FnOnce() -> View) -> String {
    let fid = with(|rt| rt.roots[root.0].as_ref().map(|r| r.fiber));
    match fid {
        Some(fid) => render_fiber(fid, body),
        None => String::new(),
    }
}

/// Unmounts every fiber of `root` (running effect cleanups) and frees it.
pub(crate) fn dispose_root(root: RootId) {
    let fid = with(|rt| {
        rt.roots
            .get(root.0)
            .and_then(|r| r.as_ref())
            .map(|r| r.fiber)
    });
    if let Some(fid) = fid {
        unmount(fid);
    }
    with(|rt| {
        if let Some(r) = rt.roots.get_mut(root.0) {
            *r = None;
        }
    });
}

/// Pops the render stack and restores state even when the component panics.
struct RenderGuard(FiberId);
impl Drop for RenderGuard {
    fn drop(&mut self) {
        let panicking = std::thread::panicking();
        with(|rt| {
            rt.stack.pop();
            if panicking {
                // `finish_render` will not run: keep the children this render created
                // reachable, so disposing the root still frees them, and drop a key that
                // was meant for a component that never rendered.
                rt.pending_key = None;
                if let Some(f) = rt.fiber_mut(self.0) {
                    for (k, c) in std::mem::take(&mut f.seen) {
                        if !f.children.iter().any(|(_, x)| *x == c) {
                            f.children.push((k, c));
                        }
                    }
                }
            }
        });
    }
}

/// Runs one render of `fid`: hooks by call order, handlers and child matching reset,
/// signals it reads subscribe it. Returns the body's HTML (without `rc` markers).
fn render_fiber(fid: FiberId, body: impl FnOnce() -> View) -> String {
    let Some((owner, subscriber, old_handlers)) = with(|rt| {
        let f = rt.fiber_mut(fid)?;
        f.hook_index = 0;
        f.hook_error = false;
        f.marker = 0;
        f.dirty = false;
        f.seen.clear();
        f.counts.clear();
        f.effects.clear();
        let old = std::mem::take(&mut f.handlers);
        let out = (f.owner, f.subscriber, old);
        rt.stack.push(fid);
        Some(out)
    }) else {
        return String::new();
    };
    // Dropped outside the borrow: a handler's captures may do anything on drop.
    drop(old_handlers);
    let view = {
        let _guard = RenderGuard(fid);
        reactive::observe(subscriber, owner, body)
    };
    finish_render(fid);
    view.into_string()
}

fn finish_render(fid: FiberId) {
    let (removed_hooks, gone, name, report_fewer) = with(|rt| {
        let live = rt.fiber(fid).is_some_and(|f| rt.live(f.root));
        let Some(f) = rt.fiber_mut(fid) else {
            return (Vec::new(), Vec::new(), "", None);
        };
        let fewer = (f.hook_index < f.hooks.len() && f.rendered && !f.hook_error)
            .then_some((f.hooks.len(), f.hook_index));
        let removed: Vec<Hook> = f.hooks.drain(f.hook_index.min(f.hooks.len())..).collect();
        f.rendered = true;
        let seen = std::mem::take(&mut f.seen);
        let old = std::mem::replace(&mut f.children, seen);
        let gone: Vec<FiberId> = old
            .into_iter()
            .filter(|(_, c)| !f.children.iter().any(|(_, s)| s == c))
            .map(|(_, c)| c)
            .collect();
        let effects = std::mem::take(&mut f.effects);
        let name = f.name;
        if live {
            rt.queue.extend(effects.into_iter().map(|e| (fid, e)));
        }
        (removed, gone, name, fewer)
    });
    if let Some((before, now)) = report_fewer {
        report(format!(
            "[RUSTY-H009] component <{name}> called {now} hooks in this render but {before} in the \
             previous one. Hooks are matched by call order: call them at the top of the component, \
             never inside `if`, loops or closures"
        ));
    }
    run_hook_cleanups(removed_hooks);
    for child in gone {
        unmount(child);
    }
}

fn run_hook_cleanups(hooks: Vec<Hook>) {
    for hook in hooks {
        if let Some(cell) = hook.cleanup {
            let cleanup = cell.borrow_mut().take();
            if let Some(cleanup) = cleanup {
                cleanup();
            }
        }
    }
}

/// Removes `fid` and its descendants: effect cleanups run, signals are disposed.
fn unmount(fid: FiberId) {
    let Some((children, hooks, owner, handlers)) = with(|rt| {
        let slot = rt
            .slots
            .get_mut(fid.index as usize)
            .filter(|s| s.generation == fid.generation)?;
        let f = slot.fiber.take()?;
        rt.free.push(fid.index);
        if let Some(Some(r)) = rt.roots.get_mut(f.root.0) {
            r.by_id.remove(&f.id);
        }
        rt.dirty.retain(|d| *d != fid);
        rt.queue.retain(|(q, _)| *q != fid);
        Some((f.children, f.hooks, f.owner, f.handlers))
    }) else {
        return;
    };
    drop(handlers);
    for (_, child) in children {
        unmount(child);
    }
    run_hook_cleanups(hooks);
    reactive::dispose(owner);
}

// ---------------------------------------------------------------- children

/// Takes the key `<Comp key={..}>` set for the component about to render.
#[doc(hidden)]
pub fn set_pending_key(key: Option<String>) -> Option<String> {
    with(|rt| std::mem::replace(&mut rt.pending_key, key))
}

/// Renders a child component of the current fiber (matched by `ty` and its key or
/// position), wrapped in `<!--rc:N-->…<!--/rc:N-->`.
pub(crate) fn render_child(
    ty: &'static str,
    name: &'static str,
    body: impl FnOnce() -> View,
    rerender: Option<Thunk>,
) -> View {
    let fid = with(|rt| {
        let key = rt.pending_key.take();
        let parent = *rt.stack.last()?;
        let p = rt.fiber_mut(parent)?;
        let key = match key {
            Some(k) => Ok(k),
            None => {
                let n = p.counts.entry(ty).or_insert(0);
                *n += 1;
                Err(*n - 1)
            }
        };
        let ck = ChildKey { ty, key };
        let root = p.root;
        let reuse = p
            .children
            .iter()
            .find(|(k, _)| *k == ck)
            .map(|(_, f)| *f)
            .filter(|f| !p.seen.iter().any(|(_, s)| s == f));
        let fid = match reuse {
            Some(f) => f,
            None => new_fiber(rt, root, Some(parent), name),
        };
        if let Some(p) = rt.fiber_mut(parent) {
            p.seen.push((ck, fid));
        }
        if let Some(f) = rt.fiber_mut(fid) {
            f.rerender = rerender;
        }
        rt.fiber(fid).map(|f| (fid, f.id))
    });
    let Some((fid, id)) = fid else {
        return body();
    };
    let html = render_fiber(fid, body);
    let mut buf = String::with_capacity(html.len() + 32);
    buf.push_str("<!--rc:");
    buf.push_str(&id.to_string());
    buf.push_str("-->");
    buf.push_str(&html);
    buf.push_str("<!--/rc:");
    buf.push_str(&id.to_string());
    buf.push_str("-->");
    View::from_trusted_html(buf)
}

// ---------------------------------------------------------------- markers and handlers

/// The next element marker of the rendering fiber: `"N.M"`.
pub(crate) fn next_marker() -> Option<String> {
    with(|rt| {
        let fid = *rt.stack.last()?;
        let f = rt.fiber_mut(fid)?;
        let m = f.marker;
        f.marker += 1;
        Some(format!("{}.{m}", f.id))
    })
}

/// Keeps `handler` for element `marker` (from [`next_marker`]) of the rendering fiber,
/// when the root is live.
pub(crate) fn add_handler<F: FnMut(Event) + 'static>(
    marker: &str,
    event: &'static str,
    handler: F,
) {
    let Some(m) = marker.split_once('.').and_then(|(_, m)| m.parse().ok()) else {
        return;
    };
    with(|rt| {
        let Some(fid) = rt.stack.last().copied() else {
            return;
        };
        let live = rt.fiber(fid).is_some_and(|f| rt.live(f.root));
        if let (true, Some(f)) = (live, rt.fiber_mut(fid)) {
            let handler: Box<dyn FnMut(Event)> = Box::new(handler);
            f.handlers.push((m, event, Rc::new(RefCell::new(handler))));
        }
    });
}

/// Calls the `event` handler of element `marker` (`"N.M"`) in `root`. Returns whether
/// there was one.
pub(crate) fn dispatch(root: RootId, marker: &str, event: &str, ev: Event) -> bool {
    let handler = with(|rt| {
        let (n, m) = marker.split_once('.')?;
        let (n, m): (u32, u32) = (n.parse().ok()?, m.parse().ok()?);
        let fid = *rt.roots.get(root.0)?.as_ref()?.by_id.get(&n)?;
        let f = rt.fiber(fid)?;
        f.handlers
            .iter()
            .find(|(hm, he, _)| *hm == m && *he == event)
            .map(|(_, _, h)| h.clone())
    });
    let Some(handler) = handler else {
        return false;
    };
    // A handler that triggers its own event synchronously is not re-entered.
    if let Ok(mut h) = handler.try_borrow_mut() {
        h(ev);
    }
    true
}

/// The event types the handlers of `root` listen to.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
pub(crate) fn root_events(root: RootId) -> Vec<&'static str> {
    with(|rt| {
        let Some(Some(r)) = rt.roots.get(root.0) else {
            return Vec::new();
        };
        let mut out: Vec<&'static str> = Vec::new();
        for fid in r.by_id.values() {
            if let Some(f) = rt.fiber(*fid) {
                for (_, e, _) in &f.handlers {
                    if !out.contains(e) {
                        out.push(e);
                    }
                }
            }
        }
        out
    })
}

// ---------------------------------------------------------------- scheduling

/// Marks `fid` (or its nearest ancestor that can re-render) dirty and schedules a flush.
fn schedule(fid: FiberId) {
    let start = with(|rt| {
        let mut at = fid;
        loop {
            let f = rt.fiber(at)?;
            if !rt.live(f.root) {
                return None;
            }
            if f.rerender.is_some() {
                break;
            }
            at = f.parent?;
        }
        let f = rt.fiber_mut(at)?;
        if !f.dirty {
            f.dirty = true;
            rt.dirty.push(at);
        }
        let start = !rt.scheduled && !rt.flushing;
        rt.scheduled = true;
        Some(start)
    });
    if start == Some(true) {
        schedule_flush();
    }
}

#[cfg(feature = "hydrate")]
fn schedule_flush() {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    // `once_into_js` frees the closure after its one call.
    let f = Closure::once_into_js(flush);
    let global = js_sys::global();
    let queue = js_sys::Reflect::get(&global, &"queueMicrotask".into())
        .ok()
        .and_then(|q| q.dyn_into::<js_sys::Function>().ok());
    match queue {
        Some(queue) => {
            let _ = queue.call1(&global, &f);
        }
        None => flush(),
    }
}

/// Natively, live roots are test roots: they flush by hand.
#[cfg(not(feature = "hydrate"))]
fn schedule_flush() {}

/// Renders every dirty fiber (parents first), commits each to its host, then runs the
/// effects those renders queued; repeats while effects cause more updates.
pub(crate) fn flush() {
    let already = with(|rt| std::mem::replace(&mut rt.flushing, true));
    if already {
        return;
    }
    let mut hosts: Vec<Rc<dyn Host>> = Vec::new();
    let mut passes = 0;
    loop {
        let dirty = with(|rt| {
            rt.scheduled = false;
            let mut dirty: Vec<(u32, FiberId)> = std::mem::take(&mut rt.dirty)
                .into_iter()
                .filter_map(|f| rt.fiber(f).filter(|x| x.dirty).map(|x| (x.depth, f)))
                .collect();
            dirty.sort_by_key(|(d, _)| *d);
            dirty
        });
        let effects = with(|rt| !rt.queue.is_empty());
        if dirty.is_empty() && !effects {
            break;
        }
        passes += 1;
        if passes > MAX_PASSES {
            let names: Vec<&str> = with(|rt| {
                dirty
                    .iter()
                    .filter_map(|(_, f)| rt.fiber(*f).map(|f| f.name))
                    .collect()
            });
            report(format!(
                "[RUSTY-H011] too many re-renders ({MAX_PASSES} in a row) in <{}>: a render or an \
                 effect sets state on every run. Set state in event handlers, or give use_effect \
                 dependencies that settle",
                names.join(">, <")
            ));
            with(|rt| {
                for (_, f) in &dirty {
                    if let Some(x) = rt.fiber_mut(*f) {
                        x.dirty = false;
                    }
                }
                rt.dirty.clear();
                rt.queue.clear();
            });
            break;
        }
        for (_, fid) in dirty {
            // A parent rendered earlier in this pass may have re-rendered it already.
            let Some((thunk, host, id)) = with(|rt| {
                let f = rt.fiber(fid).filter(|f| f.dirty)?;
                let root = rt.roots.get(f.root.0)?.as_ref()?;
                let id = (root.fiber != fid).then_some(f.id);
                Some((f.rerender.clone()?, root.host.clone()?, id))
            }) else {
                continue;
            };
            let html = render_fiber(fid, || thunk());
            host.commit(id, &html);
            if !hosts.iter().any(|h| Rc::ptr_eq(h, &host)) {
                hosts.push(host);
            }
        }
        run_effects();
    }
    with(|rt| {
        rt.flushing = false;
        rt.scheduled = !rt.dirty.is_empty();
    });
    for host in hosts {
        host.after_flush();
    }
}

/// Runs the queued effects of committed renders (children before parents).
pub(crate) fn run_effects() {
    loop {
        let next = with(|rt| {
            if rt.queue.is_empty() {
                return None;
            }
            let (fid, pending) = rt.queue.remove(0);
            Some(rt.fiber(fid).map(|f| (f.owner, pending)))
        });
        let Some(next) = next else {
            break;
        };
        let Some((owner, pending)) = next else {
            continue;
        };
        match pending {
            Pending::Effect(cell, run) => {
                let previous = cell.borrow_mut().take();
                if let Some(cleanup) = previous {
                    cleanup();
                }
                let cleanup = run();
                *cell.borrow_mut() = cleanup;
            }
            Pending::Reactive(f) => {
                reactive::with_owner(owner, || reactive::render_effect(f));
            }
        }
    }
}

// ---------------------------------------------------------------- hooks

/// The hook slot at the current call index of the rendering fiber: created by `init` on the
/// first render, returned as is afterwards. A different hook (or type) at the same index
/// logs `RUSTY-H009` and starts that slot fresh, never reading the wrong type.
pub(crate) fn hook<T: 'static>(
    kind: &'static str,
    init: impl FnOnce() -> (T, Option<CleanupCell>),
) -> Rc<T> {
    let ty = std::any::type_name::<T>();
    let Some(fid) = current() else {
        panic!(
            "[RUSTY-H010] `{kind}` was called outside a component render. Hooks only work while an \
             #[island] (or a #[component] rendered inside one) renders: call them at the top of \
             the component body, not in event handlers, effects or server-only pages"
        );
    };
    let found = with(|rt| {
        let f = rt.fiber_mut(fid)?;
        let index = f.hook_index;
        f.hook_index += 1;
        let existing = f
            .hooks
            .get(index)
            .filter(|h| h.kind == kind && h.ty == ty)
            .map(|h| h.value.clone());
        let previous = f.hooks.get(index).map(|h| (h.kind, h.ty));
        let report = existing.is_none() && f.rendered && !f.hook_error;
        if report {
            f.hook_error = true;
        }
        Some((index, existing, previous, report, f.name))
    });
    let Some((index, existing, previous, should_report, name)) = found else {
        return Rc::new(init().0);
    };
    if let Some(value) = existing.and_then(|v| v.downcast::<T>().ok()) {
        return value;
    }
    if should_report {
        let what = match previous {
            Some((k, t)) => format!(
                "hook #{n} was `{k}` ({t}) in the previous render and is `{kind}` ({ty}) now",
                n = index + 1
            ),
            None => format!(
                "it called more hooks than in the previous render (hook #{n}, `{kind}`, is new)",
                n = index + 1
            ),
        };
        report(format!(
            "[RUSTY-H009] component <{name}> changed the order of its hooks: {what}. Hooks are \
             matched by call order: call them at the top of the component, never inside `if`, \
             loops or closures. Its state from that hook on starts over"
        ));
    }
    let (value, cleanup) = init();
    let value = Rc::new(value);
    let hook = Hook {
        kind,
        ty,
        value: value.clone(),
        cleanup,
    };
    let replaced = with(|rt| {
        let f = rt.fiber_mut(fid)?;
        if index < f.hooks.len() {
            Some(std::mem::replace(&mut f.hooks[index], hook))
        } else {
            f.hooks.push(hook);
            None
        }
    });
    if let Some(old) = replaced {
        run_hook_cleanups(vec![old]);
    }
    value
}

fn queue(pending: Pending) {
    with(|rt| {
        let Some(fid) = rt.stack.last().copied() else {
            return;
        };
        let live = rt.fiber(fid).is_some_and(|f| rt.live(f.root));
        if let (true, Some(f)) = (live, rt.fiber_mut(fid)) {
            f.effects.push(pending);
        }
    });
}

/// `effect()` called while rendering: started once, after the first commit.
pub(crate) fn reactive_effect_hook(f: Box<dyn FnMut()>) {
    let mut f = Some(f);
    let _ = hook("effect", || ((), None));
    let first = with(|rt| {
        let fid = rt.stack.last().copied()?;
        let f = rt.fiber(fid)?;
        Some(!f.rendered)
    });
    if first == Some(true) {
        if let Some(f) = f.take() {
            queue(Pending::Reactive(f));
        }
    }
}

/// The setter [`use_state`] returns. `Copy`: capture it in as many closures as you like.
///
/// Setting state schedules a re-render of the component that owns it. Several calls in one
/// event handler cause one re-render.
pub struct SetState<T: 'static> {
    signal: Signal<T>,
}

impl<T> Clone for SetState<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for SetState<T> {}

impl<T> std::fmt::Debug for SetState<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetState")
    }
}

impl<T: 'static> SetState<T> {
    /// Replaces the state: `set_count.set(0)`.
    pub fn set(&self, value: T) {
        self.signal.try_update(true, |v| *v = value);
    }

    /// Computes the next state from the latest one: `set_count.update(|n| n + 1)`.
    /// Two `update`s in one handler both apply (unlike two `set(count + 1)`).
    pub fn update(&self, f: impl FnOnce(&T) -> T) {
        self.signal.try_update(true, |v| *v = f(v));
    }
}

/// State owned by the component: returns its current value and a [`SetState`] setter.
///
/// `init` is used on the first render only. Setting the state re-renders the component
/// (its function runs again, and the page is patched to match).
///
/// ```ignore
/// let (count, set_count) = use_state(0);
/// view! { <button on:click={move |_| set_count.set(count + 1)}>{count}</button> }
/// ```
pub fn use_state<T: Clone + 'static>(init: T) -> (T, SetState<T>) {
    let signal = *hook("use_state", move || (reactive::signal_unhooked(init), None));
    (signal.get(), SetState { signal })
}

/// The dispatcher [`use_reducer`] returns. `Copy`.
pub struct Dispatch<T: 'static, A: 'static> {
    state: Signal<T>,
    reducer: Signal<Reducer<T, A>>,
}

impl<T, A> Clone for Dispatch<T, A> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T, A> Copy for Dispatch<T, A> {}

impl<T, A> std::fmt::Debug for Dispatch<T, A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Dispatch")
    }
}

impl<T: 'static, A: 'static> Dispatch<T, A> {
    /// Runs the reducer on the latest state with `action` and re-renders the component.
    pub fn dispatch(&self, action: A) {
        let Some(reducer) = self.reducer.try_with_untracked(Rc::clone) else {
            return;
        };
        self.state.try_update(true, |v| *v = reducer(v, action));
    }
}

/// State changed through actions: `reducer(&state, action) -> next state`.
///
/// ```ignore
/// enum Action { Add, Clear }
/// let (n, dispatch) = use_reducer(|n: &i32, a: Action| match a { Action::Add => n + 1, Action::Clear => 0 }, 0);
/// ```
pub fn use_reducer<T: Clone + 'static, A: 'static>(
    reducer: impl Fn(&T, A) -> T + 'static,
    init: T,
) -> (T, Dispatch<T, A>) {
    let reducer: Reducer<T, A> = Rc::new(reducer);
    let keep = reducer.clone();
    let (state, cell) = *hook("use_reducer", move || {
        (
            (
                reactive::signal_unhooked(init),
                reactive::signal_unhooked(keep),
            ),
            None,
        )
    });
    // The latest render's reducer (it may capture props).
    cell.try_update(false, |r| *r = reducer);
    (
        state.get(),
        Dispatch {
            state,
            reducer: cell,
        },
    )
}

/// A mutable box that survives re-renders and does not cause one when changed:
/// React's `useRef`. `Copy`.
pub struct Ref<T: 'static> {
    signal: Signal<T>,
}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Ref<T> {}

impl<T> std::fmt::Debug for Ref<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ref")
    }
}

impl<T: 'static> Ref<T> {
    /// The current value.
    ///
    /// # Panics
    /// When the component that created it has unmounted (`RUSTY-H004`).
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Calls `f` with the value.
    ///
    /// # Panics
    /// When the component that created it has unmounted (`RUSTY-H004`).
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.signal.try_with_untracked(f).unwrap_or_else(|| {
            panic!(
                "[RUSTY-H004] a use_ref value was used after its component unmounted \
                 (keep it inside the island that created it)"
            )
        })
    }

    /// Replaces the value. Does not re-render.
    pub fn set(&self, value: T) {
        self.signal.try_update(false, |v| *v = value);
    }

    /// Changes the value in place. Does not re-render.
    pub fn with_mut(&self, f: impl FnOnce(&mut T)) {
        self.signal.try_update(false, f);
    }
}

/// A value kept across renders that changing does not re-render: timers, counters,
/// previous values. `init` is used on the first render only.
pub fn use_ref<T: 'static>(init: T) -> Ref<T> {
    Ref {
        signal: *hook("use_ref", move || (reactive::signal_unhooked(init), None)),
    }
}

/// Dependencies of [`use_effect`] and [`use_memo`].
///
/// * `()`: every render,
/// * [`Mount`]: the first render only (React's `[]`),
/// * a tuple `(a,)`, `(a, b)`, ... or an array `[a, b]` of `PartialEq` values: when one changed.
pub trait Deps: 'static {
    /// Whether these dependencies differ from the previous render's.
    fn changed(&self, previous: &Self) -> bool;
}

/// Run an effect (or compute a memo) once, on mount: React's `[]` dependencies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mount;

impl Deps for () {
    fn changed(&self, _: &Self) -> bool {
        true
    }
}

impl Deps for Mount {
    fn changed(&self, _: &Self) -> bool {
        false
    }
}

impl<T: PartialEq + 'static, const N: usize> Deps for [T; N] {
    fn changed(&self, previous: &Self) -> bool {
        self != previous
    }
}

macro_rules! tuple_deps {
    ($($name:ident),+) => {
        impl<$($name: PartialEq + 'static),+> Deps for ($($name,)+) {
            fn changed(&self, previous: &Self) -> bool {
                self != previous
            }
        }
    };
}
tuple_deps!(A);
tuple_deps!(A, B);
tuple_deps!(A, B, C);
tuple_deps!(A, B, C, D);
tuple_deps!(A, B, C, D, E);
tuple_deps!(A, B, C, D, E, F);
tuple_deps!(A, B, C, D, E, F, G);
tuple_deps!(A, B, C, D, E, F, G, H);

/// What an effect may return: `()` (nothing to clean up) or a cleanup closure.
pub trait EffectCleanup {
    /// The cleanup to run before the effect runs again and when the component unmounts.
    fn into_cleanup(self) -> Option<Box<dyn FnOnce()>>;
}

impl EffectCleanup for () {
    fn into_cleanup(self) -> Option<Box<dyn FnOnce()>> {
        None
    }
}

impl<F: FnOnce() + 'static> EffectCleanup for F {
    fn into_cleanup(self) -> Option<Box<dyn FnOnce()>> {
        Some(Box::new(self))
    }
}

struct EffectHook<D> {
    deps: RefCell<Option<D>>,
    cleanup: CleanupCell,
}

/// Runs `f` in the browser after the component is on the page, and again after a render
/// whose `deps` changed. `f` may return a cleanup closure, run before the next run and when
/// the component unmounts. Never runs on the server.
///
/// ```ignore
/// use_effect((count,), move || {
///     log(&format!("count is {count}"));
///     move || log("cleanup")
/// });
/// ```
pub fn use_effect<D: Deps, C: EffectCleanup>(deps: D, f: impl FnOnce() -> C + 'static) {
    let slot = hook("use_effect", || {
        let cleanup: CleanupCell = Rc::new(RefCell::new(None));
        (
            EffectHook::<D> {
                deps: RefCell::new(None),
                cleanup: cleanup.clone(),
            },
            Some(cleanup),
        )
    });
    let changed = match &*slot.deps.borrow() {
        None => true,
        Some(previous) => deps.changed(previous),
    };
    if changed {
        *slot.deps.borrow_mut() = Some(deps);
        queue(Pending::Effect(
            slot.cleanup.clone(),
            Box::new(move || f().into_cleanup()),
        ));
    }
}

/// A value computed by `f`, recomputed only when `deps` changed (see [`Deps`]).
pub fn use_memo<D: Deps, T: Clone + 'static>(deps: D, f: impl FnOnce() -> T) -> T {
    let slot = hook("use_memo", || (RefCell::new(None::<(D, T)>), None));
    let cached = match &*slot.borrow() {
        Some((previous, value)) if !deps.changed(previous) => Some(value.clone()),
        _ => None,
    };
    if let Some(value) = cached {
        return value;
    }
    let value = f();
    *slot.borrow_mut() = Some((deps, value.clone()));
    value
}

// ---------------------------------------------------------------- tests support

/// The errors logged by islands on this thread since the last call (native builds).
#[cfg(not(feature = "hydrate"))]
pub(crate) fn take_errors() -> Vec<String> {
    with(|rt| std::mem::take(&mut rt.errors))
}
