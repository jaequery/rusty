//! A minimal, single-threaded reactive core for islands: [`signal`], [`memo`] and [`effect`].
//!
//! Signals are `Copy` handles into a thread-local arena, so `move ||` closures can capture
//! them freely. Reading a signal inside an effect (or a reactive `view!` child or attribute)
//! subscribes that effect; writing the signal re-runs its subscribers synchronously.
//!
//! Every node belongs to an owner. Disposing an owner (an island on the server after it
//! rendered, or an effect before it re-runs) frees everything created under it.
//!
//! On the server, islands render once: signals and memos hold values, and [`effect`]s do
//! not run (they only run in the browser).
//!
//! Inside a component render (an island, or a `#[component]` rendered inside one),
//! [`signal`], [`memo`] and [`effect`] are hooks: the component re-runs on every update, and
//! each call returns the same handle it returned on the first render (by call order).
//! Reading a signal while a component renders subscribes the component: writing the signal
//! re-renders it (see `fiber.rs`).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

type Value = Rc<RefCell<Box<dyn Any>>>;
type EffectFn = Rc<RefCell<Box<dyn FnMut()>>>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NodeId {
    index: u32,
    generation: u32,
}

#[derive(Default)]
struct Node {
    generation: u32,
    alive: bool,
    value: Option<Value>,
    effect: Option<EffectFn>,
    running: bool,
    /// For signals: the effects that read it.
    subscribers: Vec<NodeId>,
    /// For effects: the signals it read on its last run.
    sources: Vec<NodeId>,
    /// Nodes created while this node was the owner.
    owned: Vec<NodeId>,
    cleanups: Vec<Box<dyn FnOnce()>>,
}

#[derive(Default)]
struct Runtime {
    nodes: RefCell<Vec<Node>>,
    free: RefCell<Vec<u32>>,
    observer: Cell<Option<NodeId>>,
    owner: Cell<Option<NodeId>>,
}

thread_local! {
    static RT: Runtime = Runtime::default();
}

fn with_rt<R>(f: impl FnOnce(&Runtime) -> R) -> R {
    RT.with(f)
}

impl Runtime {
    fn alloc(&self, value: Option<Value>, effect: Option<EffectFn>) -> NodeId {
        let owner = self.owner.get();
        let mut nodes = self.nodes.borrow_mut();
        let index = match self.free.borrow_mut().pop() {
            Some(i) => i,
            None => {
                nodes.push(Node::default());
                (nodes.len() - 1) as u32
            }
        };
        let node = &mut nodes[index as usize];
        let generation = node.generation.wrapping_add(1);
        *node = Node {
            generation,
            alive: true,
            value,
            effect,
            ..Node::default()
        };
        let id = NodeId { index, generation };
        if let Some(owner) = owner {
            if let Some(o) = get_mut(&mut nodes, owner) {
                o.owned.push(id);
            }
        }
        id
    }

    fn value(&self, id: NodeId) -> Value {
        let nodes = self.nodes.borrow();
        get(&nodes, id)
            .and_then(|n| n.value.clone())
            .unwrap_or_else(|| {
                panic!(
                    "[RUSTY-H004] a signal was used after its owner was disposed \
                     (keep signals inside the island that created them)"
                )
            })
    }

    fn track(&self, signal: NodeId) {
        let Some(observer) = self.observer.get() else {
            return;
        };
        let mut nodes = self.nodes.borrow_mut();
        if let Some(s) = get_mut(&mut nodes, signal) {
            if !s.subscribers.contains(&observer) {
                s.subscribers.push(observer);
            }
        }
        if let Some(o) = get_mut(&mut nodes, observer) {
            if !o.sources.contains(&signal) {
                o.sources.push(signal);
            }
        }
    }

    fn notify(&self, signal: NodeId) {
        let subscribers = {
            let nodes = self.nodes.borrow();
            match get(&nodes, signal) {
                Some(n) => n.subscribers.clone(),
                None => return,
            }
        };
        for effect in subscribers {
            self.run_effect(effect);
        }
    }

    fn run_effect(&self, id: NodeId) {
        let (f, owned, cleanups, sources) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(node) = get_mut(&mut nodes, id) else {
                return;
            };
            // A write to a signal the running effect reads would loop forever.
            if node.running {
                return;
            }
            let Some(f) = node.effect.clone() else {
                return;
            };
            node.running = true;
            (
                f,
                std::mem::take(&mut node.owned),
                std::mem::take(&mut node.cleanups),
                std::mem::take(&mut node.sources),
            )
        };
        self.unsubscribe(id, &sources);
        for child in owned {
            self.dispose(child);
        }
        for cleanup in cleanups {
            cleanup();
        }
        let prev_observer = self.observer.replace(Some(id));
        let prev_owner = self.owner.replace(Some(id));
        (f.borrow_mut())();
        self.observer.set(prev_observer);
        self.owner.set(prev_owner);
        let mut nodes = self.nodes.borrow_mut();
        if let Some(node) = get_mut(&mut nodes, id) {
            node.running = false;
        }
    }

    fn unsubscribe(&self, effect: NodeId, sources: &[NodeId]) {
        let mut nodes = self.nodes.borrow_mut();
        for &s in sources {
            if let Some(sig) = get_mut(&mut nodes, s) {
                sig.subscribers.retain(|e| *e != effect);
            }
        }
    }

    fn dispose(&self, id: NodeId) {
        let (owned, cleanups, sources) = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(node) = get_mut(&mut nodes, id) else {
                return;
            };
            node.alive = false;
            node.value = None;
            node.effect = None;
            node.subscribers.clear();
            (
                std::mem::take(&mut node.owned),
                std::mem::take(&mut node.cleanups),
                std::mem::take(&mut node.sources),
            )
        };
        self.unsubscribe(id, &sources);
        for child in owned {
            self.dispose(child);
        }
        for cleanup in cleanups {
            cleanup();
        }
        self.free.borrow_mut().push(id.index);
    }
}

fn get(nodes: &[Node], id: NodeId) -> Option<&Node> {
    nodes
        .get(id.index as usize)
        .filter(|n| n.alive && n.generation == id.generation)
}

fn get_mut(nodes: &mut [Node], id: NodeId) -> Option<&mut Node> {
    nodes
        .get_mut(id.index as usize)
        .filter(|n| n.alive && n.generation == id.generation)
}

/// A node whose `f` runs when a signal it read (while it was the observer) changes.
/// Components use one each: `f` schedules a re-render. Owned by `owner`.
pub(crate) fn create_subscriber(owner: NodeId, f: impl FnMut() + 'static) -> NodeId {
    let f: EffectFn = Rc::new(RefCell::new(Box::new(f)));
    with_rt(|rt| {
        let prev = rt.owner.replace(Some(owner));
        let id = rt.alloc(None, Some(f));
        rt.owner.set(prev);
        id
    })
}

/// Runs `f` with `observer` subscribed to what it reads (its previous sources are dropped
/// first) and `owner` owning what it creates. Restored even if `f` panics.
pub(crate) fn observe<R>(observer: NodeId, owner: NodeId, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<NodeId>, Option<NodeId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            with_rt(|rt| {
                rt.owner.set(self.0);
                rt.observer.set(self.1);
            });
        }
    }
    let _restore = with_rt(|rt| {
        let sources = {
            let mut nodes = rt.nodes.borrow_mut();
            get_mut(&mut nodes, observer)
                .map(|n| std::mem::take(&mut n.sources))
                .unwrap_or_default()
        };
        rt.unsubscribe(observer, &sources);
        Restore(
            rt.owner.replace(Some(owner)),
            rt.observer.replace(Some(observer)),
        )
    });
    f()
}

/// Creates an owner with no parent. Used for each island and component.
pub(crate) fn create_root() -> NodeId {
    with_rt(|rt| {
        let prev = rt.owner.replace(None);
        let id = rt.alloc(None, None);
        rt.owner.set(prev);
        id
    })
}

/// Runs `f` with `owner` as the current owner and no observer (restored even if `f` panics).
pub(crate) fn with_owner<R>(owner: NodeId, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<NodeId>, Option<NodeId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            with_rt(|rt| {
                rt.owner.set(self.0);
                rt.observer.set(self.1);
            });
        }
    }
    let _restore = with_rt(|rt| Restore(rt.owner.replace(Some(owner)), rt.observer.replace(None)));
    f()
}

/// Frees `owner` and everything created under it, running cleanups.
pub(crate) fn dispose(owner: NodeId) {
    with_rt(|rt| rt.dispose(owner));
}

/// An effect that runs on every target (the hydration runtime and memos use it).
pub(crate) fn render_effect(f: impl FnMut() + 'static) {
    let f: EffectFn = Rc::new(RefCell::new(Box::new(f)));
    let id = with_rt(|rt| rt.alloc(None, Some(f)));
    with_rt(|rt| rt.run_effect(id));
}

/// Runs `f` without subscribing the current effect to the signals it reads.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let prev = with_rt(|rt| rt.observer.replace(None));
    let out = f();
    with_rt(|rt| rt.observer.set(prev));
    out
}

/// A reactive value. `Copy`, so closures can capture it with `move`.
///
/// ```
/// use rusty::prelude::*;
/// let count = signal(1);
/// count.update(|n| *n += 1);
/// assert_eq!(count.get(), 2);
/// ```
pub struct Signal<T> {
    id: NodeId,
    _t: PhantomData<fn() -> T>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Signal<T> {}

impl<T> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signal")
            .field("id", &self.id.index)
            .finish()
    }
}

/// Creates a [`Signal`] holding `value`.
///
/// While a component renders, this is a hook: the first render creates the signal, later
/// renders return the same one (and ignore `value`), like [`use_state`](crate::use_state).
pub fn signal<T: 'static>(value: T) -> Signal<T> {
    if crate::fiber::in_render() {
        return *crate::fiber::hook("signal", move || (signal_unhooked(value), None));
    }
    signal_unhooked(value)
}

/// A new signal, never a hook.
pub(crate) fn signal_unhooked<T: 'static>(value: T) -> Signal<T> {
    let value: Value = Rc::new(RefCell::new(Box::new(value)));
    Signal {
        id: with_rt(|rt| rt.alloc(Some(value), None)),
        _t: PhantomData,
    }
}

impl<T: 'static> Signal<T> {
    /// The current value (subscribes the running effect).
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// The current value without subscribing.
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        untrack(|| self.get())
    }

    /// Calls `f` with a reference to the value (subscribes the running effect).
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let value = with_rt(|rt| {
            rt.track(self.id);
            rt.value(self.id)
        });
        let borrowed = value.try_borrow().unwrap_or_else(|_| {
            panic!("[RUSTY-H006] a signal was read while it is being updated (inside its own update())")
        });
        f(borrowed
            .downcast_ref::<T>()
            .expect("rusty: signal type mismatch"))
    }

    /// Calls `f` with the value without subscribing; `None` once the signal is disposed.
    pub(crate) fn try_with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        let value = with_rt(|rt| {
            let nodes = rt.nodes.borrow();
            get(&nodes, self.id).and_then(|n| n.value.clone())
        })?;
        let borrowed = value.try_borrow().ok()?;
        borrowed.downcast_ref::<T>().map(f)
    }

    /// Changes the value in place, re-running its readers when `notify`. Returns `false`
    /// (and does nothing) once the signal is disposed: a setter kept by a timer after its
    /// component unmounted must not crash the page.
    pub(crate) fn try_update(&self, notify: bool, f: impl FnOnce(&mut T)) -> bool {
        let value = with_rt(|rt| {
            let nodes = rt.nodes.borrow();
            get(&nodes, self.id).and_then(|n| n.value.clone())
        });
        let Some(value) = value else {
            return false;
        };
        {
            let mut borrowed = value.try_borrow_mut().unwrap_or_else(|_| {
                panic!(
                    "[RUSTY-H006] a signal was written while it is being read or updated \
                     (inside its own with() or update()); read the value first, then set it"
                )
            });
            match borrowed.downcast_mut::<T>() {
                Some(v) => f(v),
                None => return false,
            }
        }
        if notify {
            with_rt(|rt| rt.notify(self.id));
        }
        true
    }

    /// Replaces the value and re-runs everything that read it.
    pub fn set(&self, value: T) {
        self.update(|v| *v = value);
    }

    /// Changes the value in place and re-runs everything that read it.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let value = with_rt(|rt| rt.value(self.id));
        {
            let mut borrowed = value.try_borrow_mut().unwrap_or_else(|_| {
                panic!(
                    "[RUSTY-H006] a signal was written while it is being read or updated \
                     (inside its own with() or update()); read the value first, then set it"
                )
            });
            f(borrowed
                .downcast_mut::<T>()
                .expect("rusty: signal type mismatch"));
        }
        with_rt(|rt| rt.notify(self.id));
    }
}

/// A derived value, recomputed when the signals it reads change. Read-only.
///
/// ```
/// use rusty::prelude::*;
/// let count = signal(2);
/// let double = memo(move || count.get() * 2);
/// count.set(5);
/// assert_eq!(double.get(), 10);
/// ```
pub struct Memo<T> {
    signal: Signal<T>,
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Memo<T> {}

impl<T> fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Memo")
            .field("id", &self.signal.id.index)
            .finish()
    }
}

/// Creates a [`Memo`]: `f` runs now and again whenever a signal it read changes.
/// Readers are only notified when the result differs (`PartialEq`).
///
/// While a component renders, this is a hook (the first render's `f` is kept). In new code
/// prefer [`use_memo`](crate::use_memo) with explicit dependencies.
pub fn memo<T: Clone + PartialEq + 'static>(f: impl Fn() -> T + 'static) -> Memo<T> {
    if crate::fiber::in_render() {
        return *crate::fiber::hook("memo", move || (memo_unhooked(f), None));
    }
    memo_unhooked(f)
}

fn memo_unhooked<T: Clone + PartialEq + 'static>(f: impl Fn() -> T + 'static) -> Memo<T> {
    let slot: Rc<Cell<Option<Signal<T>>>> = Rc::new(Cell::new(None));
    let inner = slot.clone();
    // The memo's value must outlive its effect's re-runs, so it is created under the
    // current owner (not under the effect, which disposes what it owns on every run).
    let owner = with_rt(|rt| rt.owner.get());
    render_effect(move || {
        let value = f();
        match inner.get() {
            None => {
                let signal = with_rt(|rt| {
                    let prev = rt.owner.replace(owner);
                    let s = signal_unhooked(value);
                    rt.owner.set(prev);
                    s
                });
                inner.set(Some(signal));
            }
            Some(signal) => {
                if untrack(|| signal.with(|old| *old != value)) {
                    signal.set(value);
                }
            }
        }
    });
    Memo {
        signal: slot.get().expect("memo computed its first value"),
    }
}

impl<T: 'static> Memo<T> {
    /// The current value (subscribes the running effect).
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.signal.get()
    }

    /// Calls `f` with a reference to the value (subscribes the running effect).
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.signal.with(f)
    }

    /// The current value without subscribing.
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.signal.get_untracked()
    }
}

/// Runs `f` in the browser now and again whenever a signal it read changes.
///
/// Effects are for side effects (logging, `localStorage`, timers through `web-sys`).
/// They never run on the server, where islands render once.
///
/// While a component renders, this is a hook: the first render's effect starts once the
/// component is on the page, then follows its signals; later renders' closures are
/// dropped. In new code prefer [`use_effect`](crate::use_effect) with explicit dependencies.
pub fn effect(f: impl FnMut() + 'static) {
    if crate::fiber::in_render() {
        crate::fiber::reactive_effect_hook(Box::new(f));
        return;
    }
    #[cfg(feature = "hydrate")]
    render_effect(f);
    #[cfg(not(feature = "hydrate"))]
    drop(f);
}
