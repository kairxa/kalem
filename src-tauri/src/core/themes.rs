use std::io;
use std::path::Path;

use unicode_normalization::UnicodeNormalization;

use crate::core::fs::{Entry, ProjectFs, io_err};
use crate::core::model::{ThemeFile, ThemeFileError, ThemesListing};
use crate::core::{Error, Result, log};

pub const MAX_BYTES: u64 = 65_536;
pub const MAX_FILES: usize = 100;
const MAX_NAME: usize = 40;
pub const REMOVED_DIR: &str = "removed";

pub const REFUSALS: &[(&str, &str)] = &[
    ("not_absolute", "the theme file's path must be absolute"),
    ("not_file", "not a file"),
    ("not_json_ext", "a theme file's name must end in .json"),
    ("too_large", "a theme file can be at most 65,536 bytes"),
    ("not_utf8", "a theme file must be UTF-8 text"),
    ("bad_file", "not a file of the themes folder"),
];

pub fn refused(code: &str) -> Error {
    let (_, m) = REFUSALS
        .iter()
        .find(|(c, _)| *c == code)
        .expect("a known refusal code");
    Error::Invalid((*m).to_string())
}

fn is_json_name(name: &str) -> bool {
    name.len() > 5
        && name.is_char_boundary(name.len() - 5)
        && name[name.len() - 5..].eq_ignore_ascii_case(".json")
}

fn is_listed_name(name: &str) -> bool {
    !name.starts_with('.') && is_json_name(name)
}

pub fn list(fs: &dyn ProjectFs, dir: &Path) -> Result<ThemesListing> {
    let entries = match fs.list(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(io_err(dir, e)),
    };
    let mut themes: Vec<Entry> = entries
        .into_iter()
        .filter(|e| e.is_file && is_listed_name(&e.name))
        .filter(|e| !fs.is_link(&dir.join(&e.name)).unwrap_or(true))
        .collect();
    themes.sort_by(|a, b| (a.name.to_lowercase(), &a.name).cmp(&(b.name.to_lowercase(), &b.name)));
    if themes.len() > MAX_FILES {
        log(&format!(
            "themes: {} files in {}; only the first {MAX_FILES} are listed",
            themes.len(),
            dir.display()
        ));
        themes.truncate(MAX_FILES);
    }
    let files = themes
        .iter()
        .map(|e| read_one(fs, dir, &e.name, e.size))
        .collect();
    Ok(ThemesListing {
        dir: dir.display().to_string(),
        files,
    })
}

fn read_one(fs: &dyn ProjectFs, dir: &Path, name: &str, size: u64) -> ThemeFile {
    let bytes = u32::try_from(size).unwrap_or(u32::MAX);
    let answer = |text: Option<String>, error: Option<ThemeFileError>| ThemeFile {
        file: name.to_string(),
        bytes,
        text,
        error,
    };
    if size > MAX_BYTES {
        return answer(None, Some(ThemeFileError::TooLarge));
    }
    match fs.read_max(&dir.join(name), MAX_BYTES) {
        Err(_) => answer(None, Some(ThemeFileError::Unreadable)),
        Ok(data) if data.len() as u64 > MAX_BYTES => answer(None, Some(ThemeFileError::TooLarge)),
        Ok(data) => match text_of(data) {
            Some(text) => answer(Some(text), None),
            None => answer(None, Some(ThemeFileError::NotUtf8)),
        },
    }
}

fn text_of(data: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(data).ok()?;
    Some(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

pub fn import(fs: &dyn ProjectFs, dir: &Path, source: &Path, replace: bool) -> Result<ThemeFile> {
    if !source.is_absolute() {
        return Err(refused("not_absolute"));
    }
    let not_found = || Error::NotFound(source.display().to_string());
    let entry = fs
        .stat(source)
        .map_err(|e| io_err(source, e))?
        .ok_or_else(not_found)?;
    if !entry.is_file {
        return Err(refused("not_file"));
    }
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !is_json_name(&name) {
        return Err(refused("not_json_ext"));
    }
    if entry.size > MAX_BYTES {
        return Err(refused("too_large"));
    }
    let data = fs.read_max(source, MAX_BYTES).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => not_found(),
        _ => io_err(source, e),
    })?;
    if data.len() as u64 > MAX_BYTES {
        return Err(refused("too_large"));
    }
    let bytes = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let text = text_of(data.clone()).ok_or_else(|| refused("not_utf8"))?;
    let file = file_name(&name);
    let target = dir.join(&file);
    let answer = ThemeFile {
        file,
        bytes,
        text: Some(text),
        error: None,
    };
    if let Some(there) = fs.stat(&target).map_err(|e| io_err(&target, e))? {
        let same = there.is_file
            && there.size == data.len() as u64
            && fs.read_max(&target, MAX_BYTES).is_ok_and(|old| old == data);
        if same {
            return Ok(answer);
        }
        if !replace {
            return Err(Error::AlreadyExists(target));
        }
        if there.is_file && !fs.is_link(&target).map_err(|e| io_err(&target, e))? {
            put_aside(fs, dir, &answer.file)?;
        }
    }
    fs.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    fs.write_atomic(&target, &data)?;
    Ok(answer)
}

pub fn remove(fs: &dyn ProjectFs, dir: &Path, file: &str) -> Result<ThemesListing> {
    let bad = file.is_empty() || file.contains(['/', '\\', ':', '\0']) || !is_listed_name(file);
    if bad {
        return Err(refused("bad_file"));
    }
    let path = dir.join(file);
    if fs.is_link(&path).map_err(|e| io_err(&path, e))? {
        return Err(refused("bad_file"));
    }
    match fs.stat(&path).map_err(|e| io_err(&path, e))? {
        None => return Err(Error::NotFound(file.to_string())),
        Some(e) if !e.is_file => return Err(refused("bad_file")),
        Some(_) => {}
    }
    put_aside(fs, dir, file)?;
    list(fs, dir)
}

fn put_aside(fs: &dyn ProjectFs, dir: &Path, file: &str) -> Result<()> {
    let removed = dir.join(REMOVED_DIR);
    fs.create_dir_all(&removed)
        .map_err(|e| io_err(&removed, e))?;
    fs.rename(&dir.join(file), &removed.join(file))
}

pub fn file_name(source_name: &str) -> String {
    let stem = if is_json_name(source_name) {
        &source_name[..source_name.len() - 5]
    } else {
        source_name
    };
    let mut out = String::new();
    for c in stem.nfkd().filter(char::is_ascii) {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut slug = out.trim_matches('-').to_string();
    slug.truncate(MAX_NAME);
    let slug = slug.trim_matches('-');
    format!("{}.json", if slug.is_empty() { "theme" } else { slug })
}
