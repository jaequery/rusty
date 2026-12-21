use rusty::href;

fn main() {
    let _ = href!("/blgo/[slug]", slug = "x");
    let _ = href!("/abuot");
}
