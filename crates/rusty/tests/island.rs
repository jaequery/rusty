//! Islands on the server: prop serialization and hydration markers.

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
         <button data-rh=\"0\">-</button>\
         <output><!--rh:1-->0<!--/rh--></output>\
         <button data-rh=\"2\" class=\"flat\">+</button>\
         </div></rusty-island>"
    );
}

#[test]
fn markers_number_components_inside_an_island_in_render_order() {
    let html = view! { <WithComponent n=2 /> }.into_string();
    assert!(
        html.contains(
            "<p data-rh=\"0\"><!--rh:1-->2<!--/rh--></p>\
             <span data-rh=\"2\" title=\"a\">label</span>\
             <i><!--rh:3-->4<!--/rh--></i>"
        ),
        "{html}"
    );
}

#[test]
fn each_island_numbers_its_markers_from_zero() {
    let html = view! { <div><Counter start=1 /><Counter start=2 /></div> }.into_string();
    assert_eq!(html.matches("data-rh=\"0\"").count(), 2, "{html}");
    assert_eq!(html.matches("<!--rh:1-->").count(), 2, "{html}");
    assert!(html.contains("<!--rh:1-->1<!--/rh-->") && html.contains("<!--rh:1-->2<!--/rh-->"));
}

#[test]
fn no_markers_or_handlers_outside_islands() {
    let n = signal(5);
    let html = view! {
        <button on:click={move |_| n.set(0)} class={move || "x"}>{n}" "{move || n.get() + 1}</button>
    }
    .into_string();
    assert_eq!(html, "<button class=\"x\">5 6</button>");
}
