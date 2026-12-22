//! Islands: interactive components. This file is compiled twice: into the server binary
//! (which renders the HTML) and to WebAssembly for the browser (which hydrates it).
//! See AGENTS.md › Islands. Only pages that render an island load any JavaScript.
//!
//! Islands work like React components: the function runs again whenever its state changes
//! (`use_state`), and the page is patched to match. Plain `if`, `for` and `let` in the body
//! are fine: they run on every render.

use rusty::prelude::*;

/// A counter that starts at `start`. Used by app/counter/page.rs.
#[island]
pub fn Counter(start: i32) -> View {
    let (count, set_count) = use_state(start);
    // Plain Rust: recomputed on every render.
    let size = if count > 9 { "big" } else { "small" };
    view! {
        <div class="inline-flex items-center gap-4 self-start rounded-2xl border border-line bg-panel p-3">
            <button
                class="size-12 rounded-xl border border-line text-2xl text-paper transition hover:border-accent hover:text-accent"
                aria-label="Decrement"
                on:click={move |_| set_count.set(count - 1)}
            >"−"</button>
            <output class="min-w-16 text-center font-mono text-4xl tabular-nums text-paper" data-testid="count">
                {count}
            </output>
            <button
                class="size-12 rounded-xl bg-accent text-2xl text-ink transition hover:brightness-110"
                aria-label="Increment"
                on:click={move |_| set_count.set(count + 1)}
            >"+"</button>
            <span class="w-12 font-mono text-xs uppercase tracking-widest text-muted" data-testid="size">{size}</span>
        </div>
    }
}

/// One row of [`Todos`]. Props are serde types (they travel in the HTML).
#[derive(Clone, PartialEq, rusty::serde::Serialize, rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Todo {
    pub id: u32,
    pub text: String,
    pub done: bool,
}

/// A todo list: keyed rows (`key=`), controlled inputs, `use_memo` and `use_effect`.
/// Used by app/counter/page.rs.
#[island]
pub fn Todos(initial: Vec<String>) -> View {
    let (todos, set_todos) = use_state(
        initial
            .iter()
            .enumerate()
            .map(|(i, text)| Todo {
                id: i as u32,
                text: text.clone(),
                done: false,
            })
            .collect::<Vec<_>>(),
    );
    let (draft, set_draft) = use_state(String::new());
    let next_id = use_ref(initial.len() as u32);
    let left = use_memo((todos.clone(),), || {
        todos.iter().filter(|t| !t.done).count()
    });
    // Handlers are `move` closures: give each the owned values it needs.
    let new_text = draft.trim().to_string();
    // Runs in the browser after the first render and whenever `left` changes; the cleanup
    // runs before the next run and when the island goes away.
    use_effect((left,), move || {
        rusty::log(&format!("todos: {left} left"));
        move || rusty::log(&format!("todos: cleanup ({left} left)"))
    });

    view! {
        <div class="flex flex-col gap-3 rounded-2xl border border-line bg-panel p-4">
            <form
                class="flex gap-2"
                on:submit={move |ev: Event| {
                    ev.prevent_default();
                    if new_text.is_empty() {
                        return;
                    }
                    let text = new_text.clone();
                    let id = next_id.get();
                    next_id.set(id + 1);
                    // Two state updates in one handler: one re-render.
                    set_todos.update(move |list| {
                        let mut list = list.clone();
                        list.push(Todo { id, text, done: false });
                        list
                    });
                    set_draft.set(String::new());
                }}
            >
                <input
                    class="flex-1 rounded-xl border border-line bg-ink px-3 py-2 text-paper"
                    placeholder="Add a todo"
                    aria-label="New todo"
                    value={draft}
                    on:input={move |ev: Event| set_draft.set(ev.value())}
                />
                <button class="rounded-xl bg-accent px-4 text-ink" type="submit">"Add"</button>
            </form>
            <ul class="flex flex-col gap-2">
                for todo in todos.iter().cloned() {
                    <li key={todo.id} class="flex items-center gap-2">
                        <input
                            type="checkbox"
                            aria-label={format!("Done: {}", todo.text)}
                            checked={todo.done}
                            on:change={move |_| set_todos.update(move |list| {
                                list.iter().map(|t| if t.id == todo.id { Todo { done: !t.done, ..t.clone() } } else { t.clone() }).collect()
                            })}
                        />
                        <input
                            class={if todo.done { "flex-1 bg-transparent text-muted line-through" } else { "flex-1 bg-transparent text-paper" }}
                            aria-label="Todo text"
                            value={todo.text.clone()}
                            on:input={move |ev: Event| {
                                let text = ev.value();
                                set_todos.update(move |list| {
                                    list.iter().map(|t| if t.id == todo.id { Todo { text: text.clone(), ..t.clone() } } else { t.clone() }).collect()
                                })
                            }}
                        />
                        <button
                            class="rounded-lg border border-line px-2 text-muted hover:text-accent"
                            aria-label="Move up"
                            on:click={move |_| set_todos.update(move |list| {
                                let mut list = list.clone();
                                if let Some(i) = list.iter().position(|t| t.id == todo.id) {
                                    if i > 0 {
                                        list.swap(i, i - 1);
                                    }
                                }
                                list
                            })}
                        >"↑"</button>
                        <button
                            class="rounded-lg border border-line px-2 text-muted hover:text-accent"
                            aria-label="Remove"
                            on:click={move |_| set_todos.update(move |list| list.iter().filter(|t| t.id != todo.id).cloned().collect())}
                        >"×"</button>
                    </li>
                }
            </ul>
            <p class="font-mono text-xs text-muted" data-testid="left">{left}" left"</p>
        </div>
    }
}

const PRODUCTS: [(&str, &str); 12] = [
    ("Walnut desk", "Furniture"),
    ("Oak chair", "Furniture"),
    ("Reading lamp", "Lighting"),
    ("Desk lamp", "Lighting"),
    ("Ceiling light", "Lighting"),
    ("Wool rug", "Textiles"),
    ("Linen curtain", "Textiles"),
    ("Cotton throw", "Textiles"),
    ("Bookshelf", "Furniture"),
    ("Side table", "Furniture"),
    ("Floor cushion", "Textiles"),
    ("String lights", "Lighting"),
];

/// The product list of app/dashboard/page.rs, filtered by name and category.
#[island]
pub fn Products() -> View {
    let (filter, set_filter) = use_state(String::new());
    let (category, set_category) = use_state("All".to_string());
    let typed = filter.to_lowercase();
    let shown: Vec<_> = PRODUCTS
        .iter()
        .filter(|(name, cat)| {
            name.to_lowercase().contains(&typed) && (category == "All" || category == *cat)
        })
        .collect();
    let count = shown.len();
    view! {
        <section>
            <input name="filter" aria-label="Filter" value={filter} on:input={move |ev: Event| set_filter.set(ev.value())} />
            <select name="category" aria-label="Category" on:change={move |ev: Event| set_category.set(ev.value())}>
                for option in ["All", "Furniture", "Lighting", "Textiles"] {
                    <option key={option} value={option} selected={category == option}>{option}</option>
                }
            </select>
            <button type="button" on:click={move |_| {
                set_filter.set(String::new());
                set_category.set("All".to_string());
            }}>"Clear"</button>
            <p>"Showing " {count} " of 12"</p>
            if count == 0 {
                <p>"No matching products"</p>
            }
            <ul>
                for (name, cat) in shown {
                    <li key={*name} data-testid="product">{*name}" "<small>{*cat}</small></li>
                }
            </ul>
        </section>
    }
}
