use std::path::{Path, PathBuf};

use crate::{Error, Result};

#[cfg(test)]
pub(crate) use crate::safe_io::is_allowed_reparse_tag;
pub use crate::safe_io::{
    BoundedSeekFile, OpenRegularOutcome, is_unsafe_link_or_junction, open_regular_no_follow,
};

pub fn norm_path(path: &Path) -> String {
    let raw = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = raw.to_string_lossy().replace('\\', "/");
    let stripped = if let Some(unc) = s.strip_prefix("//?/UNC/") {
        format!("//{unc}")
    } else if let Some(rest) = s.strip_prefix("//?/") {
        rest.to_string()
    } else {
        s
    };
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        stripped.to_ascii_lowercase()
    } else {
        stripped
    }
}

fn home_dir_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .and_then(|p| std::fs::canonicalize(p).ok())
}

pub fn validate_linked_folder(folder: &Path, project_root: &Path) -> Result<PathBuf> {
    if !folder.is_absolute() {
        return Err(Error::Invalid(
            "linked folder must be an absolute path".into(),
        ));
    }
    let sym = std::fs::symlink_metadata(folder)
        .map_err(|_| Error::NotFound(format!("linked folder not found: {}", folder.display())))?;
    let unsafe_link = is_unsafe_link_or_junction(folder).unwrap_or(true);
    if unsafe_link || !sym.is_dir() {
        return Err(Error::Invalid(
            "linked folder must be a real directory (not a symlink or junction)".into(),
        ));
    }
    let canon = std::fs::canonicalize(folder)
        .map_err(|_| Error::NotFound(format!("linked folder not found: {}", folder.display())))?;
    if canon.parent().is_none() {
        return Err(Error::Invalid("cannot link a filesystem root".into()));
    }
    if let Some(home) = home_dir_path()
        && norm_path(&canon) == norm_path(&home)
    {
        return Err(Error::Invalid("cannot link the home directory root".into()));
    }
    let root_canon =
        std::fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
    let folder_norm = norm_path(&canon);
    let root_norm = norm_path(&root_canon);
    let root_prefix = format!("{root_norm}/");
    if folder_norm == root_norm || folder_norm.starts_with(&root_prefix) {
        return Err(Error::Invalid(
            "linked folder cannot be inside the project folder".into(),
        ));
    }
    Ok(canon)
}
