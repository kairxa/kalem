use super::{ProjectFs, StoreError};
use std::path::Path;

pub(super) fn kind_of(error: &kalem_core::Error) -> std::io::ErrorKind {
    match error {
        kalem_core::Error::Io { source, .. } => source.kind(),
        _ => std::io::ErrorKind::Other,
    }
}

pub(super) fn write(fs: &dyn ProjectFs, path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    write_with_parent(fs, path, || fs.write_atomic(path, bytes))
}

pub(super) fn write_pointer(
    fs: &dyn ProjectFs,
    path: &Path,
    bytes: &[u8],
) -> Result<(), StoreError> {
    write_with_parent(fs, path, || fs.write_atomic_unique(path, bytes))
}

fn write_with_parent(
    fs: &dyn ProjectFs,
    path: &Path,
    write: impl FnOnce() -> kalem_core::Result<()>,
) -> Result<(), StoreError> {
    if let Some(dir) = path.parent() {
        fs.create_dir_all(dir)
            .map_err(|e| StoreError::NotSaved { kind: e.kind() })?;
    }
    write().map_err(|e| StoreError::NotSaved { kind: kind_of(&e) })
}

pub fn write_confirmed(fs: &dyn ProjectFs, path: &Path, state: &[u8]) -> Result<(), StoreError> {
    #[cfg(any(test, feature = "test-hooks"))]
    kalem_core::timing_hooks::at_phase(kalem_core::timing_hooks::Phase::Rewrite);
    match write(fs, path, state) {
        Ok(()) => Ok(()),
        Err(error) => {
            if fs.read(path).is_ok_and(|bytes| bytes == state)
                && path.parent().is_some_and(|dir| fs.sync_dir(dir).is_ok())
            {
                Ok(())
            } else {
                Err(error)
            }
        }
    }
}
