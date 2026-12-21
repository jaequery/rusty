//! Decoding, resizing and encoding (feature `images`, native only). Pure-Rust decoders
//! (JPEG, PNG, WebP, GIF, AVIF is not decoded), resizing and AVIF (rav1e), JPEG and PNG
//! encoders; WebP through libwebp. Also used by `rusty build` for the variants in
//! `.rusty/images/` and by `rusty dev` for the blurred previews.

use std::io::Cursor;

use ::image::codecs::avif::AvifEncoder;
use ::image::codecs::jpeg::JpegEncoder;
use ::image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use ::image::imageops::FilterType;
use ::image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, Limits};

use super::{Accepts, Format};
use crate::error::Error;

/// An encoded copy.
#[derive(Clone, Debug)]
pub struct Optimized {
    /// The encoded bytes.
    pub bytes: Vec<u8>,
    /// Their format.
    pub format: Format,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// What `rusty dev`/`rusty build` record about an image (see [`ImageInfo`](super::ImageInfo)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    /// Width in pixels (after EXIF orientation).
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Whether some pixel is not fully opaque.
    pub alpha: bool,
    /// The blurred preview: a `data:image/png;base64,…` URL at most 8 pixels wide or high,
    /// `""` when `alpha`.
    pub blur: String,
}

/// The decoded (and EXIF-oriented) image, plus the source's format when the original bytes
/// can stand in for a full-size copy of that format (JPEG, PNG or WebP, not rotated).
fn decode(bytes: &[u8], max_pixels: u64) -> Result<(DynamicImage, Option<Format>), Error> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| unreadable(e.to_string()))?;
    if reader.format().is_none() {
        return Err(unreadable("not a JPEG, PNG, WebP or GIF file".into()));
    }
    let (w, h) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| unreadable(e.to_string()))?
        .into_dimensions()
        .map_err(|e| unreadable(e.to_string()))?;
    if u64::from(w) * u64::from(h) > max_pixels {
        return Err(Error::new(
            413,
            format!("[RUSTY-E152] the image is {w}x{h} pixels, over the limit of {max_pixels} (RUSTY_IMAGE_MAX_PIXELS)"),
        ));
    }
    let source = match reader.format() {
        Some(::image::ImageFormat::Jpeg) => Some(Format::Jpeg),
        Some(::image::ImageFormat::Png) => Some(Format::Png),
        Some(::image::ImageFormat::WebP) => Some(Format::Webp),
        _ => None,
    };
    let mut reader = reader;
    let mut limits = Limits::default();
    limits.max_alloc = Some(max_pixels.saturating_mul(16).max(64 << 20));
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| unreadable(e.to_string()))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| unreadable(e.to_string()))?;
    let source = source.filter(|_| orientation == ::image::metadata::Orientation::NoTransforms);
    img.apply_orientation(orientation);
    Ok((img, source))
}

fn unreadable(detail: String) -> Error {
    Error::new(
        422,
        format!("[RUSTY-E151] the image could not be decoded: {detail}"),
    )
}

fn has_alpha(img: &DynamicImage) -> bool {
    img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p.0[3] < 255)
}

/// Resizes `bytes` (JPEG, PNG, WebP or GIF) to `width` pixels wide (never wider than it
/// is) and encodes it: `format` when given, else AVIF when `accepts.avif`, WebP when
/// `accepts.webp`, else PNG for images with transparency and JPEG for the rest.
///
/// # Errors
/// `413` (`RUSTY-E152`) over `max_pixels`, `422` (`RUSTY-E151`) when it cannot be decoded,
/// `500` when encoding fails.
pub fn optimize(
    bytes: &[u8],
    width: u32,
    quality: u8,
    format: Option<Format>,
    accepts: Accepts,
    max_pixels: u64,
) -> Result<Optimized, Error> {
    let (img, source) = decode(bytes, max_pixels)?;
    let full = img.width();
    let alpha = has_alpha(&img);
    let format = format.unwrap_or(if accepts.avif {
        Format::Avif
    } else if accepts.webp {
        Format::Webp
    } else if alpha {
        Format::Png
    } else {
        Format::Jpeg
    });
    let img = resize(img, width);
    let out = encode(&img, format, quality, alpha)?;
    Ok(no_larger(out, bytes, source, full))
}

/// A full-size copy in the source's own format that came out larger than the source (an
/// already well-compressed JPEG, say) is replaced by the source bytes.
fn no_larger(copy: Optimized, original: &[u8], source: Option<Format>, full: u32) -> Optimized {
    if copy.width == full && Some(copy.format) == source && copy.bytes.len() >= original.len() {
        Optimized {
            bytes: original.to_vec(),
            ..copy
        }
    } else {
        copy
    }
}

/// Every copy `rusty build` writes for one image: each width in `widths` in each format
/// (AVIF, WebP, and PNG for images with transparency or JPEG for the rest).
///
/// # Errors
/// As [`optimize`].
pub fn variants(
    bytes: &[u8],
    widths: &[u32],
    quality: u8,
    max_pixels: u64,
) -> Result<Vec<Optimized>, Error> {
    let (img, source) = decode(bytes, max_pixels)?;
    let full = img.width();
    let alpha = has_alpha(&img);
    let fallback = if alpha { Format::Png } else { Format::Jpeg };
    let mut out = Vec::new();
    for &w in widths {
        let resized = resize(img.clone(), w);
        for format in [Format::Avif, Format::Webp, fallback] {
            let copy = encode(&resized, format, quality, alpha)?;
            out.push(no_larger(copy, bytes, source, full));
        }
    }
    Ok(out)
}

fn resize(img: DynamicImage, width: u32) -> DynamicImage {
    if width >= img.width() || width == 0 {
        return img;
    }
    let height = ((u64::from(img.height()) * u64::from(width) + u64::from(img.width()) / 2)
        / u64::from(img.width()))
    .max(1) as u32;
    img.resize_exact(width, height, FilterType::CatmullRom)
}

fn encode(
    img: &DynamicImage,
    format: Format,
    quality: u8,
    alpha: bool,
) -> Result<Optimized, Error> {
    let (width, height) = (img.width(), img.height());
    let quality = quality.clamp(1, 100);
    let failed = |e: String| {
        Error::internal(format!(
            "[RUSTY-E151] encoding {} failed: {e}",
            format.ext()
        ))
    };
    let mut bytes = Vec::new();
    match format {
        Format::Jpeg => {
            let rgb = img.to_rgb8();
            JpegEncoder::new_with_quality(&mut bytes, quality)
                .write_image(rgb.as_raw(), width, height, image::ExtendedColorType::Rgb8)
                .map_err(|e| failed(e.to_string()))?;
        }
        Format::Png => {
            let encoder = PngEncoder::new_with_quality(
                &mut bytes,
                CompressionType::Best,
                PngFilter::Adaptive,
            );
            if alpha {
                let rgba = img.to_rgba8();
                encoder.write_image(
                    rgba.as_raw(),
                    width,
                    height,
                    image::ExtendedColorType::Rgba8,
                )
            } else {
                let rgb = img.to_rgb8();
                encoder.write_image(rgb.as_raw(), width, height, image::ExtendedColorType::Rgb8)
            }
            .map_err(|e| failed(e.to_string()))?;
        }
        Format::Avif => {
            let rgba = img.to_rgba8();
            AvifEncoder::new_with_speed_quality(&mut bytes, 8, quality)
                .write_image(
                    rgba.as_raw(),
                    width,
                    height,
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(|e| failed(e.to_string()))?;
        }
        Format::Webp => {
            let memory = if alpha {
                let rgba = img.to_rgba8();
                webp::Encoder::from_rgba(rgba.as_raw(), width, height).encode(f32::from(quality))
            } else {
                let rgb = img.to_rgb8();
                webp::Encoder::from_rgb(rgb.as_raw(), width, height).encode(f32::from(quality))
            };
            bytes = memory.to_vec();
        }
    }
    Ok(Optimized {
        bytes,
        format,
        width,
        height,
    })
}

/// The intrinsic size and blurred preview of an image.
///
/// # Errors
/// As [`optimize`].
pub fn probe(bytes: &[u8], max_pixels: u64) -> Result<Probe, Error> {
    let (img, _) = decode(bytes, max_pixels)?;
    let (width, height) = (img.width(), img.height());
    let alpha = has_alpha(&img);
    let blur = if alpha {
        String::new()
    } else {
        let tiny = img.thumbnail(8, 8).to_rgb8();
        let mut png = Vec::new();
        PngEncoder::new_with_quality(&mut png, CompressionType::Best, PngFilter::Adaptive)
            .write_image(
                tiny.as_raw(),
                tiny.width(),
                tiny.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| Error::internal(format!("[RUSTY-E151] {e}")))?;
        format!("data:image/png;base64,{}", base64(&png))
    };
    Ok(Probe {
        width,
        height,
        alpha,
        blur,
    })
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 90)
            .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    #[test]
    fn negotiates_from_accept() {
        let a = Accepts::from_header("image/avif,image/webp,image/apng,*/*;q=0.8");
        assert_eq!(
            a,
            Accepts {
                avif: true,
                webp: true
            }
        );
        let a = Accepts::from_header("image/webp;q=0, image/avif;q=0.5");
        assert_eq!(
            a,
            Accepts {
                avif: true,
                webp: false
            }
        );
        assert_eq!(Accepts::from_header("*/*"), Accepts::default());
    }

    #[test]
    fn resizes_and_encodes_each_format() {
        let src = jpeg(320, 160);
        for (accepts, want) in [
            (
                Accepts {
                    avif: true,
                    webp: true,
                },
                Format::Avif,
            ),
            (
                Accepts {
                    avif: false,
                    webp: true,
                },
                Format::Webp,
            ),
            (Accepts::default(), Format::Jpeg),
        ] {
            let out = optimize(&src, 64, 75, None, accepts, 1 << 30).unwrap();
            assert_eq!(out.format, want);
            assert_eq!((out.width, out.height), (64, 32));
            assert!(!out.bytes.is_empty());
        }
        // Never upscaled.
        let out = optimize(
            &src,
            3840,
            75,
            Some(Format::Png),
            Accepts::default(),
            1 << 30,
        )
        .unwrap();
        assert_eq!(out.width, 320);
        assert_eq!(&out.bytes[..4], b"\x89PNG");
        // A full-size JPEG of a JPEG is never larger than the original.
        let out = optimize(
            &src,
            3840,
            100,
            Some(Format::Jpeg),
            Accepts::default(),
            1 << 30,
        )
        .unwrap();
        assert!(out.bytes.len() <= src.len());
    }

    #[test]
    fn limits_and_bad_input() {
        let src = jpeg(100, 100);
        assert_eq!(
            optimize(&src, 64, 75, None, Accepts::default(), 50)
                .unwrap_err()
                .status(),
            413
        );
        assert_eq!(
            optimize(b"not an image", 64, 75, None, Accepts::default(), 1 << 30)
                .unwrap_err()
                .status(),
            422
        );
    }

    #[test]
    fn probes_size_and_blur() {
        let p = probe(&jpeg(40, 20), 1 << 30).unwrap();
        assert_eq!((p.width, p.height, p.alpha), (40, 20, false));
        assert!(p.blur.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_eq!(base64(b"hello"), "aGVsbG8=");
    }
}
