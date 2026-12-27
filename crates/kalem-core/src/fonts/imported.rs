use std::io;
use std::path::{Path, PathBuf};

use crate::fs::{ProjectFs, StdFs, io_err};
use crate::model::ImportedFont;
use crate::{Error, Result};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_FILES: usize = 32;

fn invalid(message: &str) -> Error {
    Error::Invalid(message.to_owned())
}

fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn path(dir: &Path, id: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        return Err(invalid("invalid imported font id"));
    }
    Ok(dir.join(format!("{id}.font")))
}

fn digest(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn info(bytes: &[u8]) -> Result<ImportedFont> {
    if bytes.len() > MAX_BYTES || bytes.len() < 12 {
        return Err(invalid("font must be at most 8 MiB"));
    }
    if !matches!(&bytes[..4], b"\0\x01\0\0" | b"OTTO") {
        return Err(invalid("choose a single TrueType or OpenType font"));
    }
    let mut db = fontdb::Database::new();
    db.load_font_data(bytes.to_vec());
    let mut faces = db.faces();
    let face = faces.next().ok_or_else(|| invalid("invalid font"))?;
    if faces.next().is_some() {
        return Err(invalid("font collections are not supported"));
    }
    let name = face
        .families
        .first()
        .map(|(name, _)| name.as_str())
        .unwrap_or(&face.post_script_name);
    let family: String = name.chars().filter(|c| !c.is_control()).take(160).collect();
    if family.trim().is_empty() {
        return Err(invalid("font has no family name"));
    }
    Ok(ImportedFont {
        id: digest(bytes),
        family: family.trim().to_owned(),
    })
}

pub fn private_dir(base: &Path, profile: Option<&str>) -> Result<PathBuf> {
    let dir = match profile {
        Some(p) => base.join("profiles").join(p).join("writing-fonts"),
        None => base.join("writing-fonts"),
    };
    for part in dir.ancestors().take_while(|p| *p != base) {
        if StdFs.is_link(part).map_err(|e| io_err(part, e))? {
            return Err(invalid("linked font storage is not supported"));
        }
    }
    Ok(dir)
}

fn ids(dir: &Path) -> Result<Vec<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_err(dir, e)),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_err(dir, e))?;
        let name = entry.file_name();
        if let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".font"))
            && valid_id(id)
        {
            ids.push(id.to_owned());
            if ids.len() > MAX_FILES {
                return Err(invalid("too many imported fonts in storage"));
            }
        }
    }
    ids.sort();
    Ok(ids)
}

pub fn read(dir: &Path, id: &str) -> Result<Vec<u8>> {
    let file = path(dir, id)?;
    let bytes = StdFs
        .read_regular_max(&file, MAX_BYTES as u64)
        .map_err(|e| io_err(&file, e))?;
    if bytes.len() > MAX_BYTES || digest(&bytes) != id {
        return Err(invalid("imported font data does not match its id"));
    }
    Ok(bytes)
}

pub fn list(dir: &Path) -> Result<Vec<ImportedFont>> {
    let mut fonts = Vec::new();
    for id in ids(dir)? {
        if let Ok(bytes) = read(dir, &id)
            && let Ok(font) = info(&bytes)
        {
            fonts.push(font);
        }
    }
    fonts.sort_by(|a, b| {
        a.family
            .to_lowercase()
            .cmp(&b.family.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    Ok(fonts)
}

pub fn import(dir: &Path, encoded: &str) -> Result<ImportedFont> {
    if encoded.len() > MAX_BYTES.div_ceil(3) * 4 {
        return Err(invalid("font must be at most 8 MiB"));
    }
    let bytes = crate::assets::decode_base64(encoded)?;
    let font = info(&bytes)?;
    let file = path(dir, &font.id)?;
    let existing = ids(dir)?;
    if existing.contains(&font.id) {
        read(dir, &font.id)?;
        return Ok(font);
    }
    if existing.len() >= MAX_FILES {
        return Err(invalid("at most 32 fonts can be imported"));
    }
    StdFs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    StdFs.write_new_atomic(&file, &bytes)?;
    Ok(font)
}

pub fn remove(dir: &Path, id: &str) -> Result<()> {
    let file = path(dir, id)?;
    read(dir, id)?;
    StdFs.remove_file(&file).map_err(|e| io_err(&file, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    const FONT: &[u8] =
        include_bytes!("../../../../src-tauri/resources/fonts/LibertinusSerif-Regular.otf");

    #[test]
    fn imports_deduplicates_reads_and_removes_only_the_copy() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("writing-fonts");
        let text = base64::engine::general_purpose::STANDARD.encode(FONT);
        let font = import(&dir, &text).unwrap();
        assert_eq!(font, import(&dir, &text).unwrap());
        assert_eq!(font.id, digest(FONT));
        assert_eq!(list(&dir).unwrap(), vec![font.clone()]);
        assert_eq!(read(&dir, &font.id).unwrap(), FONT);
        remove(&dir, &font.id).unwrap();
        assert!(list(&dir).unwrap().is_empty());
        assert!(read(&dir, &font.id).is_err());
    }

    #[test]
    fn rejects_invalid_ids_and_payloads() {
        let folder = tempfile::tempdir().unwrap();
        assert!(remove(folder.path(), "../settings.json").is_err());
        assert!(read(folder.path(), &"A".repeat(64)).is_err());
        assert!(import(folder.path(), "aGVsbG8=").is_err());
        assert!(import(folder.path(), &"a".repeat(MAX_BYTES.div_ceil(3) * 4 + 1)).is_err());
        assert!(list(folder.path()).unwrap().is_empty());
    }
}
