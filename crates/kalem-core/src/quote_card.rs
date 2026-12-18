use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::assets::decode_base64;
use crate::export as core_export;
use crate::fs::{StdFs, canonical, io_err};
use crate::safe_io::is_unsafe_link_or_junction;
use crate::{Error, Result};

pub const MAX_QUOTE_CARD_PNG_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_QUOTE_CARD_B64_BYTES: usize = MAX_QUOTE_CARD_PNG_BYTES.div_ceil(3) * 4;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const PERMITTED_DIMS: [(u32, u32); 3] = [(1080, 1080), (1080, 1350), (1600, 900)];

pub fn validate_png_bytes(bytes: &[u8]) -> Result<(u32, u32)> {
    if bytes.is_empty() || bytes.len() > MAX_QUOTE_CARD_PNG_BYTES {
        return Err(Error::Invalid("quote card PNG exceeds size limit".into()));
    }
    if bytes.len() < 33 || bytes[..8] != PNG_SIGNATURE {
        return Err(Error::Invalid("invalid PNG signature".into()));
    }
    let ihdr_len = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if ihdr_len != 13 || &bytes[12..16] != b"IHDR" {
        return Err(Error::Invalid("missing PNG IHDR chunk".into()));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if !PERMITTED_DIMS.contains(&(width, height)) {
        return Err(Error::Invalid(
            "unsupported quote card PNG dimensions".into(),
        ));
    }
    let mut pos: usize = 8;
    let mut saw_iend = false;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let next = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or_else(|| Error::Invalid("corrupt PNG chunk length".into()))?;
        if next > bytes.len() {
            return Err(Error::Invalid("truncated PNG chunk".into()));
        }
        pos = next;
        if kind == b"IEND" {
            if len != 0 || pos != bytes.len() {
                return Err(Error::Invalid("malformed PNG IEND chunk".into()));
            }
            saw_iend = true;
            break;
        }
    }
    if !saw_iend {
        return Err(Error::Invalid("missing PNG IEND chunk".into()));
    }
    Ok((width, height))
}

pub fn validate_and_decode_quote_card_png(png_base64: &str) -> Result<Vec<u8>> {
    if png_base64.len() > MAX_QUOTE_CARD_B64_BYTES {
        return Err(Error::Invalid(
            "quote card payload exceeds size limit".into(),
        ));
    }
    let trimmed = png_base64.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid("quote card payload is empty".into()));
    }
    let bytes = decode_base64(trimmed)?;
    validate_png_bytes(&bytes)?;
    Ok(bytes)
}

pub fn sanitize_quote_card_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    let without_ext = if trimmed.len() >= 4
        && trimmed
            .get(trimmed.len() - 4..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(".png"))
    {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    };
    let mut capped = String::new();
    for ch in without_ext.chars() {
        if capped.len() + ch.len_utf8() > 80 {
            break;
        }
        capped.push(ch);
    }
    let safe_stem = capped.trim().trim_matches('.');
    if safe_stem.is_empty() || safe_stem.contains("..") {
        "kalem-quote.png".to_string()
    } else {
        format!("{safe_stem}.png")
    }
}

fn has_bad_components(path: &Path) -> bool {
    if !path.is_absolute() {
        return true;
    }
    let raw = path.to_string_lossy();
    if raw.ends_with('/') || raw.ends_with('\\') {
        return true;
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return true;
        }
        if let Component::Normal(part) = comp {
            let s = part.to_string_lossy();
            if s.contains('\0') || (cfg!(target_os = "windows") && s.contains(':')) {
                return true;
            }
        }
    }
    false
}

fn sync_parent_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    if let Some(parent) = path.parent()
        && let Ok(dir) = std::fs::File::open(parent)
    {
        dir.sync_all().map_err(|e| io_err(parent, e))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub fn write_exclusive_no_clobber(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = match opts.open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(Error::AlreadyExists(path.to_path_buf()));
        }
        Err(e) => return Err(io_err(path, e)),
    };
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(io_err(path, e));
    }
    drop(file);
    sync_parent_dir(path)
}

pub fn save_quote_card_desktop(
    project_root: Option<&Path>,
    out_path: &Path,
    bytes: &[u8],
) -> Result<String> {
    validate_png_bytes(bytes)?;
    if has_bad_components(out_path) {
        return Err(Error::Invalid("invalid quote card output path".into()));
    }
    let forced_path: PathBuf = core_export::force_extension(out_path, "png");
    let forced_changed = forced_path != out_path;
    let parent = forced_path
        .parent()
        .ok_or_else(|| Error::Invalid("missing output parent directory".into()))?;
    let file_name = forced_path
        .file_name()
        .ok_or_else(|| Error::Invalid("missing output file name".into()))?;
    let parent_meta = std::fs::symlink_metadata(parent)
        .map_err(|_| Error::NotFound(format!("output folder not found: {}", parent.display())))?;
    if is_unsafe_link_or_junction(parent).unwrap_or(true) || !parent_meta.is_dir() {
        return Err(Error::Invalid(
            "refusing to save into a symlink or junction folder".into(),
        ));
    }
    let canon_parent = std::fs::canonicalize(parent).map_err(|e| io_err(parent, e))?;
    let safe_final_path = canon_parent.join(file_name);
    if let Some(root) = project_root {
        core_export::check_target(root, out_path, canonical)?;
        core_export::check_target(root, &safe_final_path, canonical)?;
    }
    if is_unsafe_link_or_junction(&safe_final_path).unwrap_or(true) {
        return Err(Error::Invalid(
            "refusing to save through a symlink or junction".into(),
        ));
    }
    if forced_changed {
        write_exclusive_no_clobber(&safe_final_path, bytes)?;
    } else {
        core_export::write_output(&StdFs, &safe_final_path, bytes)?;
    }
    Ok(safe_final_path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn minimal_png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&PNG_SIGNATURE);
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&[8, 6, 0, 0, 0]);
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(b"IEND");
        out.extend_from_slice(&0u32.to_be_bytes());
        out
    }

    #[test]
    fn validates_png_dimensions_and_rejects_bad_payloads() {
        for (w, h) in PERMITTED_DIMS {
            let png = minimal_png(w, h);
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
            let decoded = validate_and_decode_quote_card_png(&b64).unwrap();
            assert_eq!(decoded, png);
        }
        assert!(validate_png_bytes(b"not a png").is_err());
        assert!(validate_png_bytes(&minimal_png(640, 480)).is_err());
        let mut truncated = minimal_png(1080, 1080);
        truncated.pop();
        assert!(validate_png_bytes(&truncated).is_err());
        let huge = "A".repeat(MAX_QUOTE_CARD_B64_BYTES + 4);
        assert!(validate_and_decode_quote_card_png(&huge).is_err());
    }

    #[test]
    fn sanitizes_filenames() {
        assert_eq!(
            sanitize_quote_card_filename("../../etc/passwd"),
            "etcpasswd.png"
        );
        assert_eq!(
            sanitize_quote_card_filename("The Lantern Ferry.png"),
            "The Lantern Ferry.png"
        );
        assert_eq!(sanitize_quote_card_filename("..."), "kalem-quote.png");
        assert_eq!(sanitize_quote_card_filename("a..b"), "kalem-quote.png");
        assert_eq!(sanitize_quote_card_filename("Lantern.Png"), "Lantern.png");
        assert_eq!(sanitize_quote_card_filename("日本"), "日本.png");
        assert_eq!(sanitize_quote_card_filename("日本語"), "日本語.png");
        assert_eq!(sanitize_quote_card_filename("Über"), "Über.png");
        assert_eq!(sanitize_quote_card_filename("éabc"), "éabc.png");
        assert_eq!(sanitize_quote_card_filename("🏮a"), "🏮a.png");
        let dot_at_80 = format!("{}.extra.png", "a".repeat(79));
        let sanitized = sanitize_quote_card_filename(&dot_at_80);
        assert!(!sanitized.contains(".."));
        assert!(sanitized.ends_with(".png"));
        let emoji_long = "🏮".repeat(80);
        assert!(sanitize_quote_card_filename(&emoji_long).len() <= 84);
    }

    #[test]
    fn forced_extension_uses_strict_exclusive_publish_and_blocks_project_paths() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("book");
        std::fs::create_dir_all(proj.join("manuscript")).unwrap();
        std::fs::create_dir_all(proj.join("_assets")).unwrap();
        let out_dir = dir.path().join("exports");
        std::fs::create_dir_all(&out_dir).unwrap();
        let png = minimal_png(1080, 1080);

        let inside_ms = proj.join("manuscript").join("quote.png");
        assert!(save_quote_card_desktop(Some(&proj), &inside_ms, &png).is_err());
        let inside_assets = proj.join("_assets").join("quote.png");
        assert!(save_quote_card_desktop(Some(&proj), &inside_assets, &png).is_err());
        let inside_kalem = proj.join(".kalem").join("quote.png");
        assert!(save_quote_card_desktop(Some(&proj), &inside_kalem, &png).is_err());
        let trailing_sep = PathBuf::from(format!("{}/", out_dir.display()));
        assert!(save_quote_card_desktop(Some(&proj), &trailing_sep, &png).is_err());
        let mut with_trailing = minimal_png(1080, 1080);
        with_trailing.extend_from_slice(b"junk");
        assert!(validate_png_bytes(&with_trailing).is_err());

        let existing = out_dir.join("chapter.png");
        std::fs::write(&existing, b"keep-me").unwrap();
        let unforced_stem = out_dir.join("chapter");
        let err = save_quote_card_desktop(Some(&proj), &unforced_stem, &png).unwrap_err();
        assert!(matches!(err, Error::AlreadyExists(_)));
        assert_eq!(std::fs::read(&existing).unwrap(), b"keep-me");

        let fresh_stem = out_dir.join("fresh");
        let saved = save_quote_card_desktop(Some(&proj), &fresh_stem, &png).unwrap();
        assert!(saved.ends_with("fresh.png"));
        assert_eq!(std::fs::read(&saved).unwrap(), png);

        let confirmed = out_dir.join("chapter.png");
        save_quote_card_desktop(Some(&proj), &confirmed, &png).unwrap();
        assert_eq!(std::fs::read(&confirmed).unwrap(), png);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_parent_and_symlink_destination() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let real_dir = dir.path().join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let link_dir = dir.path().join("linkdir");
        symlink(&real_dir, &link_dir).unwrap();
        let png = minimal_png(1080, 1080);

        assert!(save_quote_card_desktop(None, &link_dir.join("q.png"), &png).is_err());

        let target = real_dir.join("victim.png");
        std::fs::write(&target, b"victim").unwrap();
        let link_file = real_dir.join("alias.png");
        symlink(&target, &link_file).unwrap();
        assert!(save_quote_card_desktop(None, &link_file, &png).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"victim");
    }
}
