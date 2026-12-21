//! `href!` against a fixed route table: links to existing routes compile; an unknown route,
//! a missing or unknown parameter and a non-literal path fail with their `RUSTY-E12x` code.

#[test]
fn href_ui() {
    // The table `rusty-build` would write to `$OUT_DIR/rusty_routes.txt` for an app with
    // app/page.rs, app/about, app/blog, app/blog/[slug], app/docs/[...rest],
    // app/(group)/x/y and app/api/items/[id]/route.rs.
    std::env::set_var(
        "RUSTY_ROUTES_TABLE",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ui/href/routes.txt"),
    );
    let t = trybuild::TestCases::new();
    t.pass("tests/ui/href/pass.rs");
    t.compile_fail("tests/ui/href/fail_*.rs");
}
