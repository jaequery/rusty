//! Native entry point: serves the site from src/lib.rs (`rusty dev`, `rusty start`).

fn main() {
    rusty::run(rusty_site::app());
}
