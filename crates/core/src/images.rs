//! Prepares images for the API.
//! The API shrinks anything over about 1.7 megapixels and then misreads small text
//! (measured by tests/image_limits.rs), so larger images are sent as an overview plus full-size tiles.
use image::{DynamicImage, ImageFormat, ImageReader, imageops::FilterType};
use std::io::Cursor;
use std::path::Path;

pub struct Image { pub mime: String, pub w: u32, pub h: u32, pub bytes: Vec<u8>, /** What to send instead, when the image is large. */ pub parts: Vec<Part> }
pub struct Part { pub mime: String, pub bytes: Vec<u8> }
const VIEW: f64 = 1_600_000.0;
const MAX_TILES: u32 = 8;
const LONG: u32 = 10_000;
const OVERLAP: u32 = 48;
const BYTES: usize = 5_000_000;

pub fn collect(frames: &mut Vec<Vec<u8>>, data: &str) -> Result<(), String> {
    use base64::Engine as _;
    let b64 = data.split_once(";base64,").map_or(data, |(_, payload)| payload);
    if b64.len() > 24_000_000 {
        return Err("The generated images are too large to display.".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64)
        .map_err(|_| "The provider returned an invalid image.")?;
    collect_bytes(frames, bytes)
}

pub(crate) fn collect_bytes(frames: &mut Vec<Vec<u8>>, bytes: Vec<u8>) -> Result<(), String> {
    if bytes.is_empty() || frames.contains(&bytes) { return Ok(()); }
    if frames.iter().map(Vec::len).sum::<usize>() + bytes.len() > 32_000_000 {
        return Err("The generated images are too large to display.".into());
    }
    if frames.len() >= 8 { return Err("Too many images in a single answer.".into()); }
    frames.push(bytes);
    Ok(())
}

/// Render vectors into pixels with no access to the filesystem or network from
/// SVG markup. Never send live XML, scripts or external references to the view.
pub fn raster_svg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use resvg::{tiny_skia, usvg};
    let bad = "This SVG could not be previewed.";
    if bytes.len() > 2_000_000 { return Err("This SVG is too large to preview.".into()); }
    let xml = std::str::from_utf8(bytes).map_err(|_| bad)?;
    if xml.contains("<!ENTITY") || xml.contains("<!DOCTYPE") { return Err(bad.into()); }
    let fonts = usvg::FontdbResolver::system();
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            resolve_data: Box::new(|_, _, _, _| None),
        },
        font: &fonts,
    };
    let tree = usvg::Tree::from_str(xml, &usvg::Options::default(), &resolvers).map_err(|_| bad)?;
    let size = tree.size();
    let long = size.width().max(size.height());
    if !long.is_finite() || !(0.01..=1_000_000.).contains(&long) { return Err(bad.into()); }
    let scale = (2048. / long).min((1024. / long).max(1.));
    let dimension = |x: f32| (x * scale).round().clamp(1., 2048.) as u32;
    let mut surface = tiny_skia::Pixmap::new(dimension(size.width()), dimension(size.height())).ok_or(bad)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut surface.as_mut());
    surface.encode_png().map_err(|_| bad.to_string())
}

/// Return original raster bytes for local display. Decode only a bounded header
/// here. Model inputs use prepare() below, including its normal tiling rules.
pub fn preview(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if !matches!(&*ext, "svg" | "png" | "jpg" | "jpeg" | "webp" | "gif") { return Err("Unsupported image format.".into()); }
    let max = if ext == "svg" { 2_000_000 } else { 40_000_000 };
    let missing = "Image unavailable. It may have been moved or deleted.";
    let file = std::fs::File::open(path).map_err(|_| missing)?;
    let info = file.metadata().map_err(|_| missing)?;
    if !info.is_file() || info.len() > max { return Err("This image is too large to preview.".into()); }
    let mut bytes = vec![];
    file.take(max + 1).read_to_end(&mut bytes).map_err(|_| missing)?;
    if bytes.len() as u64 > max { return Err("This image is too large to preview.".into()); }
    if ext == "svg" { return raster_svg(&bytes); }
    format_info(&bytes)?;
    Ok(bytes)
}

const INVALID: &str = "That file is not a PNG, JPG, WebP or GIF image.";
fn format_info(bytes: &[u8]) -> Result<(&'static str, u32, u32), String> {
    let bad = INVALID;
    let r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| bad)?;
    let mime = match r.format() {
        Some(ImageFormat::Png) => "image/png",
        Some(ImageFormat::Jpeg) => "image/jpeg",
        Some(ImageFormat::WebP) => "image/webp",
        Some(ImageFormat::Gif) => "image/gif",
        _ => return Err(bad.into()),
    };
    let (w, h) = r.into_dimensions().map_err(|_| bad)?;
    if w.max(h) > 32768 || u64::from(w) * u64::from(h) > 64_000_000 {
        return Err("This image is too large to open.".into());
    }
    Ok((mime, w, h))
}

/// Keep exactly the file the user or provider supplied for preview and Save
/// As. Only the copies sent to a model are flattened, resized or tiled.
pub fn original(bytes: &[u8]) -> Result<Image, String> {
    let (mime, w, h) = format_info(bytes)?;
    let mut image = prepare(bytes)?;
    if image.bytes != bytes {
        let part = Part {
            mime: std::mem::replace(&mut image.mime, mime.to_owned()),
            bytes: std::mem::replace(&mut image.bytes, bytes.to_owned()),
        };
        if image.parts.is_empty() { image.parts.push(part); }
        image.w = w;
        image.h = h;
    }
    Ok(image)
}

pub fn prepare(bytes: &[u8]) -> Result<Image, String> {
    let bad = INVALID;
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
    fn vectors_become_bounded_pixels_without_linked_resources() {
        let vector = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64000" height="32000">
            <script>alert('no')</script><rect width="32000" height="32000" fill="#ffcc00"/>
            <image href="file:///C:/Windows/win.ini" x="32000" width="32000" height="32000"/>
        </svg>"##;
        let png = raster_svg(vector).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(im.dimensions(), (2048, 1024));
        assert_eq!(im.get_pixel(50, 50).0, [255, 204, 0, 255]);
        assert_eq!(im.get_pixel(1800, 500).0[3], 0);
        assert!(raster_svg(b"<!DOCTYPE svg><svg/>").is_err());
        assert!(raster_svg(b"not an image").is_err());
    }

    #[test]
    fn preview_and_save_retain_original_bytes_and_only_inference_gets_flattened() {
        let gif = make(120, 80, ImageFormat::Gif);
        let stored = original(&gif).unwrap();
        assert_eq!(stored.bytes, gif);
        assert_eq!(stored.mime, "image/gif");
        assert_eq!((stored.w, stored.h), (120, 80));
        assert_eq!(stored.parts.len(), 1);
        assert_eq!(stored.parts[0].mime, "image/png");
        let png = make(128, 128, ImageFormat::Png);
        assert!(original(&png).unwrap().parts.is_empty());
        assert!(original(b"not an image").is_err());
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
