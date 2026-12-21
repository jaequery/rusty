use crate::routes::docs::RestParams;
use rusty::prelude::*;

pub fn page(params: RestParams) -> View {
    view! {
        <p>"docs: " {params.rest.join("/")}</p>
        <a class="self" href={params.href()}>"this page"</a>
    }
}
