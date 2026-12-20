//! `rusty docker [--json]`: prints the `docker build` and `docker run` commands for
//! the project's generated `Dockerfile` (it runs nothing).
//!
//! When Cargo.toml depends on Rusty by path (a CLI built from a checkout), the image
//! also needs that checkout: the build command passes it as the `rusty-src` build
//! context, copied to the same absolute path inside the build stages.

use std::path::{Path, PathBuf};

use crate::{project, Result};

/// The commands for one project.
#[derive(Debug, PartialEq)]
pub struct Commands {
    pub image: String,
    pub build: String,
    pub run: String,
    /// The local Rusty checkout passed as a build context, if any.
    pub rusty_src: Option<PathBuf>,
}

pub fn run(json: bool) -> Result {
    let root = project::root()?;
    if !root.join("Dockerfile").is_file() {
        return Err(format!(
            "[RUSTY-E094] no Dockerfile in {}: copy Dockerfile and .dockerignore from a fresh `rusty new` project",
            root.display()
        ));
    }
    let cargo_toml = std::fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|e| format!("[RUSTY-E028] cannot read Cargo.toml: {e}"))?;
    let image = project::package_name(&root).unwrap_or_else(|| "app".into());
    let cmds = commands(&root, &image, &cargo_toml);
    if json {
        println!(
            "{}",
            serde_json::json!({
                "image": cmds.image,
                "build": cmds.build,
                "run": cmds.run,
                "rusty_src": cmds.rusty_src.as_ref().map(|p| p.to_string_lossy().to_string()),
            })
        );
        return Ok(());
    }
    println!("# Build the image: cargo-chef cached dependencies, Tailwind, distroless runtime (non-root)");
    println!("{}", cmds.build);
    println!();
    println!("# Run it, then open http://localhost:3000");
    println!("{}", cmds.run);
    println!();
    println!("# Other port: -e PORT=8080 -p 8080:8080. Health: `docker inspect --format '{{{{.State.Health.Status}}}}' <container>`");
    if let Some(src) = &cmds.rusty_src {
        println!(
            "# Cargo.toml uses the Rusty checkout at {} by path, so it is passed as a build context.",
            src.display()
        );
    }
    Ok(())
}

/// Builds the commands. `cargo_toml` is the project's manifest.
pub fn commands(root: &Path, image: &str, cargo_toml: &str) -> Commands {
    let rusty_src = rusty_path(cargo_toml).map(|p| {
        let p = if p.is_absolute() { p } else { root.join(p) };
        let p = p.canonicalize().unwrap_or(p);
        // `<checkout>/crates/rusty` → `<checkout>`: the crates inherit from its workspace.
        p.parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or(p)
    });
    let build = match &rusty_src {
        Some(src) => {
            let src = quote(&src.to_string_lossy());
            format!("docker build --build-context rusty-src={src} --build-arg RUSTY_SRC={src} -t {image} .")
        }
        None => format!("docker build -t {image} ."),
    };
    let volume = if root.join("migrations").is_dir() {
        format!(" -v {image}-data:/app/data")
    } else {
        String::new()
    };
    Commands {
        image: image.to_string(),
        build,
        run: format!("docker run --rm -p 3000:3000{volume} {image}"),
        rusty_src,
    }
}

/// The `path = "..."` of the `rusty` dependency, if it has one.
fn rusty_path(cargo_toml: &str) -> Option<PathBuf> {
    let line = cargo_toml
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("rusty ") || l.starts_with("rusty="))?;
    let rest = &line[line.find("path")? + 4..];
    let rest = rest
        .trim_start()
        .strip_prefix('=')?
        .trim_start()
        .strip_prefix('"')?;
    Some(PathBuf::from(&rest[..rest.find('"')?]))
}

fn quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-:".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}
