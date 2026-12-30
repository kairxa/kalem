use std::path::Path;

use image::ImageFormat;

use super::{Block, Book, CoverData, Division, ImageData};
use crate::assets;
use crate::fs::{ProjectFs, canonical};
use crate::log;

pub fn load_images(book: &mut Book, fs: &dyn ProjectFs, root: &Path) {
    load_images_for(book, fs, root, false);
}

pub fn load_images_bounded(
    book: &mut Book,
    fs: &dyn ProjectFs,
    root: &Path,
    max_images: usize,
    max_pixels: u64,
) -> bool {
    let mut wanted = Vec::new();
    for_images(book, &mut |b| {
        if let Block::Image { asset: Some(a), .. } = b
            && !wanted.contains(a)
        {
            wanted.push(a.clone());
        }
    });
    let mut files: Vec<String> = Vec::new();
    let mut pixel_total = 0u64;
    let mut truncated = false;
    for path in wanted {
        if files.len() >= max_images {
            truncated = true;
            continue;
        }
        let Some((bytes, mime, ext, width, height)) = read_and_decode_bounded(
            fs,
            root,
            &path,
            false,
            max_pixels.saturating_sub(pixel_total),
        ) else {
            truncated = true;
            continue;
        };
        let px = u64::from(width) * u64::from(height);
        pixel_total = pixel_total.saturating_add(px);
        let file = unique_file(&path, ext, &files);
        files.push(file.clone());
        book.assets.insert(
            path.clone(),
            ImageData {
                file,
                mime,
                bytes,
                width,
                height,
            },
        );
    }
    let usable: Vec<String> = book.assets.keys().cloned().collect();
    let mut skipped = 0;
    for_images(book, &mut |b| {
        if let Block::Image { asset, .. } = b {
            if asset.as_ref().is_some_and(|a| !usable.contains(a)) {
                *asset = None;
            }
            if asset.is_none() {
                skipped += 1;
            }
        }
    });
    book.images_skipped = skipped;
    truncated
}

pub fn load_images_for(book: &mut Book, fs: &dyn ProjectFs, root: &Path, for_epub: bool) {
    let mut wanted = Vec::new();
    for_images(book, &mut |b| {
        if let Block::Image { asset: Some(a), .. } = b
            && !wanted.contains(a)
        {
            wanted.push(a.clone());
        }
    });
    let mut files: Vec<String> = Vec::new();
    for path in wanted {
        let Some((bytes, mime, ext, width, height)) = read_and_decode(fs, root, &path, for_epub)
        else {
            continue;
        };
        let file = unique_file(&path, ext, &files);
        files.push(file.clone());
        book.assets.insert(
            path.clone(),
            ImageData {
                file,
                mime,
                bytes,
                width,
                height,
            },
        );
    }
    let usable: Vec<String> = book.assets.keys().cloned().collect();
    let mut skipped = 0;
    for_images(book, &mut |b| {
        if let Block::Image { asset, .. } = b {
            if asset.as_ref().is_some_and(|a| !usable.contains(a)) {
                *asset = None;
            }
            if asset.is_none() {
                skipped += 1;
            }
        }
    });
    book.images_skipped = skipped;
}

pub fn load_cover(book: &mut Book, fs: &dyn ProjectFs, root: &Path) {
    book.cover = None;
    book.cover_skipped = false;
    let Some(raw) = book.cover_path.clone() else {
        return;
    };
    let Some(norm) = assets::normalize_project_image_path(&raw) else {
        log(&format!(
            "kalem.yaml: cover `{raw}` is not a valid project image path, skipping cover"
        ));
        book.cover_skipped = true;
        return;
    };
    if let Some(existing) = book.assets.get(&norm).filter(|d| d.mime != "image/webp") {
        book.cover = Some(CoverData {
            path: norm,
            image: existing.clone(),
        });
        return;
    }
    let Some((bytes, mime, ext, width, height)) = read_and_decode(fs, root, &norm, true) else {
        log(&format!(
            "kalem.yaml: cover `{norm}` could not be read or decoded, skipping cover"
        ));
        book.cover_skipped = true;
        return;
    };
    let taken: Vec<String> = book.assets.values().map(|d| d.file.clone()).collect();
    let file = unique_file(&norm, ext, &taken);
    book.cover = Some(CoverData {
        path: norm,
        image: ImageData {
            file,
            bytes,
            mime,
            width,
            height,
        },
    });
}

fn read_and_decode(
    fs: &dyn ProjectFs,
    root: &Path,
    rel: &str,
    for_epub: bool,
) -> Option<(Vec<u8>, &'static str, &'static str, u32, u32)> {
    read_and_decode_bounded(fs, root, rel, for_epub, u64::MAX)
}

fn read_and_decode_bounded(
    fs: &dyn ProjectFs,
    root: &Path,
    rel: &str,
    for_epub: bool,
    max_pixels: u64,
) -> Option<(Vec<u8>, &'static str, &'static str, u32, u32)> {
    let canon_root = canonical(root)?;
    let mut abs = root.to_path_buf();
    abs.extend(rel.split('/'));
    let canon_target = canonical(&abs)?;
    let rel_canon = canon_target.strip_prefix(&canon_root).ok()?;
    if rel_canon.as_os_str().is_empty()
        || rel_canon
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return None;
    }
    let bytes = fs.read_regular_max(&canon_target, assets::MAX_INPUT).ok()?;
    if bytes.len() as u64 > assets::MAX_INPUT {
        return None;
    }
    let p = assets::probe(&bytes)?;
    let px = u64::from(p.width) * u64::from(p.height);
    if px == 0 || px > max_pixels {
        return None;
    }
    let img = image::load_from_memory_with_format(&bytes, p.format).ok()?;
    let (bytes, mime, ext) = match p.format {
        ImageFormat::Png => (bytes, "image/png", "png"),
        ImageFormat::Jpeg => (bytes, "image/jpeg", "jpg"),
        ImageFormat::Gif => (bytes, "image/gif", "gif"),
        ImageFormat::WebP if for_epub => {
            if img.color().has_alpha() {
                (assets::encode_png(&img).ok()?, "image/png", "png")
            } else {
                (assets::encode_jpeg(&img).ok()?, "image/jpeg", "jpg")
            }
        }
        ImageFormat::WebP => (bytes, "image/webp", "webp"),
        _ => return None,
    };
    Some((bytes, mime, ext, p.width, p.height))
}

fn ext_matches(ext: &str, probed: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    match probed {
        "jpg" => lower == "jpg" || lower == "jpeg",
        other => lower == other,
    }
}

fn unique_file(path: &str, probed_ext: &str, taken: &[String]) -> String {
    let rest = path
        .strip_prefix(&format!("{}/", assets::ASSETS_DIR))
        .unwrap_or(path);
    let base: String = rest
        .chars()
        .map(|c| match c {
            '/' => '-',
            c if c.is_ascii_alphanumeric() || "._-".contains(c) => c,
            _ => '-',
        })
        .collect();
    let (stem, orig_ext) = base.rsplit_once('.').unwrap_or((&base, ""));
    let ext = if ext_matches(orig_ext, probed_ext) {
        orig_ext
    } else {
        probed_ext
    };
    let mut name = format!("{stem}.{ext}");
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = format!("{stem}-{n}.{ext}");
        n += 1;
    }
    name
}

fn for_images(book: &mut Book, f: &mut dyn FnMut(&mut Block)) {
    fn walk(blocks: &mut [Block], f: &mut dyn FnMut(&mut Block)) {
        for b in blocks {
            match b {
                Block::Quote { c } => walk(c, f),
                Block::List { items, .. } => items.iter_mut().for_each(|i| walk(i, f)),
                Block::Image { .. } => f(b),
                _ => {}
            }
        }
    }
    for d in &mut book.divisions {
        let chapters = match d {
            Division::Part { chapters, .. } => chapters.as_mut_slice(),
            Division::Chapter(c) => std::slice::from_mut(c),
        };
        for c in chapters {
            for s in &mut c.scenes {
                walk(&mut s.blocks, f);
            }
        }
    }
    for n in &mut book.notes {
        walk(&mut n.blocks, f);
    }
}
