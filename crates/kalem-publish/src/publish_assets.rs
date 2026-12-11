use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits};
use kalem_publish_client::sha256_hex;

pub const PUBLISH_MAX_EDGE: u32 = 3200;
pub const PUBLISH_MAX_DECODE_DIM: u32 = 16_384;
pub const PUBLISH_MAX_DECODE_ALLOC: u64 = 256 * 1024 * 1024;
const MAX_CHUNKS_WALKED: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetRefusal {
    UnsupportedFormat,
    AnimatedImage,
    CorruptImage,
    DecodeTooLarge,
    TooLarge { bytes: u64, limit: u64 },
    EncodeFailed(String),
}

impl std::fmt::Display for AssetRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedFormat => write!(f, "unsupported image format"),
            Self::AnimatedImage => write!(f, "animated images are not supported"),
            Self::CorruptImage => write!(f, "corrupt or unreadable image"),
            Self::DecodeTooLarge => write!(f, "image exceeds decode memory cap"),
            Self::TooLarge { bytes, limit } => {
                write!(
                    f,
                    "image is {bytes} bytes after compression (limit {limit} bytes)"
                )
            }
            Self::EncodeFailed(msg) => write!(f, "image encode failed: {msg}"),
        }
    }
}

impl std::error::Error for AssetRefusal {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedAsset {
    pub sha256: String,
    pub mime_type: &'static str,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SniffedKind {
    Png,
    Jpeg,
    Webp,
    Gif,
}

fn sniff_kind(bytes: &[u8]) -> Result<SniffedKind, AssetRefusal> {
    if bytes.len() < 12 {
        return Err(AssetRefusal::UnsupportedFormat);
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Ok(SniffedKind::Png);
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Ok(SniffedKind::Jpeg);
    }
    if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Ok(SniffedKind::Webp);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Ok(SniffedKind::Gif);
    }
    Err(AssetRefusal::UnsupportedFormat)
}

fn check_apng_animated(bytes: &[u8]) -> Result<(), AssetRefusal> {
    let mut off = 8usize;
    let mut chunks = 0usize;
    while off + 12 <= bytes.len() && chunks < MAX_CHUNKS_WALKED {
        let len = u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
            as usize;
        let kind = &bytes[off + 4..off + 8];
        if kind == b"acTL" {
            return Err(AssetRefusal::AnimatedImage);
        }
        if kind == b"IDAT" {
            return Ok(());
        }
        if kind == b"IEND" {
            return Err(AssetRefusal::CorruptImage);
        }
        let Some(next_off) = off.checked_add(12).and_then(|v| v.checked_add(len)) else {
            return Err(AssetRefusal::CorruptImage);
        };
        if next_off > bytes.len() {
            return Err(AssetRefusal::CorruptImage);
        }
        off = next_off;
        chunks += 1;
    }
    Err(AssetRefusal::CorruptImage)
}

fn check_webp_animated(bytes: &[u8]) -> Result<(), AssetRefusal> {
    if bytes.len() < 20 {
        return Err(AssetRefusal::CorruptImage);
    }
    let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let riff_end = bytes.len().min(8usize.saturating_add(riff_size));
    let mut off = 12usize;
    let mut chunks = 0usize;
    while off + 8 <= riff_end && chunks < MAX_CHUNKS_WALKED {
        let fourcc = &bytes[off..off + 4];
        let size = u32::from_le_bytes([
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ]) as usize;
        let payload_off = off + 8;
        if payload_off.saturating_add(size) > riff_end {
            return Err(AssetRefusal::CorruptImage);
        }
        if fourcc == b"ANIM" || fourcc == b"ANMF" {
            return Err(AssetRefusal::AnimatedImage);
        }
        if fourcc == b"VP8X" {
            if size < 10 {
                return Err(AssetRefusal::CorruptImage);
            }
            if (bytes[payload_off] & 0x02) != 0 {
                return Err(AssetRefusal::AnimatedImage);
            }
        }
        let padded = size.saturating_add(size & 1);
        let Some(next_off) = payload_off.checked_add(padded) else {
            return Err(AssetRefusal::CorruptImage);
        };
        if next_off <= off {
            return Err(AssetRefusal::CorruptImage);
        }
        off = next_off;
        chunks += 1;
    }
    Ok(())
}

fn skip_gif_sub_blocks(bytes: &[u8], mut off: usize) -> Result<usize, AssetRefusal> {
    loop {
        if off >= bytes.len() {
            return Err(AssetRefusal::CorruptImage);
        }
        let block_len = bytes[off] as usize;
        off += 1;
        if block_len == 0 {
            return Ok(off);
        }
        off = off
            .checked_add(block_len)
            .ok_or(AssetRefusal::CorruptImage)?;
        if off > bytes.len() {
            return Err(AssetRefusal::CorruptImage);
        }
    }
}

fn check_gif_animated(bytes: &[u8]) -> Result<(), AssetRefusal> {
    if bytes.len() < 13 {
        return Err(AssetRefusal::CorruptImage);
    }
    let packed = bytes[10];
    let mut off = 13usize;
    if (packed & 0x80) != 0 {
        let gct_entries = 1usize << ((packed & 0x07) + 1);
        off = off
            .checked_add(gct_entries * 3)
            .ok_or(AssetRefusal::CorruptImage)?;
        if off > bytes.len() {
            return Err(AssetRefusal::CorruptImage);
        }
    }
    let mut frame_count = 0usize;
    while off < bytes.len() {
        match bytes[off] {
            0x3b => break,
            0x21 => {
                off += 2;
                if off > bytes.len() {
                    return Err(AssetRefusal::CorruptImage);
                }
                off = skip_gif_sub_blocks(bytes, off)?;
            }
            0x2c => {
                frame_count += 1;
                if frame_count > 1 {
                    return Err(AssetRefusal::AnimatedImage);
                }
                if off + 10 > bytes.len() {
                    return Err(AssetRefusal::CorruptImage);
                }
                let local_packed = bytes[off + 9];
                off += 10;
                if (local_packed & 0x80) != 0 {
                    let lct_entries = 1usize << ((local_packed & 0x07) + 1);
                    off = off
                        .checked_add(lct_entries * 3)
                        .ok_or(AssetRefusal::CorruptImage)?;
                }
                if off >= bytes.len() {
                    return Err(AssetRefusal::CorruptImage);
                }
                off += 1;
                off = skip_gif_sub_blocks(bytes, off)?;
            }
            _ => return Err(AssetRefusal::CorruptImage),
        }
    }
    if frame_count == 0 {
        return Err(AssetRefusal::CorruptImage);
    }
    Ok(())
}

pub fn sanitize_raster_asset(
    raw_bytes: &[u8],
    max_asset_bytes: u64,
) -> Result<SanitizedAsset, AssetRefusal> {
    let kind = sniff_kind(raw_bytes)?;
    match kind {
        SniffedKind::Png => check_apng_animated(raw_bytes)?,
        SniffedKind::Webp => check_webp_animated(raw_bytes)?,
        SniffedKind::Gif => check_gif_animated(raw_bytes)?,
        SniffedKind::Jpeg => {}
    }

    let format = match kind {
        SniffedKind::Png => ImageFormat::Png,
        SniffedKind::Jpeg => ImageFormat::Jpeg,
        SniffedKind::Webp => ImageFormat::WebP,
        SniffedKind::Gif => ImageFormat::Gif,
    };

    let mut limits = Limits::default();
    limits.max_image_width = Some(PUBLISH_MAX_DECODE_DIM);
    limits.max_image_height = Some(PUBLISH_MAX_DECODE_DIM);
    limits.max_alloc = Some(PUBLISH_MAX_DECODE_ALLOC);

    let map_decode_err = |e: image::ImageError| match e {
        image::ImageError::Limits(_) => AssetRefusal::DecodeTooLarge,
        _ => AssetRefusal::CorruptImage,
    };

    let mut reader = ImageReader::with_format(Cursor::new(raw_bytes), format);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(map_decode_err)?;
    let orient = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let total_bytes = decoder.total_bytes();
    limits
        .reserve(total_bytes)
        .map_err(|_| AssetRefusal::DecodeTooLarge)?;
    decoder
        .set_limits(limits)
        .map_err(|_| AssetRefusal::DecodeTooLarge)?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(map_decode_err)?;

    img = scale_to_max_edge(img, PUBLISH_MAX_EDGE);
    img.apply_orientation(orient);

    let has_alpha = img.color().has_alpha() && has_non_opaque_alpha(&img);
    let prefer_png = matches!(kind, SniffedKind::Png | SniffedKind::Gif) || has_alpha;

    if prefer_png {
        let png_bytes = encode_clean_png(&img, has_alpha)?;
        if (png_bytes.len() as u64) <= max_asset_bytes {
            return Ok(SanitizedAsset {
                sha256: sha256_hex(&png_bytes),
                mime_type: "image/png",
                bytes: png_bytes,
                width: img.width(),
                height: img.height(),
            });
        }
        if !has_alpha && let Some(jpeg) = try_encode_clean_jpeg_within(&img, max_asset_bytes)? {
            return Ok(jpeg);
        }
        for edge in [2400u32, 1800u32] {
            let scaled = scale_to_max_edge(img.clone(), edge);
            let png_bytes = encode_clean_png(&scaled, has_alpha)?;
            if (png_bytes.len() as u64) <= max_asset_bytes {
                return Ok(SanitizedAsset {
                    sha256: sha256_hex(&png_bytes),
                    mime_type: "image/png",
                    bytes: png_bytes,
                    width: scaled.width(),
                    height: scaled.height(),
                });
            }
        }
        let final_len = encode_clean_png(&img, has_alpha)?.len() as u64;
        return Err(AssetRefusal::TooLarge {
            bytes: final_len,
            limit: max_asset_bytes,
        });
    }

    if let Some(jpeg) = try_encode_clean_jpeg_within(&img, max_asset_bytes)? {
        return Ok(jpeg);
    }

    let final_len = encode_clean_jpeg(&img, 65)?.len() as u64;
    Err(AssetRefusal::TooLarge {
        bytes: final_len,
        limit: max_asset_bytes,
    })
}

fn has_non_opaque_alpha(img: &DynamicImage) -> bool {
    let rgba = img.to_rgba8();
    rgba.pixels().any(|p| p[3] < 255)
}

fn scale_to_max_edge(img: DynamicImage, max_edge: u32) -> DynamicImage {
    let (w, h) = (img.width(), img.height());
    let longest = w.max(h);
    if longest <= max_edge {
        return img;
    }
    let scale = f64::from(max_edge) / f64::from(longest);
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    img.resize_exact(nw, nh, FilterType::Lanczos3)
}

fn encode_clean_png(img: &DynamicImage, has_alpha: bool) -> Result<Vec<u8>, AssetRefusal> {
    let mut out = Vec::new();
    let enc = PngEncoder::new(&mut out);
    if has_alpha {
        let rgba = img.to_rgba8();
        enc.write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| AssetRefusal::EncodeFailed(e.to_string()))?;
    } else {
        let rgb = img.to_rgb8();
        enc.write_image(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| AssetRefusal::EncodeFailed(e.to_string()))?;
    }
    Ok(out)
}

fn encode_clean_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, AssetRefusal> {
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, quality);
    enc.encode_image(&rgb)
        .map_err(|e| AssetRefusal::EncodeFailed(e.to_string()))?;
    Ok(out)
}

fn try_encode_clean_jpeg_within(
    img: &DynamicImage,
    max_asset_bytes: u64,
) -> Result<Option<SanitizedAsset>, AssetRefusal> {
    for edge in [PUBLISH_MAX_EDGE, 2400u32, 1800u32] {
        let candidate = scale_to_max_edge(img.clone(), edge);
        for quality in [85u8, 75u8, 65u8] {
            let bytes = encode_clean_jpeg(&candidate, quality)?;
            if (bytes.len() as u64) <= max_asset_bytes {
                return Ok(Some(SanitizedAsset {
                    sha256: sha256_hex(&bytes),
                    mime_type: "image/jpeg",
                    bytes,
                    width: candidate.width(),
                    height: candidate.height(),
                }));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn make_jpeg_with_exif_orientation_6_and_xmp(width: u32, height: u32) -> Vec<u8> {
        let img = RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x % 255) as u8, (y % 255) as u8, 128])
        });
        let mut base = Vec::new();
        JpegEncoder::new_with_quality(&mut base, 90)
            .encode_image(&img)
            .unwrap();
        assert_eq!(&base[0..2], &[0xff, 0xd8]);

        let mut exif_payload = Vec::new();
        exif_payload.extend_from_slice(b"Exif\0\0");
        exif_payload.extend_from_slice(b"MM");
        exif_payload.extend_from_slice(&42u16.to_be_bytes());
        exif_payload.extend_from_slice(&8u32.to_be_bytes());
        exif_payload.extend_from_slice(&1u16.to_be_bytes());
        exif_payload.extend_from_slice(&0x0112u16.to_be_bytes());
        exif_payload.extend_from_slice(&3u16.to_be_bytes());
        exif_payload.extend_from_slice(&1u32.to_be_bytes());
        exif_payload.extend_from_slice(&6u16.to_be_bytes());
        exif_payload.extend_from_slice(&0u16.to_be_bytes());
        exif_payload.extend_from_slice(&0u32.to_be_bytes());

        let xmp_payload = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta>GPSLatitude=1.23</x:xmpmeta>";

        let mut out = Vec::new();
        out.extend_from_slice(&[0xff, 0xd8]);
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((exif_payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&exif_payload);
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((xmp_payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(xmp_payload);
        out.extend_from_slice(&base[2..]);
        out
    }

    #[test]
    fn orientation_6_jpeg_swaps_dims_and_strips_all_exif_and_xmp_markers() {
        let raw = make_jpeg_with_exif_orientation_6_and_xmp(40, 20);
        assert!(raw.windows(6).any(|w| w == b"Exif\0\0"));
        assert!(raw.windows(24).any(|w| w == b"http://ns.adobe.com/xap/"));

        let clean = sanitize_raster_asset(&raw, 5_000_000).unwrap();
        assert_eq!(clean.mime_type, "image/jpeg");
        assert_eq!((clean.width, clean.height), (20, 40));
        assert!(!clean.bytes.windows(6).any(|w| w == b"Exif\0\0"));
        assert!(
            !clean
                .bytes
                .windows(24)
                .any(|w| w == b"http://ns.adobe.com/xap/")
        );
        assert!(!clean.bytes.windows(2).any(|w| w == [0xff, 0xe1]));
        assert!(!clean.bytes.windows(4).any(|w| w == b"eXIf"));
    }

    #[test]
    fn opaque_png_stays_clean_png_without_jpeg_conversion() {
        let img = RgbImage::from_fn(24, 16, |x, _| {
            if x % 2 == 0 {
                Rgb([0, 0, 0])
            } else {
                Rgb([255, 255, 255])
            }
        });
        let mut raw = Vec::new();
        PngEncoder::new(&mut raw)
            .write_image(img.as_raw(), 24, 16, image::ExtendedColorType::Rgb8)
            .unwrap();

        let clean = sanitize_raster_asset(&raw, 5_000_000).unwrap();
        assert_eq!(clean.mime_type, "image/png");
        assert_eq!((clean.width, clean.height), (24, 16));
        assert!(!clean.bytes.windows(4).any(|w| w == b"eXIf"));
    }

    #[test]
    fn rejects_animated_gif_apng_and_webp_before_decode() {
        let mut apng = Vec::new();
        apng.extend_from_slice(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
        apng.extend_from_slice(&8u32.to_be_bytes());
        apng.extend_from_slice(b"acTL");
        apng.extend_from_slice(&[0u8; 8]);
        apng.extend_from_slice(&[0u8; 4]);
        assert_eq!(
            sanitize_raster_asset(&apng, 5_000_000),
            Err(AssetRefusal::AnimatedImage)
        );

        let mut anim_webp = Vec::new();
        anim_webp.extend_from_slice(b"RIFF");
        anim_webp.extend_from_slice(&26u32.to_le_bytes());
        anim_webp.extend_from_slice(b"WEBP");
        anim_webp.extend_from_slice(b"VP8X");
        anim_webp.extend_from_slice(&10u32.to_le_bytes());
        anim_webp.extend_from_slice(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            sanitize_raster_asset(&anim_webp, 5_000_000),
            Err(AssetRefusal::AnimatedImage)
        );

        let mut anim_gif = Vec::new();
        anim_gif.extend_from_slice(b"GIF89a");
        anim_gif.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0]);
        anim_gif.push(0x2c);
        anim_gif.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0, 0]);
        anim_gif.extend_from_slice(&[2, 1, 0, 0]);
        anim_gif.push(0x2c);
        anim_gif.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0, 0]);
        anim_gif.extend_from_slice(&[2, 1, 0, 0]);
        anim_gif.push(0x3b);
        assert_eq!(
            sanitize_raster_asset(&anim_gif, 5_000_000),
            Err(AssetRefusal::AnimatedImage)
        );

        assert_eq!(
            sanitize_raster_asset(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>", 5_000_000),
            Err(AssetRefusal::UnsupportedFormat)
        );
    }
}
