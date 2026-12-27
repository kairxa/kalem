use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, ImageReader};
use unicode_normalization::UnicodeNormalization;

use crate::fs::ProjectFs;
use crate::{Error, Result};

pub const ASSETS_DIR: &str = "_assets";

pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

const SLUG_MAX: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    TooBig,
    Folder,
    Pdf,
    Heic,
    Svg,
    Format,
    Undecodable,
    Convert,
    BadData,
}

impl Refusal {
    pub const ALL: [Refusal; 10] = [
        Refusal::Empty,
        Refusal::TooBig,
        Refusal::Folder,
        Refusal::Pdf,
        Refusal::Heic,
        Refusal::Svg,
        Refusal::Format,
        Refusal::Undecodable,
        Refusal::Convert,
        Refusal::BadData,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Refusal::Empty => "empty",
            Refusal::TooBig => "too_big",
            Refusal::Folder => "folder",
            Refusal::Pdf => "pdf",
            Refusal::Heic => "heic",
            Refusal::Svg => "svg",
            Refusal::Format => "format",
            Refusal::Undecodable => "undecodable",
            Refusal::Convert => "convert",
            Refusal::BadData => "bad_data",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Refusal::Empty => "the file is empty",
            Refusal::TooBig => "the file is over 50 MB",
            Refusal::Folder => "a folder isn't an image",
            Refusal::Pdf => "PDF files can't be used as images",
            Refusal::Heic => "HEIC images aren't supported: save it as JPEG or PNG first",
            Refusal::Svg => "SVG images aren't supported",
            Refusal::Format => "not an image Kalem can use (PNG, JPEG, GIF, WebP, BMP or TIFF)",
            Refusal::Undecodable => "the image doesn't decode",
            Refusal::Convert => "the image can't be converted",
            Refusal::BadData => "the image data is broken (not base64)",
        }
    }

    pub fn err(self, detail: Option<&str>) -> Error {
        Error::Invalid(match detail {
            Some(d) => format!("{}: {d}", self.message()),
            None => self.message().to_string(),
        })
    }
}

pub fn resolve(doc_path: &str, src: &str) -> Option<String> {
    let mut s = src.trim();
    if s.len() >= 2 && s.starts_with('<') && s.ends_with('>') {
        s = s[1..s.len() - 1].trim();
    }
    let s = s.split(['?', '#']).next().unwrap_or("");
    let s = percent_decode(s)?;
    if s.is_empty() || s.contains('\\') || s.contains('\0') || s.starts_with('/') {
        return None;
    }
    if has_scheme(&s) {
        return None;
    }
    let segs: Vec<&str> = s
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != ".")
        .collect();
    if let Some(last) = segs.iter().rposition(|seg| *seg == ASSETS_DIR) {
        let rest = &segs[last + 1..];
        if rest.is_empty() || rest.contains(&"..") {
            return None;
        }
        return Some(format!("{ASSETS_DIR}/{}", rest.join("/")));
    }
    let mut base: Vec<&str> = doc_path.split('/').collect();
    base.pop();
    for seg in segs {
        if seg == ".." {
            base.pop()?;
        } else {
            base.push(seg);
        }
    }
    match base.first() {
        None => None,
        Some(first) if first.starts_with('.') => None,
        Some(_) => Some(base.join("/")),
    }
}

pub fn relative(doc_path: &str, asset_path: &str) -> String {
    let mut doc_dir: Vec<&str> = doc_path.split('/').collect();
    doc_dir.pop();
    let asset: Vec<&str> = asset_path.split('/').collect();
    let asset_dir = &asset[..asset.len() - 1];
    let common = doc_dir
        .iter()
        .zip(asset_dir)
        .take_while(|(a, b)| a == b)
        .count();
    let mut out: Vec<String> = vec!["..".to_string(); doc_dir.len() - common];
    out.extend(asset[common..].iter().map(|seg| percent_encode(seg)));
    out.join("/")
}

pub fn slug(name: &str) -> String {
    let stem = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    };
    let ascii: String = stem
        .nfkd()
        .filter(char::is_ascii)
        .collect::<String>()
        .to_ascii_lowercase();
    let mut out = String::new();
    for c in ascii.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed: String = out.trim_matches('-').chars().take(SLUG_MAX).collect();
    let trimmed = trimmed.trim_matches('-');
    if trimmed.is_empty() {
        "image".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn file_name(source_name: &str, blake3_hex: &str, ext: &str) -> String {
    let hash12: String = blake3_hex.chars().take(12).collect();
    format!("{}-{hash12}.{ext}", slug(source_name))
}

pub fn is_image_path(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| IMAGE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
}

pub fn normalize_project_image_path(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.contains(['\\', '\0', ':']) || s.starts_with('/') || has_scheme(s) {
        return None;
    }
    let mut segs = Vec::new();
    for seg in s.split('/') {
        if seg.is_empty() || seg == ".." || (seg.starts_with('.') && seg != ".") {
            return None;
        }
        if seg != "." {
            segs.push(seg);
        }
    }
    if segs.is_empty() {
        return None;
    }
    let normalized = segs.join("/");
    is_image_path(&normalized).then_some(normalized)
}

pub const MAX_INPUT: u64 = 50 * 1024 * 1024;
const KEEP_MAX_BYTES: usize = 10 * 1024 * 1024;
const KEEP_MAX_EDGE: u32 = 4096;
const CONVERT_EDGE: u32 = 3200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

pub fn probe(bytes: &[u8]) -> Option<Probe> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    let (width, height) = reader.into_dimensions().ok()?;
    Some(Probe {
        format,
        width,
        height,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub file_name: String,
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
    pub converted: bool,
}

pub fn source_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn prepare(name: &str, bytes: &[u8]) -> Result<Prepared> {
    if bytes.is_empty() {
        return Err(Refusal::Empty.err(None));
    }
    if bytes.len() as u64 > MAX_INPUT {
        return Err(Refusal::TooBig.err(None));
    }
    if let Some(why) = refused_kind(bytes) {
        return Err(why.err(None));
    }
    let format = probe(bytes).map(|p| p.format);
    let Some(
        format @ (ImageFormat::Png
        | ImageFormat::Jpeg
        | ImageFormat::Gif
        | ImageFormat::WebP
        | ImageFormat::Bmp
        | ImageFormat::Tiff),
    ) = format
    else {
        return Err(Refusal::Format.err(None));
    };
    let img = decode(bytes, format)?;
    let (w, h) = (img.width(), img.height());
    let hash = source_hash(bytes);
    let keep = matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif
    ) && w.max(h) <= KEEP_MAX_EDGE
        && bytes.len() <= KEEP_MAX_BYTES;
    if keep {
        let ext = ext_of(format);
        return Ok(Prepared {
            file_name: file_name(name, &hash, ext),
            bytes: bytes.to_vec(),
            ext,
            width: w,
            height: h,
            converted: false,
        });
    }
    let img = scale_down(img, CONVERT_EDGE);
    let png = img.color().has_alpha()
        || matches!(
            format,
            ImageFormat::Png | ImageFormat::Gif | ImageFormat::Bmp
        );
    let (out, ext) = if png {
        (encode_png(&img)?, "png")
    } else {
        (encode_jpeg(&img)?, "jpg")
    };
    Ok(Prepared {
        file_name: file_name(name, &hash, ext),
        bytes: out,
        ext,
        width: img.width(),
        height: img.height(),
        converted: true,
    })
}

pub(crate) fn refused_kind(bytes: &[u8]) -> Option<Refusal> {
    if bytes.starts_with(b"%PDF") {
        return Some(Refusal::Pdf);
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if [
            b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1",
        ]
        .iter()
        .any(|b| brand == *b)
        {
            return Some(Refusal::Heic);
        }
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    let head = head.trim_start_matches('\u{feff}').trim_start();
    if head.starts_with('<') && head.contains("<svg") {
        return Some(Refusal::Svg);
    }
    None
}

fn decode(bytes: &[u8], format: ImageFormat) -> Result<DynamicImage> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(image::Limits::default());
    reader.decode().map_err(|_| Refusal::Undecodable.err(None))
}

pub fn scaled_size(w: u32, h: u32, max: u32) -> (u32, u32) {
    let long = w.max(h);
    if long <= max || long == 0 {
        return (w, h);
    }
    let f = |x: u32| ((f64::from(x) * f64::from(max) / f64::from(long)).round() as u32).max(1);
    (f(w), f(h))
}

pub(crate) fn scale_down(img: DynamicImage, max: u32) -> DynamicImage {
    let (w, h) = scaled_size(img.width(), img.height(), max);
    if (w, h) == (img.width(), img.height()) {
        return img;
    }
    img.resize_exact(w, h, image::imageops::FilterType::CatmullRom)
}

pub(crate) fn encode_png(img: &DynamicImage) -> Result<Vec<u8>> {
    let img = if img.color().has_alpha() {
        DynamicImage::ImageRgba8(img.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(img.to_rgb8())
    };
    let mut out = Vec::new();
    img.write_with_encoder(image::codecs::png::PngEncoder::new(&mut out))
        .map_err(|e| Refusal::Convert.err(Some(&e.to_string())))?;
    Ok(out)
}

pub(crate) fn encode_jpeg(img: &DynamicImage) -> Result<Vec<u8>> {
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = Vec::new();
    rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
        &mut out, 85,
    ))
    .map_err(|e| Refusal::Convert.err(Some(&e.to_string())))?;
    Ok(out)
}

fn ext_of(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        _ => "png",
    }
}

pub fn decode_base64(data: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    let data = data.trim();
    let data = match data.strip_prefix("data:") {
        Some(rest) => rest.split_once("base64,").map_or(rest, |(_, d)| d),
        None => data,
    };
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| Refusal::BadData.err(None))
}

pub fn mime(path: &str) -> Option<&'static str> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    })
}

pub fn image_refs(body: &str) -> Vec<String> {
    image_spans(body).into_iter().map(|s| s.dest).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageSpan {
    pub start: usize,
    pub end: usize,
    pub alt: String,
    pub dest: String,
}

pub fn image_spans(body: &str) -> Vec<ImageSpan> {
    let mut out = Vec::new();
    let text = without_fences(body);
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'`' => i = skip_code_span(b, i),
            b'!' if b.get(i + 1) == Some(&b'[') => match parse_image(&text, i + 1) {
                Some((dest, alt_end, end)) => {
                    out.push(ImageSpan {
                        start: i,
                        end,
                        alt: body[i + 2..alt_end].to_string(),
                        dest,
                    });
                    i = end;
                }
                None => i += 2,
            },
            _ => i += 1,
        }
    }
    out
}

fn without_fences(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut fence: Option<(u8, usize)> = None;
    let blank = |line: &str| {
        line.chars()
            .map(|c| match c {
                '\n' | '\r' => c.to_string(),
                c => " ".repeat(c.len_utf8()),
            })
            .collect::<String>()
    };
    for line in body.split_inclusive('\n') {
        let lead = line.len() - line.trim_start_matches(' ').len();
        let rest = line[lead..].trim_end_matches(['\n', '\r']);
        let run = |c: u8| rest.bytes().take_while(|x| *x == c).count();
        let opener = (lead <= 3)
            .then(|| b"`~".iter().copied().find(|c| run(*c) >= 3))
            .flatten();
        match (fence, opener) {
            (None, Some(c)) => {
                fence = Some((c, run(c)));
                out.push_str(&blank(line));
            }
            (Some((c, n)), _) => {
                if lead <= 3 && run(c) >= n && rest[run(c)..].trim().is_empty() {
                    fence = None;
                }
                out.push_str(&blank(line));
            }
            (None, None) => out.push_str(line),
        }
    }
    out
}

fn skip_code_span(b: &[u8], i: usize) -> usize {
    let n = b[i..].iter().take_while(|c| **c == b'`').count();
    let mut j = i + n;
    while j < b.len() {
        if b[j] == b'`' {
            let m = b[j..].iter().take_while(|c| **c == b'`').count();
            if m == n {
                return j + m;
            }
            j += m;
        } else {
            j += 1;
        }
    }
    i + n
}

fn parse_image(text: &str, at: usize) -> Option<(String, usize, usize)> {
    let b = text.as_bytes();
    let mut depth = 0usize;
    let mut i = at;
    loop {
        match b.get(i)? {
            b'\\' => i += 2,
            b'`' => i = skip_code_span(b, i),
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    break;
                }
            }
            _ => i += 1,
        }
    }
    if b.get(i) != Some(&b'(') {
        return None;
    }
    let alt_end = i - 1;
    i += 1;
    let ws = |i: &mut usize| {
        while b
            .get(*i)
            .is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r'))
        {
            *i += 1;
        }
    };
    ws(&mut i);
    let mut dest = Vec::new();
    if b.get(i) == Some(&b'<') {
        i += 1;
        loop {
            match *b.get(i)? {
                b'>' => {
                    i += 1;
                    break;
                }
                b'\n' | b'<' => return None,
                b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                    dest.push(b[i + 1]);
                    i += 2;
                }
                c => {
                    dest.push(c);
                    i += 1;
                }
            }
        }
    } else {
        let mut parens = 0usize;
        while let Some(&c) = b.get(i) {
            match c {
                b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                    dest.push(b[i + 1]);
                    i += 2;
                    continue;
                }
                b'(' => parens += 1,
                b')' if parens == 0 => break,
                b')' => parens -= 1,
                c if c.is_ascii_whitespace() || c.is_ascii_control() => break,
                _ => {}
            }
            dest.push(c);
            i += 1;
        }
    }
    ws(&mut i);
    if let Some(&q) = b.get(i).filter(|c| matches!(c, b'"' | b'\'' | b'(')) {
        let close = if q == b'(' { b')' } else { q };
        i += 1;
        loop {
            match *b.get(i)? {
                b'\\' => i += 2,
                c if c == close => {
                    i += 1;
                    break;
                }
                _ => i += 1,
            }
        }
        ws(&mut i);
    }
    if b.get(i) != Some(&b')') {
        return None;
    }
    Some((String::from_utf8(dest).ok()?, alt_end, i + 1))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Served {
    Ok { bytes: Vec<u8>, mime: &'static str },
    Forbidden,
    NotFound,
}

pub fn serve(
    fs: &dyn ProjectFs,
    root: &Path,
    raw: &str,
    canonical: impl Fn(&Path) -> Option<PathBuf>,
) -> Served {
    let Some(path) = percent_decode(raw) else {
        return Served::Forbidden;
    };
    if path.is_empty()
        || path.contains(['\\', '\0'])
        || path.starts_with('/')
        || has_scheme(&path)
        || path.contains(':')
    {
        return Served::Forbidden;
    }
    let segs: Vec<&str> = path.split('/').collect();
    if segs
        .iter()
        .any(|s| s.is_empty() || *s == "." || *s == ".." || s.starts_with('.'))
    {
        return Served::Forbidden;
    }
    let pdf = path.to_ascii_lowercase().ends_with(".pdf");
    let mime = match mime(&path) {
        Some(m) => m,
        None if pdf && segs.len() > 1 && segs[0] == "research" => "application/pdf",
        None => return Served::Forbidden,
    };
    let Some(root) = canonical(root) else {
        return Served::NotFound;
    };
    let mut target = root.clone();
    target.extend(&segs);
    let Some(target) = canonical(&target) else {
        return Served::NotFound;
    };
    if !target.starts_with(&root) || target == root {
        return Served::Forbidden;
    }
    if pdf
        && !canonical(&root.join("research"))
            .is_some_and(|dir| target.starts_with(&dir) && target != dir)
    {
        return Served::Forbidden;
    }
    match fs.read(&target) {
        Ok(bytes) => Served::Ok { bytes, mime },
        Err(_) => Served::NotFound,
    }
}

fn has_scheme(s: &str) -> bool {
    let Some(colon) = s.find(':') else {
        return false;
    };
    let head = &s[..colon];
    let mut chars = head.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn percent_encode(seg: &str) -> String {
    let mut out = String::new();
    for b in seg.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    fn contract() -> Value {
        let raw = include_str!("../../../src-tauri/tests/fixtures/contract/assets.json");
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn resolve_matches_the_contract() {
        for case in contract()["resolve"].as_array().unwrap() {
            let (doc, src) = (case["doc"].as_str().unwrap(), case["src"].as_str().unwrap());
            let want = case["want"].as_str().map(str::to_string);
            assert_eq!(super::resolve(doc, src), want, "resolve({doc:?}, {src:?})");
        }
    }

    #[test]
    fn relative_matches_the_contract_and_round_trips() {
        let c = contract();
        for case in c["relative"].as_array().unwrap() {
            let (doc, asset) = (
                case["doc"].as_str().unwrap(),
                case["asset"].as_str().unwrap(),
            );
            let got = super::relative(doc, asset);
            assert_eq!(
                got,
                case["want"].as_str().unwrap(),
                "relative({doc:?}, {asset:?})"
            );
            assert_eq!(
                super::resolve(doc, &got).as_deref(),
                Some(asset),
                "round trip {doc:?}"
            );
        }
        let docs = c["round_trip"]["docs"].as_array().unwrap();
        for doc in docs.iter().map(|d| d.as_str().unwrap()) {
            for asset in c["round_trip"]["assets"].as_array().unwrap() {
                let asset = asset.as_str().unwrap();
                let rel = super::relative(doc, asset);
                assert_eq!(
                    super::resolve(doc, &rel).as_deref(),
                    Some(asset),
                    "{doc} → {asset}"
                );
            }
        }
    }

    #[test]
    fn slugs_match_the_contract() {
        for case in contract()["names"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            assert_eq!(
                super::slug(name),
                case["slug"].as_str().unwrap(),
                "slug({name:?})"
            );
        }
        assert_eq!(
            super::file_name("Lantern Festival.PNG", "0f3a9c21b7d4e5f6", "png"),
            "lantern-festival-0f3a9c21b7d4.png"
        );
    }

    #[test]
    fn image_paths() {
        assert!(super::is_image_path("_assets/a.PNG"));
        assert!(super::is_image_path("x.jpeg"));
        assert!(!super::is_image_path("x.svg"));
        assert!(!super::is_image_path("kalem.yaml"));
        assert!(!super::is_image_path("x.png.md"));
    }
}
