use crate::routes;
use rusty::prelude::*;

pub fn page() -> View {
    view! {
        <h1>"Blog index"</h1>
        <nav class="links">
            <a href={routes::blog::slug("hello world")}>"generated"</a>
            <a href={href!("/blog/[slug]", slug = "a&b/c")}>"href"</a>
            <a href={href!("/blog/first-post#comments")}>"concrete"</a>
            <a href={href!("/about")}>"group"</a>
            <a href={href!("/docs/[...rest]", rest = ["guide", "two words"])}>"catch-all"</a>
            <a href={href!("/", query = [("q", "x y"), ("page", "2")], fragment = "top")}>"query"</a>
            <a href={routes::api::posts::id(7)}>"api"</a>
        </nav>
    }
}
