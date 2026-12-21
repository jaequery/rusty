//! `t!` against fixed catalogs (`tests/ui/t/`: `en` and `fr`): known keys compile and
//! render the default locale; an unknown key, a key missing from a locale, placeholder
//! mismatches and a plural message without `count` fail with their `RUSTY-E15x` code.

#[test]
fn t_ui() {
    std::env::set_var(
        "RUSTY_I18N_ROOT",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ui/t"),
    );
    let t = trybuild::TestCases::new();
    t.pass("tests/ui/t/pass.rs");
    t.compile_fail("tests/ui/t/fail_*.rs");
}
