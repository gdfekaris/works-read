//! Every picture here is generated, so no photo file is in the
//! repository.

use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{Rgb, Rgba, RgbaImage};

use super::*;

const RED: [u8; 3] = [220, 30, 30];
const GREEN: [u8; 3] = [30, 200, 30];
const BLUE: [u8; 3] = [30, 30, 220];
const WHITE: [u8; 3] = [240, 240, 240];

/// A picture whose four quarters differ, so any turn or flip shows.
fn quarters(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        Rgb(match (x < width / 2, y < height / 2) {
            (true, true) => RED,
            (false, true) => GREEN,
            (true, false) => BLUE,
            (false, false) => WHITE,
        })
    })
}

/// The colours at the middles of the four quarters: top left, top right,
/// bottom left, bottom right.
fn corners(image: &RgbImage) -> [[u8; 3]; 4] {
    let (w, h) = image.dimensions();
    [
        image.get_pixel(w / 4, h / 4).0,
        image.get_pixel(3 * w / 4, h / 4).0,
        image.get_pixel(w / 4, 3 * h / 4).0,
        image.get_pixel(3 * w / 4, 3 * h / 4).0,
    ]
}

fn assert_corners(image: &RgbImage, want: [[u8; 3]; 4], what: &str) {
    let got = corners(image);
    for (g, w) in got.iter().zip(want) {
        let near = g
            .iter()
            .zip(w)
            .all(|(g, w)| (i16::from(*g) - i16::from(w)).abs() <= 12);
        assert!(near, "{what}: {got:?} vs {want:?}");
    }
}

fn jpeg(image: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 95)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    out
}

fn png(data: &[u8], width: u32, height: u32, colour: ExtendedColorType) -> Vec<u8> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(data, width, height, colour)
        .unwrap();
    out
}

fn webp(image: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    WebPEncoder::new_lossless(&mut out)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    out
}

/// The CRC-32 that PNG chunks carry.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A JPEG with extra segments placed straight after its start marker.
fn with_segments(jpeg: &[u8], segments: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    for (marker, payload) in segments {
        out.extend([0xFF, *marker]);
        out.extend(u16::try_from(payload.len() + 2).unwrap().to_be_bytes());
        out.extend(payload);
    }
    out.extend(&jpeg[2..]);
    out
}

/// A PNG with an extra chunk placed before its picture data.
fn with_chunk(png: &[u8], kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let at = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    let mut chunk = kind.to_vec();
    chunk.extend(data);
    let mut out = png[..at].to_vec();
    out.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
    out.extend(&chunk);
    out.extend(crc32(&chunk).to_be_bytes());
    out.extend(&png[at..]);
    out
}

/// A PNG that claims `width` by `height` pixels, with correct checksums
/// but no picture data.
fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut chunk = b"IHDR".to_vec();
    chunk.extend(width.to_be_bytes());
    chunk.extend(height.to_be_bytes());
    chunk.extend([8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(13u32.to_be_bytes());
    png.extend(&chunk);
    png.extend(crc32(&chunk).to_be_bytes());
    // An empty data chunk: readers look for one before giving the size.
    png.extend(0u32.to_be_bytes());
    png.extend(b"IDAT");
    png.extend(crc32(b"IDAT").to_be_bytes());
    png
}

/// EXIF data in TIFF form giving an orientation and a camera name.
fn tiff(orientation: u16, make: &[u8]) -> Vec<u8> {
    let mut t = b"II*\0".to_vec();
    t.extend(8u32.to_le_bytes());
    t.extend(2u16.to_le_bytes());
    // The camera name, stored after the directory: 8 + 2 + 2 x 12 + 4.
    t.extend(0x010Fu16.to_le_bytes());
    t.extend(2u16.to_le_bytes());
    t.extend(u32::try_from(make.len()).unwrap().to_le_bytes());
    t.extend(38u32.to_le_bytes());
    t.extend(0x0112u16.to_le_bytes());
    t.extend(3u16.to_le_bytes());
    t.extend(1u32.to_le_bytes());
    t.extend(orientation.to_le_bytes());
    t.extend([0, 0]);
    t.extend(0u32.to_le_bytes());
    t.extend(make);
    t
}

fn exif_segment(orientation: u16) -> (u8, Vec<u8>) {
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend(tiff(orientation, b"SecretCam\0"));
    (0xE1, payload)
}

fn pixels(prepared: &Prepared) -> RgbImage {
    image::load_from_memory(&prepared.jpeg).unwrap().into_rgb8()
}

#[test]
fn jpeg_png_and_webp_are_prepared() {
    let picture = quarters(60, 40);
    for file in [
        jpeg(&picture),
        png(picture.as_raw(), 60, 40, ExtendedColorType::Rgb8),
        webp(&picture),
    ] {
        let prepared = prepare(&file).unwrap();
        assert_eq!((prepared.width, prepared.height), (60, 40));
        assert!(prepared.jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_corners(&pixels(&prepared), [RED, GREEN, BLUE, WHITE], "as stored");
    }
}

/// Each EXIF orientation, from 1 to 8, with the quarters it should show
/// once upright, read from the stored quarters red, green, blue, white.
const ORIENTATIONS: [(u16, [[u8; 3]; 4], bool); 8] = [
    (1, [RED, GREEN, BLUE, WHITE], false),
    (2, [GREEN, RED, WHITE, BLUE], false),
    (3, [WHITE, BLUE, GREEN, RED], false),
    (4, [BLUE, WHITE, RED, GREEN], false),
    (5, [RED, BLUE, GREEN, WHITE], true),
    (6, [BLUE, RED, WHITE, GREEN], true),
    (7, [WHITE, GREEN, BLUE, RED], true),
    (8, [GREEN, WHITE, RED, BLUE], true),
];

#[test]
fn every_exif_orientation_turns_upright() {
    let stored = quarters(64, 32);
    for (n, want, turned) in ORIENTATIONS {
        let file = with_segments(&jpeg(&stored), &[exif_segment(n)]);
        let prepared = prepare(&file).unwrap();
        let size = if turned { (32, 64) } else { (64, 32) };
        assert_eq!((prepared.width, prepared.height), size, "orientation {n}");
        assert_corners(&pixels(&prepared), want, &format!("orientation {n}"));
    }
    let file = png(stored.as_raw(), 64, 32, ExtendedColorType::Rgb8);
    let file = with_chunk(&file, b"eXIf", &tiff(6, b"SecretCam\0"));
    let prepared = prepare(&file).unwrap();
    assert_eq!((prepared.width, prepared.height), (32, 64));
    assert_corners(&pixels(&prepared), ORIENTATIONS[5].1, "PNG orientation 6");
}

/// Checks a prepared JPEG holds only what a picture needs: tables, the
/// frame, and the JFIF header, with no EXIF, XMP, ICC, IPTC, or
/// comments.
fn assert_only_pixels(jpeg: &[u8]) {
    assert_eq!(&jpeg[..2], [0xFF, 0xD8], "starts as a JPEG");
    assert_eq!(&jpeg[jpeg.len() - 2..], [0xFF, 0xD9], "ends as a JPEG");
    let mut at = 2;
    loop {
        assert_eq!(jpeg[at], 0xFF);
        let marker = jpeg[at + 1];
        let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let data = &jpeg[at + 4..at + 2 + len];
        match marker {
            // Quantization and Huffman tables, frame, restart interval.
            0xDB | 0xC4 | 0xC0 | 0xC2 | 0xDD => {}
            0xE0 => assert!(data.starts_with(b"JFIF\0"), "APP0 that is not JFIF"),
            // The picture data follows.
            0xDA => break,
            other => panic!("segment {other:#04x} in the prepared photo"),
        }
        at += 2 + len;
    }
    for word in [&b"Secret"[..], b"Exif", b"GPS", b"xmp", b"ICC_PROFILE"] {
        assert!(
            !jpeg.windows(word.len()).any(|w| w == word),
            "text from the original survived"
        );
    }
}

#[test]
fn prepared_photos_hold_no_metadata() {
    let mut gps = b"Exif\0\0".to_vec();
    gps.extend(tiff(1, b"SecretGPS 51.5N 0.1W\0"));
    let mut icc = b"ICC_PROFILE\0\x01\x01".to_vec();
    icc.extend(b"SecretProfile");
    let mut xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    xmp.extend(b"<x:xmpmeta><SecretXmp/></x:xmpmeta>");
    let mut iptc = b"Photoshop 3.0\0".to_vec();
    iptc.extend(b"8BIM SecretIptc");
    let file = with_segments(
        &jpeg(&quarters(64, 32)),
        &[
            (0xE1, gps),
            (0xE1, xmp),
            (0xE2, icc),
            (0xED, iptc),
            (0xFE, b"SecretComment".to_vec()),
        ],
    );
    assert!(file.windows(6).any(|w| w == b"Secret"));
    assert_only_pixels(&prepare(&file).unwrap().jpeg);

    let text = png(quarters(64, 32).as_raw(), 64, 32, ExtendedColorType::Rgb8);
    let text = with_chunk(&text, b"tEXt", b"Comment\0SecretText");
    let text = with_chunk(&text, b"iCCP", b"SecretProfile\0\0x");
    let text = with_chunk(&text, b"eXIf", &tiff(1, b"SecretCam\0"));
    assert!(text.windows(6).any(|w| w == b"Secret"));
    assert_only_pixels(&prepare(&text).unwrap().jpeg);
}

#[test]
fn large_photos_shrink_and_small_ones_never_grow() {
    for ((width, height), want) in [
        ((4000, 3000), (2000, 1500)),
        ((3000, 4000), (1500, 2000)),
        ((2000, 2000), (2000, 2000)),
        ((2001, 10), (2000, 10)),
        ((6000, 2), (2000, 1)),
        ((100, 50), (100, 50)),
    ] {
        let prepared = prepare(&jpeg(&quarters(width, height))).unwrap();
        assert_eq!((prepared.width, prepared.height), want);
        let read = pixels(&prepared);
        assert_eq!(read.dimensions(), want);
        if want.1 >= 8 {
            assert_corners(&read, [RED, GREEN, BLUE, WHITE], "shrunk");
        }
    }
    assert_eq!(scaled(40_000, 1, 2000), (2000, 1));
    assert_eq!(scaled(1, 40_000, 2000), (1, 2000));
}

#[test]
fn transparency_is_laid_over_white_and_grey_becomes_colour() {
    let clear = RgbaImage::from_fn(8, 8, |x, _| {
        if x < 4 {
            Rgba([200, 0, 0, 0])
        } else {
            Rgba([0, 0, 200, 255])
        }
    });
    let prepared = prepare(&png(clear.as_raw(), 8, 8, ExtendedColorType::Rgba8)).unwrap();
    let read = pixels(&prepared);
    assert!(read.get_pixel(1, 4).0.iter().all(|c| *c > 240));
    assert!(read.get_pixel(6, 4).0[2] > 150);

    let grey = vec![128u8; 16 * 16];
    let prepared = prepare(&png(&grey, 16, 16, ExtendedColorType::L8)).unwrap();
    let pixel = pixels(&prepared).get_pixel(8, 8).0;
    assert!(pixel.iter().all(|c| (120..=136).contains(c)));

    // Sixteen bits a channel are narrowed, not refused.
    let deep: Vec<u8> = std::iter::repeat_n(0x8000u16.to_ne_bytes(), 16 * 16 * 3)
        .flatten()
        .collect();
    let prepared = prepare(&png(&deep, 16, 16, ExtendedColorType::Rgb16)).unwrap();
    assert!((120..=136).contains(&pixels(&prepared).get_pixel(8, 8).0[0]));
}

#[test]
fn other_files_are_not_photos() {
    for data in [
        b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".as_slice(),
        b"BM\x00\x00\x00\x00",
        b"<svg xmlns='http://www.w3.org/2000/svg'/>",
        b"%PDF-1.4",
        b"just some text",
        b"",
    ] {
        assert!(matches!(prepare(data), Err(PhotoError::Unsupported)));
    }
}

#[test]
fn a_heic_photo_is_named_as_one() {
    let ftyp = |brands: &[&[u8; 4]]| {
        let mut data = (16 + 4 * u32::try_from(brands.len() - 1).unwrap())
            .to_be_bytes()
            .to_vec();
        data.extend(b"ftyp");
        data.extend(brands[0]);
        data.extend([0; 4]);
        for b in &brands[1..] {
            data.extend(*b);
        }
        data
    };
    let heic = ftyp(&[b"mif1", b"miaf", b"heic"]);
    let error = prepare(&heic).unwrap_err();
    assert!(matches!(error, PhotoError::Heic));
    assert_eq!(
        error.to_string(),
        "this is a HEIC photo; convert it to JPEG first"
    );
    assert!(is_heic(&ftyp(&[b"heix"])));
    // AVIF shares the container but not the codec.
    assert!(!is_heic(&ftyp(&[b"avif", b"mif1", b"miaf"])));
    assert!(matches!(
        prepare(&ftyp(&[b"avif", b"mif1"])),
        Err(PhotoError::Unsupported)
    ));
    // A box claiming more than the file holds, or too little.
    let mut long = ftyp(&[b"heic"]);
    long[3] = 200;
    assert!(!is_heic(&long));
    let mut short = ftyp(&[b"heic"]);
    short[3] = 8;
    assert!(!is_heic(&short));
    assert!(!is_heic(&heic[..10]));
    assert!(!is_heic(b""));
}

#[test]
fn huge_pictures_are_refused_before_decoding() {
    for (width, height) in [(20_000, 20_000), (40_001, 1), (1, 40_001)] {
        match prepare(&png_header(width, height)) {
            Err(PhotoError::TooManyPixels {
                width: w,
                height: h,
            }) => assert_eq!((w, h), (width, height)),
            other => panic!("{width}x{height}: {other:?}"),
        }
    }
    // Exactly at the limit is let through to decoding, which then finds
    // no picture data.
    assert!(matches!(
        prepare(&png_header(10_000, 10_000)),
        Err(PhotoError::Damaged(_))
    ));
    // Even past the header check, a picture too big to hold is refused
    // rather than allocated.
    assert!(matches!(
        decode_limited(&png_header(30_000, 30_000), 30_000, 30_000),
        Err(PhotoError::TooManyPixels { .. })
    ));
    for (width, height) in [(0, 0), (0, 10), (10, 0)] {
        assert!(matches!(
            prepare(&png_header(width, height)),
            Err(PhotoError::Damaged(_))
        ));
    }
}

#[test]
fn big_files_are_refused_unread() {
    let too_big = usize::try_from(MAX_FILE_BYTES + 1).unwrap();
    let error = prepare(&vec![0; too_big]).unwrap_err();
    assert!(matches!(error, PhotoError::TooLarge { .. }));
    assert_eq!(
        error.to_string(),
        "the file is 51 MB; photos may be at most 50 MB"
    );
}

#[test]
fn broken_photos_are_damaged_not_a_crash() {
    let picture = quarters(60, 40);
    let files = [
        jpeg(&picture),
        png(picture.as_raw(), 60, 40, ExtendedColorType::Rgb8),
        webp(&picture),
    ];
    for file in &files {
        // A file cut short is refused, or read as far as it goes; a
        // decoder may show the part of a photo it has.
        for len in [file.len() / 3, file.len() / 2] {
            if let Ok(prepared) = prepare(&file[..len]) {
                assert_eq!((prepared.width, prepared.height), (60, 40));
            }
        }
        assert!(prepare(&file[..20]).is_err());
        // Bytes changed all through the file: refused or read, never a
        // crash, and what is read is still within the limits.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..300 {
            let mut changed = file.clone();
            for _ in 0..3 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let at = usize::try_from(seed % u64::try_from(changed.len()).unwrap()).unwrap();
                changed[at] ^= seed.to_le_bytes()[1] | 1;
            }
            if let Ok(prepared) = prepare(&changed) {
                assert!(prepared.width.max(prepared.height) <= LONG_EDGE);
            }
        }
    }
}

#[test]
fn a_prepared_photo_never_prints_its_bytes() {
    let prepared = prepare(&jpeg(&quarters(60, 40))).unwrap();
    let shown = format!("{prepared:?}");
    assert!(shown.starts_with("Prepared(60 \u{d7} 40, "));
    assert!(shown.len() < 60);
}

/// Photos are prepared on a thread that can open no file and use no
/// socket, as the app does.
#[test]
fn photos_are_prepared_on_a_confined_thread() {
    let picture = quarters(60, 40);
    let files = [
        jpeg(&picture),
        png(picture.as_raw(), 60, 40, ExtendedColorType::Rgb8),
        webp(&picture),
        b"not a photo".to_vec(),
    ];
    let sizes = std::thread::spawn(move || {
        works_sandbox::confine_thread().unwrap();
        assert!(std::fs::read("/etc/hostname").is_err());
        files
            .iter()
            .map(|file| prepare(file).map(|p| (p.width, p.height)).ok())
            .collect::<Vec<_>>()
    })
    .join()
    .unwrap();
    assert_eq!(
        sizes,
        [Some((60, 40)), Some((60, 40)), Some((60, 40)), None]
    );
}
