use rusty::href;

fn main() {
    let _ = href!("/about", id = 1);
    let _ = href!("/blog/[slug]", slgu = "x");
}
