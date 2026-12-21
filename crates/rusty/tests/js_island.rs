//! JS islands: the `<rusty-js>` element, prop serialization and escaping.

use rusty::prelude::*;

#[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
struct Data {
    label: String,
    values: Vec<f64>,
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
fn props_are_serialized_and_escaped_like_island_props() {
    let data = Data {
        label: "</rusty-js><script>alert('x')</script> & \"q\"".into(),
        values: vec![1.5, 2.0],
    };
    let html = view! { <JsIsland module="chart" props={&data} /> }.into_string();
    assert!(
        html.starts_with("<rusty-js data-module=\"chart\" data-props=\""),
        "{html}"
    );
    assert!(
        html.ends_with(" style=\"display:block\"></rusty-js>"),
        "{html}"
    );
    // No raw markup leaks out of the attribute.
    assert!(!html.contains("<script>"), "{html}");
    assert!(!html.contains("'x'"), "{html}");
    assert_eq!(html.matches("</rusty-js>").count(), 1, "{html}");
    let back: Data = rusty::serde_json::from_str(&attribute(&html, "data-props")).unwrap();
    assert_eq!(back, data);
}

#[test]
fn module_class_and_fallback_children_are_rendered_and_escaped() {
    let module = String::from("a\"b");
    let html = view! {
        <JsIsland module={module} class="h-64 \"x\"">
            <p>"Loading " {"<chart>"}</p>
        </JsIsland>
    }
    .into_string();
    assert_eq!(
        html,
        "<rusty-js data-module=\"a&quot;b\" data-props=\"null\" class=\"h-64 &quot;x&quot;\" style=\"display:block\"><p>Loading &lt;chart&gt;</p></rusty-js>"
    );
}

#[test]
fn builder_matches_the_view_syntax() {
    let built = JsIsland::new("map", &[1, 2])
        .class("w-full")
        .children(view! { <i>"x"</i> })
        .into_view()
        .into_string();
    let macro_html =
        view! { <JsIsland module="map" props={[1, 2]} class="w-full"><i>"x"</i></JsIsland> }
            .into_string();
    assert_eq!(built, macro_html);
}

#[test]
#[should_panic(expected = "RUSTY-E058")]
fn props_that_are_not_json_panic_with_a_code() {
    let mut map = std::collections::HashMap::new();
    map.insert((1, 2), "tuple keys are not JSON");
    let _ = JsIsland::new("chart", &map);
}
