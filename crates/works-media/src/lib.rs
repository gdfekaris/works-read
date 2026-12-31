//! Readying a photo to be sent: decoded within hard limits, turned
//! upright, scaled down, and written again as a JPEG that holds nothing
//! but pixels, so where and with what it was taken never leaves the
//! computer.
//!
//! Nothing here reads or writes a file. Bytes come in and bytes go out.

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::fmt;
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
    RgbImage,
};

/// Largest file accepted.
pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
/// Most pixels accepted: 100 megapixels, more than any phone camera.
pub const MAX_PIXELS: u64 = 100_000_000;
/// Longest side accepted, so a 1 by 100-million-pixel strip is refused
/// too.
pub const MAX_SIDE: u32 = 40_000;
/// The longest edge of a prepared photo. Small print on a copyright page
/// stays readable, and the model is sent no more than it uses.
pub const LONG_EDGE: u32 = 2000;
/// The JPEG quality of a prepared photo.
pub const QUALITY: u8 = 85;

/// Why a photo was turned away. Each reads as a sentence for the owner.
#[derive(Debug)]
pub enum PhotoError {
    TooLarge {
        bytes: u64,
    },
    TooManyPixels {
        width: u32,
        height: u32,
    },
    /// A HEIC photo, which the app does not read.
    Heic,
    /// Not a photo in a format the app reads.
    Unsupported,
    /// The file claims to be a photo but its data is broken.
    Damaged(String),
    /// The prepared photo could not be written.
    NotWritten(String),
}

impl fmt::Display for PhotoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes } => write!(
                f,
                "the file is {} MB; photos may be at most {} MB",
                bytes.div_ceil(1024 * 1024),
                MAX_FILE_BYTES / (1024 * 1024)
            ),
            Self::TooManyPixels { width, height } => write!(
                f,
                "the photo is {width} \u{d7} {height} pixels; photos may have at most {} \
                 megapixels and {MAX_SIDE} pixels on a side",
                MAX_PIXELS / 1_000_000
            ),
            Self::Heic => f.write_str("this is a HEIC photo; convert it to JPEG first"),
            Self::Unsupported => f.write_str("this is not a JPEG, PNG, or WebP photo"),
            Self::Damaged(why) => write!(f, "the photo is damaged and cannot be read ({why})"),
            Self::NotWritten(why) => write!(f, "the photo could not be prepared ({why})"),
        }
    }
}

impl std::error::Error for PhotoError {}

/// A photo ready to send and to show: a JPEG of pixels alone.
#[derive(Clone, PartialEq, Eq)]
pub struct Prepared {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl fmt::Debug for Prepared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never the bytes: a photo must not reach a log through this.
        write!(
            f,
            "Prepared({} \u{d7} {}, {} bytes)",
            self.width,
            self.height,
            self.jpeg.len()
        )
    }
}

/// Readies the photo in `data`, the bytes of a file the owner chose.
pub fn prepare(data: &[u8]) -> Result<Prepared, PhotoError> {
    let image = fit(upright(decode(data)?));
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| PhotoError::NotWritten(e.to_string()))?;
    Ok(Prepared {
        jpeg,
        width: image.width(),
        height: image.height(),
    })
}

/// A decoded photo and how its pixels must be turned to stand upright.
/// Nothing else from the file is kept.
struct Decoded {
    image: DynamicImage,
    orientation: Orientation,
}

fn decode(data: &[u8]) -> Result<Decoded, PhotoError> {
    let bytes = u64::try_from(data.len()).unwrap_or(u64::MAX);
    if bytes > MAX_FILE_BYTES {
        return Err(PhotoError::TooLarge { bytes });
    }
    if is_heic(data) {
        return Err(PhotoError::Heic);
    }
    // The format is found from the file's contents, never its name.
    let reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| PhotoError::Damaged(e.to_string()))?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err(PhotoError::Unsupported);
    }
    // The header gives the size without decoding, so an oversized photo
    // is refused before any pixels are allocated.
    let (width, height) = reader
        .into_dimensions()
        .map_err(|e| PhotoError::Damaged(e.to_string()))?;
    check_size(width, height)?;
    decode_limited(data, width, height)
}

/// Whether the file is a HEIF container holding HEVC pictures, judged by
/// the brands in its opening `ftyp` box, so the owner can be told what
/// to do with it.
fn is_heic(data: &[u8]) -> bool {
    const BRANDS: [&[u8; 4]; 8] = [
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs",
    ];
    let Some(size) = data
        .first_chunk::<4>()
        .and_then(|b| usize::try_from(u32::from_be_bytes(*b)).ok())
    else {
        return false;
    };
    if data.get(4..8) != Some(b"ftyp") || size < 16 || size > data.len() {
        return false;
    }
    // The major brand, then after the minor version the compatible ones.
    let (compatible, _) = data[16..size].as_chunks::<4>();
    std::iter::once(&[data[8], data[9], data[10], data[11]])
        .chain(compatible)
        .any(|brand| BRANDS.contains(&brand))
}

fn check_size(width: u32, height: u32) -> Result<(), PhotoError> {
    // Code further on divides by the size and steps through rows of it.
    if width == 0 || height == 0 {
        return Err(PhotoError::Damaged("the photo has no pixels".into()));
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS || width > MAX_SIDE || height > MAX_SIDE {
        return Err(PhotoError::TooManyPixels { width, height });
    }
    Ok(())
}

/// Decodes with the allocation caps on, a second guard should a header
/// understate what decoding needs. A damaged orientation is ignored
/// rather than refusing the photo, since the pixels are what matter.
fn decode_limited(data: &[u8], width: u32, height: u32) -> Result<Decoded, PhotoError> {
    let refused = |e| match e {
        image::ImageError::Limits(_) => PhotoError::TooManyPixels { width, height },
        other => PhotoError::Damaged(other.to_string()),
    };
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| PhotoError::Damaged(e.to_string()))?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(refused)?;
    // The picture itself counts against the allocation cap too, which
    // decoding through a decoder does not do by itself.
    let mut caps = limits();
    caps.reserve(decoder.total_bytes()).map_err(refused)?;
    decoder.set_limits(caps).map_err(refused)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let image = DynamicImage::from_decoder(decoder).map_err(refused)?;
    Ok(Decoded { image, orientation })
}

/// Caps on what decoding may allocate, matching the pixel limit.
fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    // 100 megapixels of 16-bit RGBA, plus room for the decoder's own
    // buffers.
    limits.max_alloc = Some(MAX_PIXELS * 8 + 64 * 1024 * 1024);
    limits
}

/// The photo as 8-bit colour, anything transparent laid over white as a
/// page would show it, turned the right way up. Colour profiles are
/// dropped unread: the photo is for reading print, not judging colour.
fn upright(decoded: Decoded) -> RgbImage {
    let Decoded { image, orientation } = decoded;
    let rgb = if image.color().has_alpha() {
        let rgba = image.into_rgba8();
        let (width, height) = rgba.dimensions();
        let over_white = |c: u8, a: u8| {
            let (c, a) = (u32::from(c), u32::from(a));
            u8::try_from((c * a + 255 * (255 - a) + 127) / 255).unwrap_or(u8::MAX)
        };
        let mut samples = rgba.into_raw();
        let pixels = samples.len() / 4;
        // Narrowed in its own buffer, so a large photo is never held
        // twice: pixel i is written at 3i, never past where pixel i + 1
        // is still to be read from, at 4i + 4.
        for i in 0..pixels {
            let [r, g, b, a] = [0, 1, 2, 3].map(|c| samples[4 * i + c]);
            samples[3 * i] = over_white(r, a);
            samples[3 * i + 1] = over_white(g, a);
            samples[3 * i + 2] = over_white(b, a);
        }
        samples.truncate(pixels * 3);
        samples.shrink_to_fit();
        RgbImage::from_raw(width, height, samples).unwrap_or_else(|| RgbImage::new(width, height))
    } else {
        image.into_rgb8()
    };
    let mut image = DynamicImage::ImageRgb8(rgb);
    image.apply_orientation(orientation);
    image.into_rgb8()
}

/// The photo scaled so its longest edge is at most [`LONG_EDGE`], never
/// enlarged.
fn fit(image: RgbImage) -> RgbImage {
    let (width, height) = image.dimensions();
    if width.max(height) <= LONG_EDGE {
        return image;
    }
    let (width, height) = scaled(width, height, LONG_EDGE);
    let fitted: Cow<'_, RgbImage> = Cow::Owned(imageops::resize(
        &image,
        width,
        height,
        FilterType::Lanczos3,
    ));
    fitted.into_owned()
}

/// The size with the longest side at `edge` and the other in proportion,
/// rounded and at least one pixel.
fn scaled(width: u32, height: u32, edge: u32) -> (u32, u32) {
    let shrink = |short: u32, long: u32| {
        let n = (u64::from(short) * u64::from(edge) + u64::from(long) / 2) / u64::from(long);
        u32::try_from(n).unwrap_or(edge).max(1)
    };
    if width >= height {
        (edge, shrink(height, width))
    } else {
        (shrink(width, height), edge)
    }
}

#[cfg(test)]
mod tests;
