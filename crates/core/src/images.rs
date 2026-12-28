//! Prepares images for the API.
//! The API shrinks anything over about 1.7 megapixels and then misreads small text
//! (measured by tests/image_limits.rs), so larger images are sent as an overview plus full-size tiles.
use image::{DynamicImage, ImageFormat, ImageReader, imageops::FilterType};
use std::io::Cursor;

pub struct Image { pub mime: String, pub w: u32, pub h: u32, pub bytes: Vec<u8>, /** What to send instead, when the image is large. */ pub parts: Vec<Part> }
pub struct Part { pub mime: String, pub bytes: Vec<u8> }
const VIEW: f64 = 1_600_000.0;
const MAX_TILES: u32 = 8;
const LONG: u32 = 10_000;
const OVERLAP: u32 = 48;
const BYTES: usize = 5_000_000;

pub fn prepare(bytes: &[u8]) -> Result<Image, String> {
    let bad = "That file is not a PNG, JPG, WebP or GIF image.";
    let r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| bad)?;
    let fmt = r.format().ok_or(bad)?;
    let mime = match fmt { ImageFormat::Png => "image/png", ImageFormat::Jpeg => "image/jpeg", ImageFormat::WebP => "image/webp", ImageFormat::Gif => "image/gif", _ => return Err(bad.into()) };
    // For a GIF this decodes the first frame only.
    let img = r.decode().map_err(|_| "That image is damaged or too large to open.")?;
    let (w, h) = (img.width(), img.height());
    let area = w as f64 * h as f64;
    if area <= VIEW && bytes.len() <= BYTES && w.max(h) <= LONG && fmt != ImageFormat::Gif {
        return Ok(Image { mime: mime.into(), w, h, bytes: bytes.to_vec(), parts: vec![] });
    }
    // Leave headroom for overlap so the tile count stays within the cap.
    let img = shrink(img, (LONG as f64 / w.max(h) as f64).min((VIEW * MAX_TILES as f64 * 0.75 / area).sqrt()));
    let full = encode(&img)?;
    let (w, h) = (img.width(), img.height());
    let area = w as f64 * h as f64;
    let mut parts = vec![];
    if area > VIEW {
        parts.push(encode(&shrink(img.clone(), (VIEW / area).sqrt()))?);
        let (cols, rows) = grid(w, h);
        let (tw, th) = (w.div_ceil(cols), h.div_ceil(rows));
        for r in 0..rows { for c in 0..cols {
            let (x, y) = ((c * tw).saturating_sub(OVERLAP), (r * th).saturating_sub(OVERLAP));
            let (x2, y2) = (((c + 1) * tw + OVERLAP).min(w), ((r + 1) * th + OVERLAP).min(h));
            parts.push(encode(&img.crop_imm(x, y, x2 - x, y2 - y))?);
        } }
    }
    Ok(Image { mime: full.mime, w, h, bytes: full.bytes, parts })
}

/// Fewest tiles that each fit in one full-size view, preferring square ones.
fn grid(w: u32, h: u32) -> (u32, u32) {
    let fits = |c: u32, r: u32| (w.div_ceil(c) + 2 * OVERLAP) as f64 * (h.div_ceil(r) + 2 * OVERLAP) as f64 <= VIEW;
    let squareness = |c: u32, r: u32| { let a = (w as f64 / c as f64) / (h as f64 / r as f64); a.max(1.0 / a) };
    (1..=MAX_TILES).flat_map(|c| (1..=MAX_TILES).map(move |r| (c, r))).filter(|&(c, r)| c * r <= MAX_TILES && fits(c, r))
        .min_by(|a, b| (a.0 * a.1).cmp(&(b.0 * b.1)).then(squareness(a.0, a.1).total_cmp(&squareness(b.0, b.1)))).unwrap_or((MAX_TILES / 2, 2))
}

fn shrink(img: DynamicImage, scale: f64) -> DynamicImage {
    if scale >= 1.0 { return img; }
    img.resize_exact(((img.width() as f64 * scale) as u32).max(1), ((img.height() as f64 * scale) as u32).max(1), FilterType::Lanczos3)
}

fn encode(img: &DynamicImage) -> Result<Part, String> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
    if out.get_ref().len() <= BYTES / 2 { return Ok(Part { mime: "image/png".into(), bytes: out.into_inner() }); }
    let mut out = Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
    Ok(Part { mime: "image/jpeg".into(), bytes: out.into_inner() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(w: u32, h: u32, f: ImageFormat) -> Vec<u8> {
        let mut o = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([9, 9, 9]))).write_to(&mut o, f).unwrap();
        o.into_inner()
    }
    #[test]
    fn small_images_are_untouched() {
        let small = make(1200, 900, ImageFormat::Png);
        let p = prepare(&small).unwrap();
        assert!(p.bytes == small && p.parts.is_empty());
        assert_eq!(prepare(&make(20, 20, ImageFormat::Gif)).unwrap().mime, "image/png");
        assert_eq!(prepare(&make(20, 20, ImageFormat::WebP)).unwrap().mime, "image/webp");
        assert!(prepare(b"hello").is_err());
    }
    #[test]
    fn large_images_become_overview_plus_tiles_that_fit() {
        for (w, h) in [(2560, 1440), (3840, 2160), (900, 6000), (6000, 700)] {
            let p = prepare(&make(w, h, ImageFormat::Png)).unwrap();
            assert!((3..=MAX_TILES as usize + 1).contains(&p.parts.len()), "{w}x{h}: {}", p.parts.len());
            for t in &p.parts { let i = image::load_from_memory(&t.bytes).unwrap(); assert!(i.width() as f64 * i.height() as f64 <= VIEW * 1.01, "{w}x{h}: {}x{}", i.width(), i.height()); }
        }
    }
}
