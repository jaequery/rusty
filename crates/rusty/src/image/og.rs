//! Open Graph images (feature `og`): SVG markup rendered to PNG with resvg. Text uses the
//! bundled Inter (Regular and Bold, Latin; SIL Open Font License, `fonts/Inter-OFL.txt`):
//! every generic family (`sans-serif`, `serif`, `monospace`, …) maps to it.

use std::sync::{Arc, OnceLock};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, fontdb, FontdbResolver};

static INTER_REGULAR: &[u8] = include_bytes!("../../fonts/Inter-Regular.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../../fonts/Inter-Bold.ttf");

fn fonts() -> &'static FontdbResolver {
    static FONTS: OnceLock<FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(|| {
        FontdbResolver::new(|| {
            let mut db = fontdb::Database::new();
            db.load_font_data(INTER_REGULAR.to_vec());
            db.load_font_data(INTER_BOLD.to_vec());
            for set in [
                fontdb::Database::set_sans_serif_family,
                fontdb::Database::set_serif_family,
                fontdb::Database::set_monospace_family,
                fontdb::Database::set_cursive_family,
                fontdb::Database::set_fantasy_family,
            ] {
                set(&mut db, "Inter");
            }
            Arc::new(db)
        })
    })
}

/// Makes `markup` a standalone SVG document of `size`: wraps it in `<svg>` when it is not
/// one, and adds the SVG namespace when it is missing.
pub(crate) fn document(markup: &str, (width, height): (u32, u32)) -> String {
    let trimmed = markup.trim_start();
    if !trimmed.starts_with("<svg") {
        return format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">{trimmed}</svg>"
        );
    }
    let open_end = trimmed.find('>').unwrap_or(trimmed.len());
    if trimmed[..open_end].contains("xmlns=") {
        return trimmed.to_string();
    }
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\"{}", &trimmed[4..])
}

/// Renders SVG markup (from `view!`) to a PNG of `size` pixels. Markup that is not an
/// `<svg>` element is placed in one of that size; an `<svg>` of another size is scaled to
/// fill it.
///
/// # Errors
/// When the markup is not valid SVG, or `size` is zero or over 4096 pixels a side.
pub fn render_png(markup: &str, size: (u32, u32)) -> Result<Vec<u8>, String> {
    let (width, height) = size;
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!(
            "SIZE {width}x{height} must be between 1 and 4096 pixels a side"
        ));
    }
    let svg = document(markup, size);
    let options = usvg::Options {
        font_family: "Inter".into(),
        ..Default::default()
    };
    // `<image href>` may only embed `data:` URLs: never read local files or other URLs
    // (a href built from request data must not reach the disk).
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: fonts(),
    };
    let tree = usvg::Tree::from_str(&svg, &options, &resolvers)
        .map_err(|e| format!("the view is not valid SVG: {e}"))?;
    let mut pixmap =
        Pixmap::new(width, height).ok_or_else(|| "cannot allocate the image".to_string())?;
    let tree_size = tree.size();
    let transform = Transform::from_scale(
        width as f32 / tree_size.width(),
        height as f32 / tree_size.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_renders() {
        assert!(document("<rect/>", (10, 20))
            .starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"20\""));
        assert_eq!(
            document("<svg width=\"1\">x</svg>", (1, 1)),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\">x</svg>"
        );
        let png = render_png(
            "<rect width=\"100%\" height=\"100%\" fill=\"#0b0b0c\"/><text x=\"20\" y=\"60\" font-size=\"48\" font-weight=\"700\" fill=\"#fff\">Rusty</text>",
            (300, 100),
        )
        .unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let decoded = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (300, 100));
        // The text drew white pixels: the bundled font loaded.
        assert!(decoded.pixels().iter().any(|p| p.red() > 200));
        assert!(render_png("<rect", (10, 10)).is_err());
        // Local files are never read.
        let png = render_png(
            "<image href=\"/etc/hostname\" width=\"10\" height=\"10\"/><image href=\"Cargo.toml\" width=\"10\" height=\"10\"/>",
            (10, 10),
        )
        .unwrap();
        let decoded = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert!(decoded.pixels().iter().all(|p| p.alpha() == 0));
        assert!(render_png("<rect/>", (0, 10)).is_err());
    }
}
