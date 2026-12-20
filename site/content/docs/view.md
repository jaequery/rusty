# view! and components

`view!` is a JSX-like macro that compiles markup to Rust at build time. Output is HTML-escaped by default, and errors point at your exact tokens with a `RUSTY-V0xx` code.

## Syntax

```rust
use rusty::prelude::*;

view! {
    <section class="card" data-id={post.id}>
        <h2>{&post.title}</h2>                              // {expr}: escaped
        <p>"Text is always quoted. " {count} " items"</p>   // whitespace is exactly what is quoted
        <input type="checkbox" checked disabled={!editable} /> // boolean attributes
        <a href={format!("/blog/{}", post.slug)}>"Read"</a>
        {raw(trusted_svg)}                                  // raw(): the only way to skip escaping
        if posts.is_empty() {
            <p>"No posts yet."</p>
        } else if let Some(first) = posts.first() {
            <p>{&first.title}</p>
        }
        for post in posts.iter() {
            <li>{&post.title}</li>
        }
        {items.iter().map(|i| view! { <li>{i}</li> })}       // iterators of views
        <Card title="Hello" highlighted>                    // a component, with children
            <p>"body"</p>
        </Card>
        <>"fragments"</>
    </section>
}
```

## Rules

- **Text must be in quotes.** `<p>Hello</p>` is a compile error (`RUSTY-V002`); write `<p>"Hello"</p>`.
- `{expr}` accepts `View`, `String`, `&str`, numbers, `char`, `Option<T>`, `Vec<T>` and iterator adapters. Everything except `View` is HTML-escaped.
- Attribute values: `"literal"`, a number, `true`/`false`, a variable name, or `{expression}`. `Option` values render only when `Some`; `bool` values render a bare attribute when `true`.
- Text inside `<style>` and `<script>` is not escaped. Prefer Tailwind classes.
- Void elements (`<br>`, `<img>`, `<input>`, `<meta>`, `<link>`) need no closing tag.
- Closing tags must match (`RUSTY-V005`).

## Escaping

Everything you interpolate is escaped, so user input can never inject markup. `raw()` is the one escape hatch: use it only for HTML you produced yourself. This site uses it once, for the Markdown it renders from its own committed `content/` files.

## Components

```rust
use rusty::prelude::*;

#[component]
pub fn Card(title: String, highlighted: bool, children: View) -> View {
    view! {
        <section class={if highlighted { "card hi" } else { "card" }}>
            <h2>{title}</h2>
            {children}
        </section>
    }
}
```

Every argument is a prop. Props go through `Into`, so `title="Hello"` works for a `String`. A `children: View` argument accepts nested markup. Components are synchronous: load data in the page, then pass it down.

## Class names

Tailwind finds class names by reading your source, so they must appear literally. Choose between complete strings with `if` or `match`; never build a class by concatenating fragments.
