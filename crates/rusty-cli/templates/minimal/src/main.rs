//! Entry point. Routes come from the files in app/ (see AGENTS.md); you rarely edit this file.

mod welcome;

// Includes the route table generated from app/ by build.rs: defines `app()` and `MANIFEST`.
rusty::routes!();

fn main() {
    rusty::run(app());
}
