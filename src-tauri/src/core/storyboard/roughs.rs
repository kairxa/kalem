use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::sync::Mutex;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage};

use super::safe_io::BoundedSeekFile;
use crate::core::Result;
use crate::core::assets::{self, MAX_INPUT, Refusal, file_name, scale_down, scaled_size};

pub const ROUGHS_DIR: &str = "_assets/roughs";
pub const ROUGH_MAX_EDGE: u32 = 1600;
pub const ROUGH_STAGE1_EDGE: u32 = 3200;
pub const ROUGH_JPEG_QUALITY: u8 = 78;
pub const ROUGH_MAX_DIM: u32 = 10_000;
pub const ROUGH_MAX_ALLOC: u64 = 256 * 1024 * 1024;
pub const ROUGH_MAX_BASE64_LEN: usize = 68 * 1024 * 1024;
const PIPELINE_VERSION: &[u8] = b"kalem-rough-v1\0";
const JPEG_HEADER_CAP: usize = 256 * 1024;

static DECODE_SEMAPHORE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct PreparedRough {
    pub file_name: String,
    pub hash12: String,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub fn rough_source_hash(source_bytes: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(PIPELINE_VERSION);
    hasher.update(source_bytes);
    hasher.finalize().to_hex().to_string()
}

pub fn is_valid_rough_rel_path(rel: &str) -> bool {
    let Some(leaf) = rel.strip_prefix("_assets/roughs/") else {
        return false;
    };
    !leaf.is_empty()
        && !leaf.starts_with('.')
        && !leaf.contains('/')
        && !leaf.contains('\\')
        && !leaf.contains(':')
        && leaf.to_ascii_lowercase().ends_with(".jpg")
}

pub fn is_valid_sketch_id(id: &str) -> bool {
    let Some(hex) = id.strip_prefix("sk-") else {
        return false;
    };
    hex.len() == 12
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn sketch_id_from_rel_path(rel: &str) -> Option<&str> {
    let leaf = rel.strip_prefix("_assets/roughs/")?;
    let stem = leaf.strip_suffix(".ksketch.json")?;
    if is_valid_sketch_id(stem) {
        Some(stem)
    } else {
        None
    }
}

pub fn is_valid_sketch_rel_path(rel: &str) -> bool {
    sketch_id_from_rel_path(rel).is_some()
}

pub fn is_valid_rough_asset_rel_path(rel: &str) -> bool {
    is_valid_rough_rel_path(rel) || is_valid_sketch_rel_path(rel)
}

pub fn is_supported_rough_ext(name: &str) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff"
    )
}

pub fn prepare_rough(name: &str, bytes: &[u8]) -> Result<PreparedRough> {
    if bytes.is_empty() {
        return Err(Refusal::Empty.err(None));
    }
    if bytes.len() as u64 > MAX_INPUT {
        return Err(Refusal::TooBig.err(None));
    }
    if let Some(why) = assets::refused_kind(bytes) {
        return Err(why.err(None));
    }
    let probed = assets::probe(bytes).ok_or_else(|| Refusal::Format.err(None))?;
    if !matches!(
        probed.format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::WebP
            | ImageFormat::Bmp
            | ImageFormat::Tiff
    ) {
        return Err(Refusal::Format.err(None));
    }

    let hash = rough_source_hash(bytes);
    let hash12 = hash[..12].to_string();

    let _permit = DECODE_SEMAPHORE.lock().unwrap_or_else(|p| p.into_inner());

    let mut limits = Limits::default();
    limits.max_image_width = Some(ROUGH_MAX_DIM);
    limits.max_image_height = Some(ROUGH_MAX_DIM);
    limits.max_alloc = Some(ROUGH_MAX_ALLOC);

    let decode_cap_err = || {
        crate::core::Error::Invalid(
            "decode_too_large: image dimensions or bit depth exceed the 256 MB decode cap — export as 8-bit PNG or JPEG"
                .into(),
        )
    };
    let err_to_refusal = |e: image::ImageError| match e {
        image::ImageError::Limits(_) => decode_cap_err(),
        _ => Refusal::Undecodable.err(None),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), probed.format);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(err_to_refusal)?;
    let orient = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let total_bytes = decoder.total_bytes();
    limits.reserve(total_bytes).map_err(|_| decode_cap_err())?;
    decoder.set_limits(limits).map_err(|_| decode_cap_err())?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(err_to_refusal)?;

    if img.width().max(img.height()) > ROUGH_STAGE1_EDGE {
        let (w1, h1) = scaled_size(img.width(), img.height(), ROUGH_STAGE1_EDGE);
        img = img.thumbnail(w1, h1);
    }
    img = scale_down(img, ROUGH_MAX_EDGE);
    img.apply_orientation(orient);

    let rgb = composite_over_white(&img);
    let (width, height) = rgb.dimensions();
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, ROUGH_JPEG_QUALITY);
    enc.encode_image(&rgb)
        .map_err(|e| Refusal::Convert.err(Some(&e.to_string())))?;

    Ok(PreparedRough {
        file_name: file_name(name, &hash, "jpg"),
        hash12,
        bytes: out,
        width,
        height,
    })
}

fn composite_over_white(img: &DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(rgba.pixels()) {
        let a = u16::from(src[3]);
        let inv = 255 - a;
        let blend = |c: u8| ((u16::from(c) * a + 255 * inv + 127) / 255) as u8;
        dst.0 = [blend(src[0]), blend(src[1]), blend(src[2])];
    }
    out
}

pub fn probe_oriented_dims(file: &mut BoundedSeekFile) -> Option<(u32, u32, u8)> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut head = vec![0u8; JPEG_HEADER_CAP];
    let mut filled = 0;
    while filled < head.len() {
        let n = file.read(&mut head[filled..]).ok()?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    head.truncate(filled);
    if head.len() >= 2
        && head[0] == 0xFF
        && head[1] == 0xD8
        && let Some((w, h, orient)) = parse_jpeg_header_dims(&head)
    {
        return Some(apply_orient_dims(w, h, orient));
    }
    file.seek(SeekFrom::Start(0)).ok()?;
    let reader = ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .ok()?;
    let mut dec = reader.into_decoder().ok()?;
    let (w, h) = dec.dimensions();
    let orient = dec.orientation().map(orientation_to_u8).unwrap_or(1);
    Some(apply_orient_dims(w, h, orient))
}

fn orientation_to_u8(o: image::metadata::Orientation) -> u8 {
    use image::metadata::Orientation;
    match o {
        Orientation::NoTransforms => 1,
        Orientation::FlipHorizontal => 2,
        Orientation::Rotate180 => 3,
        Orientation::FlipVertical => 4,
        Orientation::Rotate90FlipH => 5,
        Orientation::Rotate90 => 6,
        Orientation::Rotate270FlipH => 7,
        Orientation::Rotate270 => 8,
    }
}

fn apply_orient_dims(w: u32, h: u32, orient: u8) -> (u32, u32, u8) {
    if (5..=8).contains(&orient) {
        (h, w, orient)
    } else {
        (w, h, orient)
    }
}

fn parse_jpeg_header_dims(buf: &[u8]) -> Option<(u32, u32, u8)> {
    let mut i = 2usize;
    let mut dims: Option<(u32, u32)> = None;
    let mut orient: u8 = 1;
    while i + 4 <= buf.len() {
        if buf[i] != 0xFF {
            break;
        }
        while i < buf.len() && buf[i] == 0xFF {
            i += 1;
        }
        if i >= buf.len() {
            break;
        }
        let marker = buf[i];
        i += 1;
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > buf.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([buf[i], buf[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > buf.len() {
            break;
        }
        let payload = &buf[i + 2..i + seg_len];
        if marker == 0xE1 && payload.starts_with(b"Exif\0\0") {
            if let Some(o) = parse_exif_orientation(&payload[6..]) {
                orient = o;
            }
        } else if is_sof_marker(marker) && payload.len() >= 5 {
            let h = u32::from(u16::from_be_bytes([payload[1], payload[2]]));
            let w = u32::from(u16::from_be_bytes([payload[3], payload[4]]));
            dims = Some((w, h));
        }
        i += seg_len;
        if dims.is_some() && orient != 1 {
            break;
        }
    }
    dims.map(|(w, h)| (w, h, orient))
}

fn is_sof_marker(m: u8) -> bool {
    matches!(
        m,
        0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
    )
}

fn parse_exif_orientation(tiff: &[u8]) -> Option<u8> {
    if tiff.len() < 8 {
        return None;
    }
    let le = match &tiff[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let b = tiff.get(off..off + 2)?;
        Some(if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let b = tiff.get(off..off + 4)?;
        Some(if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    if read_u16(2)? != 42 {
        return None;
    }
    let ifd0 = read_u32(4)? as usize;
    let count = read_u16(ifd0)? as usize;
    for idx in 0..count.min(128) {
        let entry = ifd0.checked_add(2)?.checked_add(idx.checked_mul(12)?)?;
        if read_u16(entry)? == 0x0112 {
            let field_type = read_u16(entry.checked_add(2)?)?;
            let val_count = read_u32(entry.checked_add(4)?)?;
            if field_type != 3 || val_count != 1 {
                return None;
            }
            let val = read_u16(entry.checked_add(8)?)?;
            return (1..=8).contains(&val).then_some(val as u8);
        }
    }
    None
}
