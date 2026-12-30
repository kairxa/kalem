use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::{ProjectFs, TMP_SUFFIX, is_busy};
use crate::{Error, Result};

pub(super) fn retry_busy<T>(
    delays: &[Duration],
    mut attempt: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let mut delays = delays.iter();
    loop {
        match attempt() {
            Err(e) if is_busy(&e) => match delays.next() {
                Some(delay) => std::thread::sleep(*delay),
                None => return Err(e),
            },
            result => return result,
        }
    }
}

pub(super) fn rename_error(from: &Path, to: &Path, e: io::Error) -> Error {
    if is_busy(&e) {
        Error::Busy(to.to_path_buf())
    } else {
        io_err(from, e)
    }
}

pub(super) fn path_is_free(fs: &(impl ProjectFs + ?Sized), path: &Path) -> io::Result<bool> {
    Ok(!fs.is_link(path)? && fs.stat(path)?.is_none())
}

pub fn unique_tmp(fs: &(impl ProjectFs + ?Sized), path: &Path) -> Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    unused_tmp_path(fs, path, &NEXT)
}

pub(super) fn unused_tmp_path(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    nonce: &AtomicU64,
) -> Result<PathBuf> {
    loop {
        let tmp = nonce_tmp_path(path, nonce.fetch_add(1, Ordering::Relaxed));
        if path_is_free(fs, &tmp).map_err(|e| io_err(&tmp, e))? {
            return Ok(tmp);
        }
    }
}

pub(super) fn nonce_tmp_path(path: &Path, nonce: u64) -> PathBuf {
    path.with_file_name(format!(
        ".kalem.{:x}.{nonce:x}{TMP_SUFFIX}",
        std::process::id()
    ))
}

pub(super) fn remove_non_link(fs: &(impl ProjectFs + ?Sized), path: &Path) {
    if !fs.is_link(path).unwrap_or(true) {
        let _ = fs.remove_file(path);
    }
}

pub fn tmp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(TMP_SUFFIX);
    PathBuf::from(s)
}

pub fn canonical(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok()
}

pub fn io_err(path: &Path, source: io::Error) -> Error {
    Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Debug)]
pub(super) struct DirOpenFailed(pub(super) io::Error);

impl std::fmt::Display for DirOpenFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for DirOpenFailed {}

#[cfg(feature = "sync")]
pub(super) fn write_private_synced_std(path: &Path, data: &[u8]) -> io::Result<Option<(u64, u64)>> {
    let mut ident = None;
    super::write_fresh_tmp(path, true, |f| {
        super::write_in_steps(f, data, super::SYNC_STEP)?;
        ident = fstat_ident(f)?;
        Ok(())
    })?;
    Ok(ident)
}

#[cfg(feature = "sync")]
pub(super) fn fstat_ident(file: &std::fs::File) -> io::Result<Option<(u64, u64)>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata()?;
        Ok(Some((meta.dev(), meta.ino())))
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        Ok(None)
    }
}

#[cfg(feature = "sync")]
pub(super) struct PublishIdent {
    #[cfg(unix)]
    enforced: bool,
    #[cfg(unix)]
    parent: Option<(u64, u64)>,
    #[cfg(unix)]
    tmp: Option<(u64, u64)>,
}

#[cfg(feature = "sync")]
impl PublishIdent {
    pub(super) fn capture(staged_fd_ident: Option<(u64, u64)>, target: &Path) -> Self {
        #[cfg(unix)]
        {
            match staged_fd_ident {
                Some(tmp_id) => Self {
                    enforced: true,
                    parent: target.parent().and_then(unix_ident),
                    tmp: Some(tmp_id),
                },
                None => Self {
                    enforced: false,
                    parent: None,
                    tmp: None,
                },
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (staged_fd_ident, target);
            Self {}
        }
    }

    pub(super) fn matches(&self, tmp: &Path, target: &Path) -> bool {
        #[cfg(unix)]
        {
            if !self.enforced {
                return true;
            }
            let (Some(want_parent), Some(want_tmp)) = (self.parent, self.tmp) else {
                return false;
            };
            target.parent().and_then(unix_ident) == Some(want_parent)
                && unix_ident(tmp) == Some(want_tmp)
        }
        #[cfg(not(unix))]
        {
            let _ = (tmp, target);
            true
        }
    }
}

#[cfg(all(feature = "sync", unix))]
fn unix_ident(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    Some((meta.dev(), meta.ino()))
}

#[cfg(feature = "sync")]
pub(super) fn publish_replace_strict_guarded(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    data: &[u8],
    guard: &mut dyn FnMut() -> bool,
) -> Result<bool> {
    let tmp = unique_tmp(fs, path)?;
    let staged_id = match fs.write_private_synced(&tmp, data) {
        Ok(id) => id,
        Err(e) => {
            remove_non_link(fs, &tmp);
            return Err(io_err(&tmp, e));
        }
    };
    let ident = PublishIdent::capture(staged_id, path);
    if !ident.matches(&tmp, path) {
        remove_non_link(fs, &tmp);
        return Ok(false);
    }
    let published = fs.rename_guarded(&tmp, path, &mut || ident.matches(&tmp, path) && guard());
    match published {
        Ok(true) => {
            if let Some(dir) = path.parent() {
                fs.sync_dir(dir).map_err(|e| io_err(dir, e))?;
            }
            Ok(true)
        }
        other => {
            remove_non_link(fs, &tmp);
            other
        }
    }
}

#[cfg(feature = "sync")]
pub(super) fn publish_new_strict_guarded(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    data: &[u8],
    guard: &mut dyn FnMut() -> bool,
) -> Result<bool> {
    let tmp = unique_tmp(fs, path)?;
    let staged_id = match fs.write_private_synced(&tmp, data) {
        Ok(id) => id,
        Err(e) => {
            remove_non_link(fs, &tmp);
            return Err(io_err(&tmp, e));
        }
    };
    let ident = PublishIdent::capture(staged_id, path);
    if !ident.matches(&tmp, path) {
        remove_non_link(fs, &tmp);
        return Ok(false);
    }
    let published = retry_busy(fs.retry_delays(), || {
        if !ident.matches(&tmp, path) || !guard() {
            return Ok(false);
        }
        match fs.rename_new_once(&tmp, path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                if !ident.matches(&tmp, path) || !guard() {
                    return Ok(false);
                }
                fs.link_new_once(&tmp, path).map(|()| {
                    let _ = fs.remove_file(&tmp);
                    true
                })
            }
            Err(e) => Err(e),
        }
    })
    .map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            Error::AlreadyExists(path.to_path_buf())
        } else {
            rename_error(&tmp, path, e)
        }
    });
    match published {
        Ok(true) => {
            if let Some(dir) = path.parent() {
                fs.sync_dir(dir).map_err(|e| io_err(dir, e))?;
            }
            Ok(true)
        }
        other => {
            remove_non_link(fs, &tmp);
            other
        }
    }
}
