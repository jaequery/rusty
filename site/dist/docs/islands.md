[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

[Docs index](/docs)

Start

- [Getting started](/docs/getting-started)

Core

- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)
- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)
- [Navigation](/docs/navigation)
- [Islands](/docs/islands)
- [JS islands and npm](/docs/js-islands)

Build

- [Images](/docs/images)
- [Styling with Tailwind](/docs/styling)
- [Database](/docs/database)
- [Testing](/docs/testing)
- [Static generation](/docs/static-export)
- [Deploying](/docs/deploying)

Agents

- [Agent tooling](/docs/agent-tooling)
- [Error index](/docs/error-index)

Project

- [Benchmarks](/docs/benchmarks)

Docs · Core

# Islands

Rusty renders pages on the server. An **island** is a component that also runs in the browser: the server renders its HTML, then the same Rust code, compiled to WebAssembly, hydrates it. The rest of the page stays plain HTML, and pages without an island load no WebAssembly at all.

Inside an island, components work like **React components**: the function runs again whenever its state changes, and the page is patched to match. Plain `if`, `for`, `let` and `match` in the body just work.

## Write an island

Islands live in `src/islands.rs` and are marked `#[island]`:

```rust
use rusty::prelude::*;

#[island]
pub fn Counter(start: i32) -> View {
    let (count, set_count) = use_state(start);
    let size = if count > 9 { "big" } else { "small" };   // re-runs on every render
    view! {
        <button on:click={move |_| set_count.set(count + 1)}>"+"</button>
        <output>{count}" ("{size}")"</output>
    }
}
```

Render it from any page like a component: `<Counter start=0 />`. Its props are serialized into the HTML and read back in the browser, so they implement serde's `Serialize` and `Deserialize`.

## Hooks

| React | Rusty |
| --- | --- |
| `useState(0)` | `let (n, set_n) = use_state(0);` then `set_n.set(5)` or `set_n.update(\|n\| n + 1)` |
| `useEffect(f, [a, b])` | `use_effect((a, b), move \|\| { ..; move \|\| cleanup() })` |
| `useEffect(f, [])` / every render | `use_effect(Mount, f)` / `use_effect((), f)` |
| `useMemo(f, [a])` | `use_memo((a,), f)` |
| `useRef(v)` | `use_ref(v)`: `.get()`, `.set(v)`, `.with_mut(..)`, never re-renders |
| `useReducer(r, init)` | `use_reducer(\|s: &S, a: A\| next, init)` then `dispatch.dispatch(a)` |
| `key={id}` | `key={id}` on elements and components |

- Hooks are matched by call order: call them at the top of the component, never inside `if`, loops or closures. A changed order logs `RUSTY-H009` in the browser console, naming the component.
- Setters are `Copy`. Several updates in one event handler cause one re-render.
- Effects run in the browser after the render, never on the server. A cleanup runs before the next run and when the island goes away (client navigation included).
- `#[component]`s rendered inside an island get their own state and re-render on their own.

## Lists and inputs

Give list items a stable `key=`. Keyed rows are moved instead of rebuilt, so focus, the caret, typed text and component state stay with their row:

```rust
for todo in todos.iter().cloned() {
    <li key={todo.id}>{todo.text.clone()}</li>
}
```

A `for` loop that renders unkeyed items inside an island logs a one-time `RUSTY-V022` warning. `value={state}` with `on:input` is a controlled input; without `value`, an input keeps what was typed. Re-renders keep focus and the caret.

## What differs from React

- Handlers are Rust `move` closures: they own what they use. Clone strings and vectors into locals before `view!`.
- Dependencies are a tuple `(a, b)` of `PartialEq` values, `()` for every render, `Mount` for the first only.
- `signal`, `memo` and `effect` (the earlier fine-grained API) still work inside islands, as hooks; prefer `use_state` and friends in new code.

## Hydration

The browser's first render must produce the server's HTML; then the existing DOM is kept as it is. No randomness, clocks or browser-only state while rendering: read those in `use_effect` and keep them in state. A difference logs `RUSTY-H001` with both versions, and the island is patched to the browser's render.

Without JavaScript, an island is its server-rendered HTML. See the project's `AGENTS.md` (Islands) for the full rules, and [JS islands](/docs/js-islands) for npm libraries.

[← Previous

Navigation](/docs/navigation)
[Next →

JS islands and npm](/docs/js-islands)

On this page

- [Write an island](#write-an-island)
- [Hooks](#hooks)
- [Lists and inputs](#lists-and-inputs)
- [What differs from React](#what-differs-from-react)
- [Hydration](#hydration)

Agents: request this page with Accept: text/markdown.

[rusty](/)

A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app.

Docs

- [Getting started](/docs/getting-started)
- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)

Build and ship

- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)

For agents

- [/llms.txt](/llms.txt) every doc, as an index
- [/docs/agent-tooling](/docs/agent-tooling) AGENTS.md, routes.json, doctor
- [/docs/error-index](/docs/error-index) every RUSTY-* code

MIT or Apache-2.0 Rendered on the server · client navigation in 4 KB of JS
