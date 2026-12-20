use rusty::prelude::*;

pub fn GET(req: Request) -> String {
    format!("post {}", req.param("id").unwrap_or_default())
}

pub fn DELETE() -> (u16, &'static str) {
    (202, "deleted")
}
