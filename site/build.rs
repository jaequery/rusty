//! Generates the route table from app/ (rusty_build) and the error index table from
//! `rusty_build::errors::ERRORS`, so /docs/error-index always lists every code.

use std::fmt::Write;

fn main() {
    rusty_build::generate();

    let mut table = String::from("| Code | Meaning | Fix |\n|---|---|---|\n");
    for e in rusty_build::errors::ERRORS {
        let _ = writeln!(
            table,
            "| <span id=\"{}\"></span>`{}` | {} | {} |",
            e.code.to_ascii_lowercase(),
            e.code,
            e.title.replace('|', "\\|"),
            e.hint.replace('|', "\\|")
        );
    }
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(std::path::Path::new(&out).join("error_table.md"), table)
        .expect("write error_table.md");
}
