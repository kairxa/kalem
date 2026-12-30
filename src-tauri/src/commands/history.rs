use tauri::State;

use super::AppState;
use crate::core::IpcError;
use crate::core::model::{
    CheckpointReason, Diff, DiffGranularity, HistoryStatus, RestoreResult, Version, VersionDoc,
};

#[tauri::command]
pub async fn history_status(state: State<'_, AppState>) -> Result<HistoryStatus, IpcError> {
    Ok(state.shared()?.history_status()?)
}

#[tauri::command]
pub async fn history_list(
    state: State<'_, AppState>,
    id: Option<String>,
) -> Result<Vec<Version>, IpcError> {
    Ok(state.shared()?.history_list(id.as_deref())?)
}

#[tauri::command]
pub async fn history_changes(
    state: State<'_, AppState>,
    version: String,
    to: Option<String>,
) -> Result<Vec<VersionDoc>, IpcError> {
    Ok(state
        .shared()?
        .history_changes_between(&version, to.as_deref())?)
}

#[tauri::command]
pub async fn history_checkpoint(
    state: State<'_, AppState>,
    reason: CheckpointReason,
) -> Result<Option<Version>, IpcError> {
    Ok(state.shared()?.history_checkpoint(reason)?)
}

#[tauri::command]
pub async fn history_snapshot(
    state: State<'_, AppState>,
    title: Option<String>,
) -> Result<Version, IpcError> {
    Ok(state.shared()?.history_snapshot(title.as_deref())?)
}

#[tauri::command]
pub async fn history_compare(
    state: State<'_, AppState>,
    id: String,
    from: String,
    to: Option<String>,
    granularity: DiffGranularity,
) -> Result<Diff, IpcError> {
    Ok(state
        .shared()?
        .history_compare(&id, &from, to.as_deref(), granularity)?)
}

#[tauri::command]
pub async fn history_restore(
    state: State<'_, AppState>,
    id: Option<String>,
    version: String,
) -> Result<RestoreResult, IpcError> {
    let _busy = crate::core::busy::hold();
    Ok(state.shared()?.history_restore(id.as_deref(), &version)?)
}

pub(super) fn refresh_sync_roots() {
    let roots = onedrive_registry_roots();
    if !roots.is_empty() {
        crate::core::log(&format!(
            "OneDrive folders from the registry: {}",
            roots.len()
        ));
    }
    crate::core::project::syncroot::set_registry_roots(roots);
}

pub(super) fn onedrive_registry_roots() -> Vec<std::path::PathBuf> {
    #[cfg(windows)]
    {
        registry::values_under(registry::PROVIDERS, "MountPoint")
            .into_iter()
            .chain(registry::values_under(registry::ACCOUNTS, "UserFolder"))
            .map(std::path::PathBuf::from)
            .collect()
    }
    #[cfg(not(windows))]
    Vec::new()
}

#[cfg(windows)]
mod registry {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
        RegOpenKeyExW,
    };

    pub const PROVIDERS: &str = r"Software\SyncEngines\Providers\OneDrive";
    pub const ACCOUNTS: &str = r"Software\Microsoft\OneDrive\Accounts";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn values_under(parent: &str, value: &str) -> Vec<String> {
        let parent = wide(parent);
        let mut key: HKEY = null_mut();
        // SAFETY: `parent` is NUL-terminated and outlives the call; `key` receives a handle that is closed below.
        let rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, parent.as_ptr(), 0, KEY_READ, &mut key) };
        if rc != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut names = Vec::new();
        for i in 0..1024 {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` holds `len` characters; the optional out-parameters are null.
            let rc = unsafe {
                RegEnumKeyExW(
                    key,
                    i,
                    buf.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if rc == ERROR_MORE_DATA {
                continue;
            }
            if rc != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(
                &buf[..(len as usize).min(buf.len())],
            ));
        }
        let out = names
            .iter()
            .filter_map(|n| string_value(key, n, value))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        // SAFETY: `key` was opened above and is closed once.
        unsafe { RegCloseKey(key) };
        out
    }

    fn string_value(key: HKEY, sub: &str, value: &str) -> Option<String> {
        let (sub, value) = (wide(sub), wide(value));
        let mut size = 0u32;
        // SAFETY: both strings are NUL-terminated; a null buffer asks for the size only.
        let rc = unsafe {
            RegGetValueW(
                key,
                sub.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                null_mut(),
                &mut size,
            )
        };
        if rc != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: `buf` holds `size` bytes.
        let rc = unsafe {
            RegGetValueW(
                key,
                sub.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let text = &buf[..(size as usize / 2).min(buf.len())];
        let text = text.split(|&c| c == 0).next().unwrap_or_default();
        Some(String::from_utf16_lossy(text))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_missing_key_is_an_empty_list() {
            assert!(values_under(r"Software\kalem-test\no such key", "MountPoint").is_empty());
            assert!(
                super::super::onedrive_registry_roots()
                    .iter()
                    .all(|p| !p.as_os_str().is_empty())
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_registry_roots_off_windows() {
        if !cfg!(windows) {
            assert!(super::onedrive_registry_roots().is_empty());
        }
    }
}
