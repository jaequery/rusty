//! Islands: prop serialization, hydration markers, and the React-style component model
//! (re-renders, hooks, batching, keys, hook-order errors) through a native test root that
//! re-renders and runs effects the way the browser does.

use std::cell::RefCell;

use rusty::__private::TestIsland;
use rusty::prelude::*;

#[island]
fn Counter(start: i32) -> View {
    let count = signal(start);
    view! {
        <div class="counter">
            <button on:click={move |_| count.update(|n| *n -= 1)}>"-"</button>
            <output>{count}</output>
            <button class={move || if count.get() > 0 { "up" } else { "flat" }} on:click={move |_| count.update(|n| *n += 1)}>"+"</button>
        </div>
    }
}

#[derive(Clone, Debug, PartialEq, rusty::serde::Serialize, rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
struct Item {
    id: u32,
    label: String,
}

#[island]
fn Props(title: String, items: Vec<Item>, note: Option<String>) -> View {
    view! { <h2>{title}</h2><p>{items.len()} {note}</p> }
}

#[component]
fn Label(text: String) -> View {
    view! { <span title={move || text.clone()}>"label"</span> }
}

#[island]
fn WithComponent(n: i32) -> View {
    let n = signal(n);
    view! { <p on:click={move |_| n.set(0)}>{n}</p><Label text="a" /><i>{move || n.get() * 2}</i> }
}

fn attribute(html: &str, name: &str) -> String {
    let start = html.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
    let end = start + html[start..].find('"').unwrap();
    html[start..end]
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(s: impl Into<String>) {
    LOG.with(|l| l.borrow_mut().push(s.into()));
}

fn take_log() -> Vec<String> {
    LOG.with(|l| l.take())
}

// ---------------------------------------------------------------- server HTML

#[test]
fn props_are_serialized_into_the_wrapper_and_escaped() {
    let items = vec![
        Item {
            id: 1,
            label: "a \"quoted\" <b>tag</b> & 'apostrophe'".into(),
        },
        Item {
            id: 2,
            label: "</rusty-island><script>".into(),
        },
    ];
    let html =
        view! { <Props title="Hi" items={items.clone()} note={None::<String>} /> }.into_string();

    assert!(
        html.starts_with("<rusty-island data-island=\"Props\" data-props=\""),
        "{html}"
    );
    assert!(html.ends_with("</rusty-island>"), "{html}");
    // The JSON is attribute-escaped: no raw tags leak out of data-props.
    assert!(!html.contains("</rusty-island><script>"), "{html}");

    // The browser reads the props back from the attribute.
    let json = attribute(&html, "data-props");
    let value: rusty::serde_json::Value = rusty::serde_json::from_str(&json).unwrap();
    assert_eq!(value["title"], "Hi");
    assert_eq!(value["items"][1]["label"], "</rusty-island><script>");
    assert!(value["note"].is_null());
    let back: Props = rusty::serde_json::from_str(&json).unwrap();
    assert_eq!(back.title, "Hi");
    assert_eq!(back.items, items);
    assert_eq!(back.note, None);
}

#[test]
fn props_round_trip_through_the_island_struct() {
    let html = view! { <Counter start=-3 /> }.into_string();
    let json = attribute(&html, "data-props");
    assert_eq!(json, r#"{"start":-3}"#);
    let back: Counter = rusty::serde_json::from_str(&json).unwrap();
    assert_eq!(back.start, -3);
}

#[test]
fn hydration_markers_are_deterministic() {
    let first = view! { <Counter start=0 /> }.into_string();
    let second = view! { <Counter start=0 /> }.into_string();
    assert_eq!(first, second);
    assert_eq!(
        first,
        "<rusty-island data-island=\"Counter\" data-props=\"{&quot;start&quot;:0}\" style=\"display:contents\">\
         <div class=\"counter\">\
         <button data-rh=\"0.0\">-</button>\
         <output>0</output>\
         <button class=\"flat\" data-rh=\"0.1\">+</button>\
         </div></rusty-island>"
    );
}

#[test]
fn components_inside_an_island_get_region_markers() {
    let html = view! { <WithComponent n=2 /> }.into_string();
    assert!(
        html.contains(
            "<p data-rh=\"0.0\">2</p>\
             <!--rc:1--><span title=\"a\">label</span><!--/rc:1-->\
             <i>4</i>"
        ),
        "{html}"
    );
}

#[test]
fn each_island_numbers_its_markers_from_zero() {
    let html = view! { <div><Counter start=1 /><Counter start=2 /></div> }.into_string();
    assert_eq!(html.matches("data-rh=\"0.0\"").count(), 2, "{html}");
    assert_eq!(html.matches("data-rh=\"0.1\"").count(), 2, "{html}");
    assert!(html.contains("<output>1</output>") && html.contains("<output>2</output>"));
}

#[test]
fn no_markers_keys_or_handlers_outside_islands() {
    let n = signal(5);
    let html = view! {
        <button on:click={move |_| n.set(0)} class={move || "x"} key="k">{n}" "{move || n.get() + 1}</button>
        <Label key=1 text="t" />
    }
    .into_string();
    assert_eq!(
        html,
        "<button class=\"x\">5 6</button><span title=\"t\">label</span>"
    );
}

// ---------------------------------------------------------------- re-renders and hooks

#[island]
fn Big(start: i32) -> View {
    let (count, set_count) = use_state(start);
    let renders = use_ref(0);
    renders.with_mut(|n| *n += 1);
    let label = if count > 9 { "big" } else { "small" };
    view! {
        <p>{count}" is "{label}</p>
        <button on:click={move |_| set_count.set(count + 1)}>"+1"</button>
        <button on:click={move |_| { set_count.update(|n| n + 1); set_count.update(|n| n + 1); }}>"+2"</button>
        <i>{renders.get()}</i>
    }
}

#[test]
fn plain_rust_in_the_body_updates_on_rerender() {
    let island = TestIsland::new(Big { start: 8 });
    assert!(
        island.html().contains("<p>8 is small</p>"),
        "{}",
        island.html()
    );
    assert!(island.fire("0.0", "click"));
    island.flush();
    assert!(
        island.html().contains("<p>9 is small</p>"),
        "{}",
        island.html()
    );
    island.fire("0.0", "click");
    island.flush();
    assert!(
        island.html().contains("<p>10 is big</p>"),
        "{}",
        island.html()
    );
    assert!(island.html().contains("<i>3</i>"), "{}", island.html());
}

#[test]
fn several_updates_in_one_handler_render_once() {
    let island = TestIsland::new(Big { start: 0 });
    island.fire("0.1", "click");
    island.flush();
    // Both functional updates applied, in one re-render.
    assert!(
        island.html().contains("<p>2 is small</p>"),
        "{}",
        island.html()
    );
    assert!(island.html().contains("<i>2</i>"), "{}", island.html());
    // Handlers fired back to back before a flush are batched too. Both read `count` from
    // the same render, so `set(count + 1)` twice makes 3, as in React.
    island.fire("0.0", "click");
    island.fire("0.0", "click");
    island.flush();
    assert!(island.html().contains("<i>3</i>"), "{}", island.html());
    assert!(
        island.html().contains("<p>3 is small</p>"),
        "{}",
        island.html()
    );
}

#[island]
fn Effects(start: i32) -> View {
    let (count, set_count) = use_state(start);
    let (other, set_other) = use_state(0);
    use_effect((count,), move || {
        log(format!("run {count}"));
        move || log(format!("cleanup {count}"))
    });
    use_effect(Mount, || log("mounted"));
    use_effect((), move || log(format!("every {count} {other}")));
    let doubled = use_memo((count,), move || {
        log(format!("memo {count}"));
        count * 2
    });
    view! {
        <b>{doubled}</b>
        <button on:click={move |_| set_count.update(|n| n + 1)}>"count"</button>
        <button on:click={move |_| set_other.update(|n| n + 1)}>"other"</button>
    }
}

#[test]
fn effects_run_after_render_with_cleanups_and_deps() {
    let island = TestIsland::new(Effects { start: 1 });
    assert_eq!(
        take_log(),
        ["memo 1", "run 1", "mounted", "every 1 0"],
        "mount: effects after the render"
    );
    island.fire("0.1", "click");
    island.flush();
    // `count` unchanged: no cleanup, no re-run, memo cached.
    assert_eq!(take_log(), ["every 1 1"]);
    island.fire("0.0", "click");
    island.flush();
    assert_eq!(take_log(), ["memo 2", "cleanup 1", "run 2", "every 2 1"]);
    assert!(island.html().contains("<b>4</b>"));
    drop(island);
    assert_eq!(take_log(), ["cleanup 2"], "unmount runs the cleanup");
}

#[test]
fn effects_never_run_on_the_server() {
    let html = view! { <Effects start=3 /> }.into_string();
    assert!(html.contains("<b>6</b>"), "{html}");
    assert_eq!(take_log(), ["memo 3"]);
}

#[derive(Debug)]
enum Action {
    Add(i32),
    Reset,
}

#[island]
fn Reducer(start: i32) -> View {
    let (total, dispatch) = use_reducer(
        |n: &i32, a: Action| match a {
            Action::Add(x) => n + x,
            Action::Reset => 0,
        },
        start,
    );
    view! {
        <p>{total}</p>
        <button on:click={move |_| dispatch.dispatch(Action::Add(5))}>"+5"</button>
        <button on:click={move |_| dispatch.dispatch(Action::Reset)}>"reset"</button>
    }
}

#[test]
fn use_reducer_applies_actions() {
    let island = TestIsland::new(Reducer { start: 1 });
    island.fire("0.0", "click");
    island.fire("0.0", "click");
    island.flush();
    assert!(island.html().contains("<p>11</p>"), "{}", island.html());
    island.fire("0.1", "click");
    island.flush();
    assert!(island.html().contains("<p>0</p>"), "{}", island.html());
}

// ---------------------------------------------------------------- components and keys

#[component]
fn Row(id: u32, label: String) -> View {
    let (clicks, set_clicks) = use_state(0);
    view! {
        <li key={id}>
            {label}": "{clicks}
            <button on:click={move |_| set_clicks.update(|n| n + 1)}>"click"</button>
        </li>
    }
}

#[island]
fn List(items: Vec<Item>) -> View {
    let (items, set_items) = use_state(items);
    let renders = use_ref(0);
    renders.with_mut(|n| *n += 1);
    let reversed: Vec<Item> = items.iter().rev().cloned().collect();
    view! {
        <ul>
            for item in items.iter() {
                <Row key={item.id} id={item.id} label={item.label.clone()} />
            }
        </ul>
        <button on:click={move |_| set_items.set(reversed.clone())}>"reverse"</button>
        <em>{renders.get()}</em>
    }
}

fn items(labels: &[&str]) -> Vec<Item> {
    labels
        .iter()
        .enumerate()
        .map(|(i, l)| Item {
            id: i as u32,
            label: l.to_string(),
        })
        .collect()
}

#[test]
fn keyed_components_keep_their_state_when_reordered() {
    let island = TestIsland::new(List {
        items: items(&["a", "b", "c"]),
    });
    let html = island.html();
    assert!(
        html.contains("<!--rc:1--><li data-rk=\"0\">a: 0<button data-rh=\"1.0\">click</button></li><!--/rc:1-->"),
        "{html}"
    );
    // Click "b" twice: only that row re-renders, not the list.
    island.fire("2.0", "click");
    island.fire("2.0", "click");
    island.flush();
    let html = island.html();
    assert!(html.contains("b: 2"), "{html}");
    assert!(
        html.contains("<em>1</em>"),
        "the list did not re-render: {html}"
    );
    // Reverse: "b" keeps its count because its key (and fiber) moved with it.
    island.fire("0.0", "click");
    island.flush();
    let html = island.html();
    let (c, b, a) = (
        html.find("c: 0").unwrap(),
        html.find("b: 2").unwrap(),
        html.find("a: 0").unwrap(),
    );
    assert!(c < b && b < a, "{html}");
    assert!(html.contains("<em>2</em>"), "{html}");
}

#[island]
fn Conditional(flag: bool) -> View {
    let (on, set_on) = use_state(flag);
    if on {
        let _ = use_state("extra");
    }
    let (n, _) = use_state(7);
    view! { <p on:click={move |_| set_on.set(!on)}>{n}</p> }
}

#[test]
fn a_conditional_hook_logs_rusty_h009() {
    let _ = TestIsland::errors();
    let island = TestIsland::new(Conditional { flag: false });
    assert!(TestIsland::errors().is_empty());
    island.fire("0.0", "click");
    island.flush();
    let errors = TestIsland::errors();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("[RUSTY-H009] component <Conditional>"),
        "{errors:?}"
    );
    // The island still renders (the mismatched slot starts over, no wrong-type read).
    assert!(
        island.html().contains("<p data-rh=\"0.0\">7</p>"),
        "{}",
        island.html()
    );
}

#[test]
#[should_panic(expected = "[RUSTY-H010]")]
fn hooks_outside_a_render_panic_with_rusty_h010() {
    let _ = use_state(0);
}

#[island]
fn Loop(n: i32) -> View {
    let (count, set_count) = use_state(n);
    use_effect((), move || set_count.set(count + 1));
    view! { <p>{count}</p> }
}

#[test]
fn an_effect_that_always_sets_state_stops_with_rusty_h011() {
    let _ = TestIsland::errors();
    let _island = TestIsland::new(Loop { n: 0 });
    let errors = TestIsland::errors();
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("[RUSTY-H011]") && e.contains("<Loop>")),
        "{errors:?}"
    );
}

// ---------------------------------------------------------------- signals still work

#[test]
fn signal_islands_still_update() {
    let island = TestIsland::new(Counter { start: 0 });
    island.fire("0.1", "click");
    island.fire("0.1", "click");
    island.flush();
    assert!(
        island.html().contains("<output>2</output>"),
        "{}",
        island.html()
    );
    assert!(island.html().contains("class=\"up\""), "{}", island.html());
    island.fire("0.0", "click");
    island.flush();
    assert!(
        island.html().contains("<output>1</output>"),
        "{}",
        island.html()
    );
}

#[island]
fn SignalEffects(start: i32) -> View {
    let count = signal(start);
    let parity = memo(move || count.get() % 2 == 0);
    effect(move || log(format!("effect {}", count.get())));
    view! {
        <span>{move || if parity.get() { "even" } else { "odd" }}</span>
        <button on:click={move |_| count.update(|n| *n += 1)}>"+"</button>
    }
}

#[test]
fn signal_memo_and_effect_are_hooks_inside_a_render() {
    let island = TestIsland::new(SignalEffects { start: 0 });
    assert_eq!(take_log(), ["effect 0"]);
    island.fire("0.0", "click");
    island.flush();
    // Same signal across renders (not reset to `start`), the effect follows it once.
    assert!(
        island.html().contains("<span>odd</span>"),
        "{}",
        island.html()
    );
    assert_eq!(take_log(), ["effect 1"]);
    island.fire("0.0", "click");
    island.flush();
    assert!(
        island.html().contains("<span>even</span>"),
        "{}",
        island.html()
    );
}

// ---------------------------------------------------------------- props that do not clone

struct Opaque(i32);

#[component]
fn NoClone(value: Opaque) -> View {
    let (n, set_n) = use_state(value.0);
    view! { <s on:click={move |_| set_n.update(|n| n + 1)}>{n}</s> }
}

#[island]
fn Parent(start: i32) -> View {
    let renders = use_ref(0);
    renders.with_mut(|n| *n += 1);
    view! { <NoClone value={Opaque(start)} /><u>{renders.get()}</u> }
}

#[test]
fn a_child_without_clone_props_rerenders_through_its_parent() {
    let island = TestIsland::new(Parent { start: 5 });
    island.fire("1.0", "click");
    island.flush();
    let html = island.html();
    // The child kept its state (hooks by fiber), the parent re-rendered it.
    assert!(html.contains(">6</s>"), "{html}");
    assert!(html.contains("<u>2</u>"), "{html}");
}

// ---------------------------------------------------------------- children stay live

#[component]
fn Card(children: View) -> View {
    let (open, set_open) = use_state(true);
    view! { <section on:click={move |_| set_open.set(!open)}>{if open { children } else { View::empty() }}</section> }
}

#[component]
fn Count() -> View {
    let (n, set_n) = use_state(0);
    view! { <b on:click={move |_| set_n.update(|n| n + 1)}>{n}</b> }
}

#[island]
fn WithChildren(n: i32) -> View {
    let _ = n;
    view! { <Card><Count /></Card> }
}

#[test]
fn a_component_with_children_rerenders_through_its_parent() {
    let island = TestIsland::new(WithChildren { n: 0 });
    let html = island.html();
    // Count is rendered by the island (it is part of Card's children).
    let count = html
        .split("<b data-rh=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    let card = html
        .split("<section data-rh=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    for _ in 0..3 {
        island.fire(&count, "click");
    }
    island.flush();
    assert!(island.html().contains(">3</b>"), "{}", island.html());
    // Toggling Card twice must not bring back a stale copy of its children.
    island.fire(&card, "click");
    island.flush();
    island.fire(&card, "click");
    island.flush();
    assert!(island.html().contains(">3</b>"), "{}", island.html());
}
