use rusty::href;

fn main() {
    let path = "/about";
    let _ = href!(path);
    let _ = href!("https://example.com");
    let _ = href!("/(group)/x/y");
}
