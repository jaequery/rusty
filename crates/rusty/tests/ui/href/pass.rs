use rusty::href;

fn main() {
    let slug = "hello world";
    let parts = vec!["guide".to_string(), "intro".to_string()];
    assert_eq!(href!("/"), "/");
    assert_eq!(href!("/about#team"), "/about#team");
    assert_eq!(href!("/blog/[slug]", slug = slug), "/blog/hello%20world");
    assert_eq!(href!("/blog/[slug]", slug), "/blog/hello%20world");
    assert_eq!(href!("/blog/some-post"), "/blog/some-post");
    assert_eq!(href!("/docs/[...rest]", rest = &parts), "/docs/guide/intro");
    assert_eq!(href!("/docs/a/b"), "/docs/a/b");
    // A route group folder is not part of the URL.
    assert_eq!(href!("/x/y"), "/x/y");
    assert_eq!(href!("/api/items/[id]", id = 3), "/api/items/3");
    assert_eq!(
        href!("/blog", query = [("q", "a b")], fragment = "top"),
        "/blog?q=a%20b#top"
    );
}
