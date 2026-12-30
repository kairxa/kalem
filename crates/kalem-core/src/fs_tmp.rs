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

pub(super) fn write_private_synced_std(path: &Path, data: &[u8]) -> io::Result<Option<(u64, u64)>> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    let ident = fstat_ident(&file)?;
    let res = super::write_in_steps(&mut file, data, super::SYNC_STEP);
    drop(file);
    if let Err(e) = res {
        if let Some(expected) = ident
            && crate::safe_io::file_identity(path).ok() == Some(expected)
        {
            let _ = std::fs::remove_file(path);
        }
        return Err(e);
    }
    Ok(ident)
}

pub(super) fn fstat_ident(file: &std::fs::File) -> io::Result<Option<(u64, u64)>> {
    crate::safe_io::file_handle_identity(file).map(Some)
}

pub(super) struct PublishIdent {
    enforced: bool,
    parent: Option<(u64, u64)>,
    tmp: Option<(u64, u64)>,
}

impl PublishIdent {
    pub(super) fn capture_parent(target: &Path) -> Option<(u64, u64)> {
        target
            .parent()
            .and_then(|p| crate::safe_io::dir_identity(p).ok())
    }

    pub(super) fn capture_with_parent(
        parent: Option<(u64, u64)>,
        staged_fd_ident: Option<(u64, u64)>,
    ) -> Self {
        match staged_fd_ident {
            Some(tmp_id) => Self {
                enforced: true,
                parent,
                tmp: Some(tmp_id),
            },
            None => Self {
                enforced: false,
                parent: None,
                tmp: None,
            },
        }
    }

    pub(super) fn tmp_still_owned(&self, tmp: &Path) -> bool {
        if !self.enforced {
            return true;
        }
        self.tmp.is_some() && crate::safe_io::file_identity(tmp).ok() == self.tmp
    }

    pub(super) fn matches(&self, tmp: &Path, target: &Path) -> bool {
        if !self.enforced {
            return true;
        }
        let (Some(want_parent), Some(want_tmp)) = (self.parent, self.tmp) else {
            return false;
        };
        target
            .parent()
            .and_then(|p| crate::safe_io::dir_identity(p).ok())
            == Some(want_parent)
            && crate::safe_io::file_identity(tmp).ok() == Some(want_tmp)
    }
}

fn stage_unique_private(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    data: &[u8],
) -> Result<(PathBuf, Option<(u64, u64)>)> {
    for _ in 0..16 {
        let tmp = unique_tmp(fs, path)?;
        match fs.write_private_synced(&tmp, data) {
            Ok(id) => return Ok((tmp, id)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io_err(&tmp, e)),
        }
    }
    Err(Error::Invalid(
        "could not allocate a fresh temporary file".into(),
    ))
}

pub(super) fn publish_replace_strict_guarded(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    data: &[u8],
    guard: &mut dyn FnMut() -> bool,
) -> Result<bool> {
    let parent_id = PublishIdent::capture_parent(path);
    let (tmp, staged_id) = stage_unique_private(fs, path, data)?;
    let ident = PublishIdent::capture_with_parent(parent_id, staged_id);
    if !ident.matches(&tmp, path) {
        if ident.tmp_still_owned(&tmp) {
            remove_non_link(fs, &tmp);
        }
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
            if ident.tmp_still_owned(&tmp) {
                remove_non_link(fs, &tmp);
            }
            other
        }
    }
}

pub(super) fn publish_new_strict_guarded(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    data: &[u8],
    guard: &mut dyn FnMut() -> bool,
) -> Result<bool> {
    let parent_id = PublishIdent::capture_parent(path);
    let (tmp, staged_id) = stage_unique_private(fs, path, data)?;
    let ident = PublishIdent::capture_with_parent(parent_id, staged_id);
    if !ident.matches(&tmp, path) {
        if ident.tmp_still_owned(&tmp) {
            remove_non_link(fs, &tmp);
        }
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
                    if ident.tmp_still_owned(&tmp) {
                        let _ = fs.remove_file(&tmp);
                    }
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
            if ident.tmp_still_owned(&tmp) {
                remove_non_link(fs, &tmp);
            }
            other
        }
    }
}
