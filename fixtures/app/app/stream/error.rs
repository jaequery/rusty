use rusty::prelude::*;

/// The nearest error boundary for /stream: a failed section, or a failed page below.
pub fn page(err: &Error) -> View {
    view! { <p class="section-err">"Section failed: " {err.message()}</p> }
}
