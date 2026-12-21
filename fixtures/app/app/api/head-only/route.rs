use rusty::prelude::*;

/// A route with only `HEAD`: served (not 405), with an empty body.
pub fn HEAD() -> Response {
    Response::text("dropped for HEAD").header("x-handler", "head-only")
}
