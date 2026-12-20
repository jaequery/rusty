//! Native entry point: serves the app from src/lib.rs. You rarely edit this file.

fn main() {
    rusty::run({{crate_ident}}::app());
}
