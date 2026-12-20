use rusty::prelude::*;

pub fn page(err: &Error) -> View {
    view! { <h1 class="err">"Failed: " {err.message()}</h1> }
}
