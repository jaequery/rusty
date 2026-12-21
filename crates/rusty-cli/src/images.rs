//! `.rusty/images/`: what the app knows about the images in `public/`.
//!
//! Before every app build, `rusty dev` and `rusty build` read each JPEG, PNG and WebP in
//! `public/` and record its intrinsic size, content hash and blurred preview (a PNG of at
//! most 8×8 pixels). `rusty build` (and `--static`, `--target workers`) also writes resized
//! copies: every allowed width below the intrinsic one plus the intrinsic width, in AVIF,
//! WebP and JPEG (PNG for images with transparency), named `<stem>.<hash8>.<width>.<ext>`.
//!
//! `rusty dev` writes `manifest.dev.json` (no copies: the app resizes on request), the
//! builds write `manifest.json`. The path reaches `rusty-build` in `RUSTY_IMAGES`, which
//! compiles the table into the app (`App::with_images`). Unchanged files (same hash) are not
//! processed again; copies no longer in `manifest.json` are deleted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// Where the images and their manifests go.
pub const DIR: &str = ".rusty/images";

/// Files larger than this are skipped (the optimizer refuses them too, by default).
const MAX_BYTES: u64 = 20 << 20;
const MAX_PIXELS: u64 = 40_000_000;

/// What one run did.
#[derive(Debug, Default)]
pub struct Prepared {
    /// The manifest to pass in `RUSTY_IMAGES`.
    pub manifest: PathBuf,
    /// Images recorded.
    pub images: usize,
    /// Copies written this run (0 when all were up to date).
    pub generated: usize,
    /// Total bytes of the originals and of the smallest copy at the intrinsic width per image.
    pub original_bytes: u64,
    /// Bytes of the AVIF copies at each image's intrinsic width.
    pub avif_bytes: u64,
    /// Problems (`RUSTY-E158`), one line each: the app still builds.
    pub warnings: Vec<String>,
}

fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp")
    )
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, out);
        } else if is_image(&path) {
            out.push(path);
        }
    }
}

/// `hero image.jpg` → `hero-image`.
fn stem(path: &Path) -> String {
    let stem: String = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    if stem.is_empty() {
        "image".into()
    } else {
        stem
    }
}

/// The manifest `rusty-build` reads for a `release` build (with copies) or a dev build.
pub fn manifest_path(root: &Path, variants: bool) -> PathBuf {
    root.join(DIR).join(if variants {
        "manifest.json"
    } else {
        "manifest.dev.json"
    })
}

/// Records the images in `root/public/` (and writes their copies when `variants`).
pub fn prepare(root: &Path, variants: bool) -> std::io::Result<Prepared> {
    let dir = root.join(DIR);
    let manifest = manifest_path(root, variants);
    let mut files = Vec::new();
    walk(&root.join("public"), &mut files);
    let mut out = Prepared {
        manifest: manifest.clone(),
        ..Prepared::default()
    };
    if files.is_empty() && !dir.exists() {
        return Ok(out);
    }
    std::fs::create_dir_all(&dir)?;
    // Entries of the last run, reused for unchanged files.
    let previous: Value = std::fs::read_to_string(&manifest)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let widths = rusty::image::allowed_widths().to_vec();
    let quality = rusty::image::DEFAULT_QUALITY;
    let mut images = BTreeMap::new();
    for path in files {
        let rel = path
            .strip_prefix(root.join("public"))
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let src = format!("/{rel}");
        let warn = |out: &mut Prepared, e: String| {
            out.warnings.push(format!(
                "[RUSTY-E158] public/{rel}: {e}; it is served through /_rusty/image"
            ));
        };
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
            warn(&mut out, format!("over {} MiB, skipped", MAX_BYTES >> 20));
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let hash = rusty::image::content_hash(&bytes);
        out.original_bytes += bytes.len() as u64;
        let old = &previous["images"][&src];
        let reusable = old["hash"].as_str() == Some(hash.as_str())
            && old["widths"] == json!(widths)
            && old["variants"].as_array().is_some_and(|vs| {
                vs.iter()
                    .all(|v| v["file"].as_str().is_some_and(|f| dir.join(f).is_file()))
            });
        if reusable {
            out.avif_bytes += old["avif_bytes"].as_u64().unwrap_or(0);
            images.insert(src, old.clone());
            continue;
        }
        let probe = match rusty::image::probe(&bytes, MAX_PIXELS) {
            Ok(p) => p,
            Err(e) => {
                warn(&mut out, e.message().to_string());
                continue;
            }
        };
        let mut entry = json!({
            "width": probe.width,
            "height": probe.height,
            "blur": probe.blur,
            "hash": hash,
            "widths": widths,
            "variants": [],
        });
        if variants {
            let ws = rusty::image::variant_widths(probe.width, &widths);
            match rusty::image::variants(&bytes, &ws, quality, MAX_PIXELS) {
                Ok(copies) => {
                    let mut list = Vec::new();
                    let mut avif_full = 0;
                    for copy in copies {
                        let file = format!(
                            "{}.{}.{}.{}",
                            stem(&path),
                            &hash[..8],
                            copy.width,
                            copy.format.ext()
                        );
                        std::fs::write(dir.join(&file), &copy.bytes)?;
                        out.generated += 1;
                        if copy.format == rusty::image::Format::Avif && copy.width == probe.width {
                            avif_full = copy.bytes.len() as u64;
                        }
                        list.push(json!({
                            "width": copy.width,
                            "format": format!("{:?}", copy.format).to_ascii_lowercase(),
                            "file": file,
                        }));
                    }
                    entry["variants"] = Value::Array(list);
                    entry["avif_bytes"] = json!(avif_full);
                    out.avif_bytes += avif_full;
                }
                Err(e) => warn(&mut out, e.message().to_string()),
            }
        }
        images.insert(src, entry);
    }
    out.images = images.len();
    let doc = json!({ "version": 1, "quality": quality, "images": images });
    // Unchanged: left alone, so cargo does not rerun the build script for nothing.
    let text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    if std::fs::read_to_string(&manifest).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&manifest, text)?;
    }
    if variants {
        prune(&dir, &doc);
    }
    Ok(out)
}

/// Deletes copies that `manifest.json` no longer names.
fn prune(dir: &Path, doc: &Value) {
    let keep: Vec<&str> = doc["images"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .flat_map(|i| i["variants"].as_array().into_iter().flatten())
        .filter_map(|v| v["file"].as_str())
        .collect();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("manifest") && !keep.contains(&name.as_str()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The copies to publish (Workers assets, static export): `(file name, path)`.
pub fn variant_files(root: &Path) -> Vec<(String, PathBuf)> {
    let dir = root.join(DIR);
    let Ok(text) = std::fs::read_to_string(manifest_path(root, true)) else {
        return Vec::new();
    };
    let Ok(doc) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = doc["images"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .flat_map(|i| i["variants"].as_array().into_iter().flatten())
        .filter_map(|v| v["file"].as_str())
        .map(|f| (f.to_string(), dir.join(f)))
        .filter(|(_, p)| p.is_file())
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(path: &Path, w: u32, h: u32) {
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x * 7 % 256) as u8, (y * 3 % 256) as u8, 90])
        });
        img.save(path).unwrap();
    }

    #[test]
    fn records_and_generates_variants() {
        let root = std::env::temp_dir().join(format!("rusty-images-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("public/photos")).unwrap();
        jpeg(&root.join("public/photos/my photo.jpg"), 100, 50);
        std::fs::write(root.join("public/notes.txt"), "x").unwrap();

        let dev = prepare(&root, false).unwrap();
        assert_eq!((dev.images, dev.generated), (1, 0));
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(&dev.manifest).unwrap()).unwrap();
        let entry = &doc["images"]["/photos/my photo.jpg"];
        assert_eq!(
            (entry["width"].as_u64(), entry["height"].as_u64()),
            (Some(100), Some(50))
        );
        assert!(entry["blur"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));

        let built = prepare(&root, true).unwrap();
        // 16, 32, 48, 64, 96 and the intrinsic 100, in three formats.
        assert_eq!(built.generated, 6 * 3);
        let files = variant_files(&root);
        assert_eq!(files.len(), 18);
        assert!(files
            .iter()
            .any(|(f, _)| f.starts_with("my-photo.") && f.ends_with(".100.avif")));
        // Unchanged: nothing is generated again.
        assert_eq!(prepare(&root, true).unwrap().generated, 0);
        // A stale copy is pruned.
        std::fs::write(root.join(DIR).join("old.1.16.jpg"), "x").unwrap();
        jpeg(&root.join("public/photos/my photo.jpg"), 40, 20);
        let again = prepare(&root, true).unwrap();
        assert_eq!(again.generated, 3 * 3);
        assert!(!root.join(DIR).join("old.1.16.jpg").exists());
        assert_eq!(variant_files(&root).len(), 9);
        let _ = std::fs::remove_dir_all(&root);
    }
}
