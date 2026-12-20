// Generates the route table from app/ and the post index from content/posts/ on every build.
// See AGENTS.md.
use std::fmt::Write;

fn main() {
    rusty_build::generate();

    // Every content/posts/*.md, embedded with include_str! so the app also runs on
    // Cloudflare Workers (no filesystem there). The file name is the slug.
    println!("cargo:rerun-if-changed=content/posts");
    let dir =
        std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("content/posts");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|x| x == "md"));
    files.sort();
    let mut code = String::from("/// (slug, Markdown source) for every content/posts/*.md, by file name.\npub static POST_FILES: &[(&str, &str)] = &[\n");
    for path in files {
        let slug = path.file_stem().unwrap().to_string_lossy();
        let _ = writeln!(
            code,
            "    ({slug:?}, include_str!({:?})),",
            path.to_string_lossy()
        );
    }
    code.push_str("];\n");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("posts.rs");
    std::fs::write(out, code).unwrap();
}
