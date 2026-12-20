use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let routes = req.manifest().routes;
    view! {
        <h1>"Home"</h1>
        <ul>
            for route in routes.iter() {
                <li>{route.path}</li>
            }
        </ul>
    }
}
