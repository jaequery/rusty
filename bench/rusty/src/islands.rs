//! The interactive widget: a counter, hydrated in the browser.

use rusty::prelude::*;

#[island]
pub fn Counter(start: i32) -> View {
    let count = signal(start);
    view! {
        <div class="counter">
            <button aria-label="Decrement" on:click={move |_| count.update(|n| *n -= 1)}>"−"</button>
            <output>{count}</output>
            <button aria-label="Increment" on:click={move |_| count.update(|n| *n += 1)}>"+"</button>
        </div>
    }
}
