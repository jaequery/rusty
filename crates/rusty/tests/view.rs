//! Tests for the `view!` macro, `#[component]` and HTML escaping.

use rusty::prelude::*;
use rusty::{escape, AttrValue};

#[test]
fn elements_attributes_and_text() {
    let v = view! { <div class="box" id="main"><p>"Hello, world"</p></div> };
    assert_eq!(
        v.as_str(),
        r#"<div class="box" id="main"><p>Hello, world</p></div>"#
    );
}

#[test]
fn whitespace_is_exactly_what_is_quoted() {
    let name = "Ada";
    let v = view! { <p>"Hi " {name} ", welcome."</p> };
    assert_eq!(v.as_str(), "<p>Hi Ada, welcome.</p>");
}

#[test]
fn text_and_expressions_are_escaped() {
    let evil = "<script>alert('x')</script>";
    let v = view! { <p title={evil}>"a < b & c" {evil}</p> };
    assert_eq!(
        v.as_str(),
        "<p title=\"&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;\">a &lt; b &amp; c&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;</p>"
    );
}

#[test]
fn static_attribute_values_are_escaped() {
    let v = view! { <a href="/?a=1&b=\"2\"">"x"</a> };
    assert_eq!(v.as_str(), "<a href=\"/?a=1&amp;b=&quot;2&quot;\">x</a>");
}

#[test]
fn raw_is_the_explicit_escape_hatch() {
    let svg = raw("<svg><path d=\"M0 0\"/></svg>");
    let v = view! { <i>{svg}</i> };
    assert_eq!(v.as_str(), "<i><svg><path d=\"M0 0\"/></svg></i>");
}

#[test]
fn escape_function() {
    assert_eq!(escape("plain"), "plain");
    assert_eq!(
        escape(r#"<a href="x">&'"#),
        "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
    );
}

#[test]
fn hyphenated_keyword_and_boolean_attributes() {
    let open = true;
    let closed = false;
    let v = view! {
        <details open={open} hidden={closed} data-id=7 aria-label="menu"><summary>"s"</summary></details>
        <label for="x" class="c">"l"</label>
        <input type="checkbox" checked disabled=false />
        <svg viewBox="0 0 10 10" stroke-width="2" xlink:href="#a"><path d="M0 0" /></svg>
    };
    assert_eq!(
        v.as_str(),
        "<details open data-id=\"7\" aria-label=\"menu\"><summary>s</summary></details>\
         <label for=\"x\" class=\"c\">l</label>\
         <input type=\"checkbox\" checked>\
         <svg viewBox=\"0 0 10 10\" stroke-width=\"2\" xlink:href=\"#a\"><path d=\"M0 0\"></path></svg>"
    );
}

#[test]
fn optional_and_numeric_attributes() {
    let none: Option<&str> = None;
    let some = Some("yes");
    let width = 640u32;
    let v = view! { <img src="/a.png" alt={none} title={some} width={width} /> };
    assert_eq!(
        v.as_str(),
        "<img src=\"/a.png\" title=\"yes\" width=\"640\">"
    );
}

#[test]
fn void_elements_without_slash() {
    let v = view! { <p>"a"<br>"b"</p> };
    assert_eq!(v.as_str(), "<p>a<br>b</p>");
}

#[test]
fn iterators_and_for_loops() {
    let items = ["a", "<b>"];
    let mapped = view! { <ul>{items.iter().map(|i| view! { <li>{*i}</li> })}</ul> };
    assert_eq!(mapped.as_str(), "<ul><li>a</li><li>&lt;b&gt;</li></ul>");

    let looped = view! {
        <ol>
            for (n, item) in items.iter().enumerate() {
                <li value={n + 1}>{*item}</li>
            }
        </ol>
    };
    assert_eq!(
        looped.as_str(),
        "<ol><li value=\"1\">a</li><li value=\"2\">&lt;b&gt;</li></ol>"
    );

    let collected: View = (1..=3).map(|n| view! { <b>{n}</b> }).collect();
    assert_eq!(collected.as_str(), "<b>1</b><b>2</b><b>3</b>");
}

#[test]
fn conditionals() {
    let render = |n: i32, user: Option<&str>| {
        view! {
            if n > 1 {
                <p>"many"</p>
            } else if n == 1 {
                <p>"one"</p>
            } else {
                <p>"none"</p>
            }
            if let Some(name) = user {
                <span>{name}</span>
            }
            {if n == 0 { view! { <em>"zero"</em> } } else { View::empty() }}
        }
    };
    assert_eq!(render(5, None).as_str(), "<p>many</p>");
    assert_eq!(
        render(1, Some("ada")).as_str(),
        "<p>one</p><span>ada</span>"
    );
    assert_eq!(render(0, None).as_str(), "<p>none</p><em>zero</em>");
}

#[test]
fn option_and_numbers_render() {
    let missing: Option<String> = None;
    let v = view! { <p>{missing}{Some("x")}{3.5f64}{-2i32}</p> };
    assert_eq!(v.as_str(), "<p>x3.5-2</p>");
}

#[test]
fn block_expressions() {
    let v = view! { <p>{ let x = 2; x * 21 }</p> };
    assert_eq!(v.as_str(), "<p>42</p>");
}

#[test]
fn fragments_doctype_and_multiple_roots() {
    let v = view! { <!DOCTYPE html><>"a"<b>"b"</b></>"c" };
    assert_eq!(v.as_str(), "<!DOCTYPE html>a<b>b</b>c");
}

#[test]
fn style_and_script_text_is_not_escaped() {
    let v = view! { <style>"a > b { color: red }"</style><script>"if (a < b) {}"</script> };
    assert_eq!(
        v.as_str(),
        "<style>a > b { color: red }</style><script>if (a < b) {}</script>"
    );
}

mod ui {
    use rusty::prelude::*;

    pub struct Post {
        pub title: String,
        pub slug: String,
    }

    #[component]
    pub fn Posts(list: Vec<Post>) -> View {
        view! {
            <ul>
                for post in list.iter() {
                    <li><a href={format!("/blog/{}", post.slug)}>{&post.title}</a></li>
                }
            </ul>
        }
    }

    #[component]
    pub fn Card(title: String, highlighted: bool, children: View) -> View {
        view! {
            <section class={if highlighted { "card hi" } else { "card" }}>
                <h2>{title}</h2>
                {children}
            </section>
        }
    }

    #[component]
    pub fn Footer() -> View {
        view! { <footer>"bye"</footer> }
    }
}

#[test]
fn components_props_and_children() {
    use ui::{Card, Footer, Post, Posts};
    let posts = vec![
        Post {
            title: "Hello".into(),
            slug: "hello".into(),
        },
        Post {
            title: "A & B".into(),
            slug: "a-b".into(),
        },
    ];
    let v = view! {
        <Posts list=posts />
        <Card title="News" highlighted>
            <p>"inside"</p>
        </Card>
        <ui::Card title={String::from("Plain")} highlighted=false>"text"</ui::Card>
        <Footer />
    };
    assert_eq!(
        v.as_str(),
        "<ul><li><a href=\"/blog/hello\">Hello</a></li><li><a href=\"/blog/a-b\">A &amp; B</a></li></ul>\
         <section class=\"card hi\"><h2>News</h2><p>inside</p></section>\
         <section class=\"card\"><h2>Plain</h2>text</section>\
         <footer>bye</footer>"
    );
}

#[test]
fn attr_value_trait_is_public() {
    let mut buf = String::new();
    "x".write_attr(" data-a", &mut buf);
    true.write_attr(" b", &mut buf);
    assert_eq!(buf, " data-a=\"x\" b");
}

#[test]
fn views_into_responses() {
    let res = view! { <p>"hi"</p> }.into_response();
    assert_eq!(res.status_code(), 200);
    assert_eq!(res.body_text(), "<p>hi</p>");
}

#[test]
fn keys_render_nothing_outside_islands() {
    // `key=` drives keyed reconciliation inside islands (`data-rk`); a server page has
    // nothing to reconcile, so it renders no attribute, on elements or components.
    #[component]
    fn Tag(name: String) -> View {
        view! { <b>{name}</b> }
    }
    let rows = [(1, "a"), (2, "b")];
    let v = view! {
        <ul>
            for (id, label) in rows.iter() {
                <li key={id}>{*label}</li>
            }
        </ul>
        for (id, label) in rows.iter() {
            <Tag key={id} name={label.to_string()} />
        }
        <i key="static">"x"</i>
    };
    assert_eq!(
        v.as_str(),
        "<ul><li>a</li><li>b</li></ul><b>a</b><b>b</b><i>x</i>"
    );
}
