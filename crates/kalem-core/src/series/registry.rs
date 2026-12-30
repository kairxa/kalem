use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{clean_book_number, clean_series_title, generate_series_id, is_valid_series_id};
use crate::fs::{ProjectFs, StdFs, io_err};
use crate::model::{SeriesBookLink, SeriesRecord, SeriesReorderEntry};
use crate::ooxml::zip::read_bounded_stream;
use crate::safe_io::{self, OpenRegularOutcome};
use crate::{Error, Result};

pub const REGISTRY_VERSION: u32 = 1;
pub const MAX_REGISTRY_BYTES: u64 = 1024 * 1024;
pub const MAX_SERIES: usize = 64;
pub const MAX_BOOKS_PER_SERIES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesRegistry {
    pub version: u32,
    pub series: Vec<SeriesRecord>,
}

impl Default for SeriesRegistry {
    fn default() -> Self {
        Self {
            version: REGISTRY_VERSION,
            series: Vec::new(),
        }
    }
}

pub fn load_registry(path: &Path) -> Result<SeriesRegistry> {
    let outcome = match safe_io::open_regular_no_follow(path, MAX_REGISTRY_BYTES) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(SeriesRegistry::default()),
        Err(e) => return Err(io_err(path, e)),
    };
    let file = match outcome {
        OpenRegularOutcome::File { file, .. } => file,
        OpenRegularOutcome::TooBig => {
            return Err(Error::Invalid(
                "series registry exceeds the 1 MB safety limit".into(),
            ));
        }
        OpenRegularOutcome::NotRegular => {
            return Err(Error::Invalid(
                "series registry path is not a regular file".into(),
            ));
        }
        OpenRegularOutcome::NotDownloaded => {
            return Err(Error::Invalid(
                "series registry is not available locally".into(),
            ));
        }
    };
    let Some(bytes) = read_bounded_stream(file, MAX_REGISTRY_BYTES).map_err(|e| io_err(path, e))?
    else {
        return Err(Error::Invalid(
            "series registry exceeds the 1 MB safety limit".into(),
        ));
    };
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(SeriesRegistry::default());
    }
    let reg: SeriesRegistry = serde_json::from_slice(&bytes)
        .map_err(|e| Error::Invalid(format!("series registry could not be read: {e}")))?;
    reg.validate()?;
    Ok(reg)
}

pub fn save_registry(path: &Path, reg: &SeriesRegistry) -> Result<()> {
    reg.validate()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
    }
    if std::fs::symlink_metadata(path)
        .ok()
        .is_some_and(|m| m.file_type().is_symlink())
    {
        return Err(Error::Invalid(
            "refusing to write series registry over a symlink".into(),
        ));
    }
    let bytes = serde_json::to_vec_pretty(reg)
        .map_err(|e| Error::Invalid(format!("series registry serialisation failed: {e}")))?;
    if bytes.len() as u64 > MAX_REGISTRY_BYTES {
        return Err(Error::Invalid(
            "series registry exceeds the 1 MB safety limit".into(),
        ));
    }
    let wrote = StdFs.write_replace_strict_guarded(path, &bytes, &mut || {
        !std::fs::symlink_metadata(path)
            .ok()
            .is_some_and(|m| m.file_type().is_symlink())
    })?;
    if !wrote {
        return Err(Error::Conflict("series_registry_changed".into()));
    }
    Ok(())
}

pub fn canonical_path_string(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

pub fn same_book_path(a: &str, b: &str) -> bool {
    let pa = PathBuf::from(a);
    let pb = PathBuf::from(b);
    match (std::fs::canonicalize(&pa), std::fs::canonicalize(&pb)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => pa == pb,
    }
}

impl SeriesRegistry {
    pub fn validate(&self) -> Result<()> {
        if self.version > REGISTRY_VERSION {
            return Err(Error::Invalid("series_registry_version".into()));
        }
        if self.series.len() > MAX_SERIES {
            return Err(Error::Invalid("series_limit_reached".into()));
        }
        let mut seen_series = std::collections::HashSet::new();
        let mut seen_books = std::collections::HashSet::new();
        for s in &self.series {
            if !is_valid_series_id(&s.id) || !seen_series.insert(s.id.as_str()) {
                return Err(Error::Invalid("series_registry_invalid".into()));
            }
            let _ = clean_series_title(&s.title)?;
            if s.books.len() > MAX_BOOKS_PER_SERIES {
                return Err(Error::Invalid("series_books_limit_reached".into()));
            }
            for b in &s.books {
                if b.project_id.trim().is_empty()
                    || b.path.trim().is_empty()
                    || !seen_books.insert(b.project_id.as_str())
                {
                    return Err(Error::Invalid("series_registry_invalid".into()));
                }
                let _ = clean_book_number(b.book_number.as_deref())?;
            }
        }
        Ok(())
    }

    pub fn find(&self, series_id: &str) -> Option<&SeriesRecord> {
        self.series.iter().find(|s| s.id == series_id)
    }

    pub fn find_mut(&mut self, series_id: &str) -> Option<&mut SeriesRecord> {
        self.series.iter_mut().find(|s| s.id == series_id)
    }

    pub fn find_for_project(&self, project_id: &str) -> Option<&SeriesRecord> {
        self.series
            .iter()
            .find(|s| s.books.iter().any(|b| b.project_id == project_id))
    }

    pub fn create_series(
        &mut self,
        title: &str,
        adopt_id: Option<&str>,
        first_book: Option<SeriesBookLink>,
    ) -> Result<&SeriesRecord> {
        if self.series.len() >= MAX_SERIES {
            return Err(Error::Invalid("series_limit_reached".into()));
        }
        let clean = clean_series_title(title)?;
        let id = match adopt_id {
            Some(existing) if is_valid_series_id(existing) => {
                if self.series.iter().any(|s| s.id == existing) {
                    return Err(Error::Conflict("series_id_exists".into()));
                }
                existing.to_string()
            }
            Some(_) => return Err(Error::Invalid("invalid series_id".into())),
            None => generate_series_id(|cand| self.series.iter().any(|s| s.id == cand)),
        };
        let mut books = Vec::new();
        if let Some(mut b) = first_book {
            b.book_number = clean_book_number(b.book_number.as_deref())?;
            if let Some(other) = self.find_for_project(&b.project_id) {
                return Err(Error::Conflict(format!(
                    "book_already_in_series:{}",
                    other.id
                )));
            }
            books.push(b);
        }
        self.series.push(SeriesRecord {
            id,
            title: clean,
            books,
        });
        Ok(self.series.last().expect("just pushed"))
    }

    pub fn rename_series(&mut self, series_id: &str, title: &str) -> Result<&SeriesRecord> {
        let clean = clean_series_title(title)?;
        let rec = self
            .find_mut(series_id)
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
        rec.title = clean;
        Ok(rec)
    }

    pub fn delete_series(&mut self, series_id: &str) -> Result<()> {
        let before = self.series.len();
        self.series.retain(|s| s.id != series_id);
        if self.series.len() == before {
            return Err(Error::NotFound(format!("series {series_id}")));
        }
        Ok(())
    }

    pub fn link_book(&mut self, series_id: &str, book: SeriesBookLink) -> Result<&SeriesRecord> {
        let num = clean_book_number(book.book_number.as_deref())?;
        for s in &self.series {
            for existing in &s.books {
                if existing.project_id == book.project_id {
                    if !same_book_path(&existing.path, &book.path) {
                        return Err(Error::Conflict("duplicate_project_id".into()));
                    }
                    if s.id == series_id {
                        return Err(Error::Conflict("book_already_linked".into()));
                    }
                    return Err(Error::Conflict(format!("book_already_in_series:{}", s.id)));
                }
            }
        }
        let rec = self
            .find_mut(series_id)
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
        if rec.books.len() >= MAX_BOOKS_PER_SERIES {
            return Err(Error::Invalid("series_books_limit_reached".into()));
        }
        rec.books.push(SeriesBookLink {
            book_number: num,
            ..book
        });
        Ok(rec)
    }

    pub fn unlink_book(&mut self, series_id: &str, project_id: &str) -> Result<&SeriesRecord> {
        let rec = self
            .find_mut(series_id)
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
        let before = rec.books.len();
        rec.books.retain(|b| b.project_id != project_id);
        if rec.books.len() == before {
            return Err(Error::NotFound(format!("book {project_id}")));
        }
        Ok(rec)
    }

    pub fn reorder_books(
        &mut self,
        series_id: &str,
        ordered: &[SeriesReorderEntry],
    ) -> Result<&SeriesRecord> {
        let rec = self
            .find_mut(series_id)
            .ok_or_else(|| Error::NotFound(format!("series {series_id}")))?;
        if ordered.len() != rec.books.len() {
            return Err(Error::Invalid(
                "reorder list must contain all series books".into(),
            ));
        }
        let mut next = Vec::with_capacity(rec.books.len());
        let mut seen = std::collections::HashSet::new();
        for item in ordered {
            if !seen.insert(item.project_id.as_str()) {
                return Err(Error::Invalid("duplicate project_id in reorder".into()));
            }
            let Some(orig) = rec.books.iter().find(|b| b.project_id == item.project_id) else {
                return Err(Error::NotFound(format!("book {}", item.project_id)));
            };
            let num = clean_book_number(item.book_number.as_deref())?;
            next.push(SeriesBookLink {
                book_number: num,
                ..orig.clone()
            });
        }
        rec.books = next;
        Ok(rec)
    }
}
