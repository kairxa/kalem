use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::core::error::ErrorKind;
use crate::core::model::{BackupExportResult, BackupImportResult};
use crate::core::project::Project;
use crate::core::{Error, IpcError};

use super::AppState;
use super::project::replace_open_with_status;

#[cfg(feature = "sync")]
pub(super) enum SyncLookupMode {
    Worker(Arc<crate::sync::worker::Handle>),
    Static(kalem_sync_shell::store::SyncPaths),
}

#[cfg(not(feature = "sync"))]
pub(super) struct SyncLookupMode;

impl SyncLookupMode {
    pub(super) fn prepare(
        app: &AppHandle,
        state: &AppState,
        app_dir: &Path,
    ) -> Result<Self, IpcError> {
        #[cfg(feature = "sync")]
        {
            if crate::sync::runtime_available(&app.config().identifier) {
                let Some(worker) = super::sync::worker(app, state) else {
                    return Err(Error::Unavailable("Sync is not ready yet").into());
                };
                return Ok(Self::Worker(worker));
            }
            let paths =
                kalem_sync_shell::store::SyncPaths::new(app_dir, crate::profile().as_deref());
            Ok(Self::Static(paths))
        }
        #[cfg(not(feature = "sync"))]
        {
            let _ = (app, state, app_dir);
            Ok(Self)
        }
    }

    pub(super) fn is_bound(&self, cand: &Path) -> crate::core::Result<bool> {
        #[cfg(feature = "sync")]
        {
            let lookup = match self {
                Self::Worker(w) => w.lookup_equivalent(cand),
                Self::Static(paths) => kalem_sync_shell::store::lookup_equivalent(
                    &crate::core::fs::StdFs,
                    paths,
                    cand,
                    None,
                ),
            };
            match lookup {
                kalem_sync_shell::store::Lookup::Bound(_) => Ok(true),
                kalem_sync_shell::store::Lookup::Unbound => Ok(false),
                kalem_sync_shell::store::Lookup::Unknown => Err(Error::Io {
                    path: cand.to_path_buf(),
                    source: std::io::Error::other("sync binding state is unknown"),
                }),
            }
        }
        #[cfg(not(feature = "sync"))]
        {
            let _ = cand;
            Ok(false)
        }
    }
}

#[cfg(target_os = "android")]
struct SaveTokenGuard(Option<String>);

#[cfg(target_os = "android")]
impl SaveTokenGuard {
    fn new(token: String) -> Self {
        Self(Some(token))
    }

    fn take(&mut self) -> Option<String> {
        self.0.take()
    }
}

#[cfg(target_os = "android")]
impl Drop for SaveTokenGuard {
    fn drop(&mut self) {
        if let Some(token) = self.0.take() {
            crate::mobile::discard_save_token(&token);
        }
    }
}

#[cfg(target_os = "android")]
fn map_android_bridge_err(code: &str, context: &str) -> IpcError {
    match code {
        "too_large" => Error::BackupTooLarge.into(),
        "invalid_uri" | "invalid_token" | "busy" => {
            Error::Invalid(format!("{context}: {code}")).into()
        }
        _ => Error::Io {
            path: PathBuf::from("android-backup"),
            source: std::io::Error::other(format!("{context}: {code}")),
        }
        .into(),
    }
}

fn suggested_backup_filename(title: &str) -> String {
    let slug = crate::core::project::backup::desktop::safe_restore_slug(title);
    if slug == "restored-book" {
        "kalem-backup.zip".to_owned()
    } else {
        format!("{slug}-backup.zip")
    }
}

fn app_data_dir(app: &AppHandle) -> Result<PathBuf, IpcError> {
    app.path().app_local_data_dir().map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("the app data folder is unknown: {e}"),
    })
}

#[tauri::command]
#[cfg(target_os = "android")]
pub async fn project_export_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: String,
    _dialog_title: Option<String>,
    _filter_label: Option<String>,
) -> Result<BackupExportResult, IpcError> {
    let (suggested_name, app_dir) = {
        let open = state.lock();
        let Some(proj) = open.as_ref() else {
            return Err(Error::NoProject.into());
        };
        let snap = proj.snapshot()?;
        let inst = snap
            .open
            .as_ref()
            .map(|o| o.instance.as_str())
            .unwrap_or("");
        if inst != expected_instance {
            return Err(Error::Invalid("open project changed before backup started".into()).into());
        }
        (
            suggested_backup_filename(&snap.project.title),
            app_data_dir(&app)?,
        )
    };

    let expected = expected_instance.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<BackupExportResult, IpcError> {
        let _busy = crate::core::busy::hold();
        let token_opt = crate::mobile::pick_backup_save_uri(&suggested_name)
            .map_err(|code| map_android_bridge_err(&code, "backup picker"))?;
        let Some(token) = token_opt else {
            return Ok(BackupExportResult::Cancelled);
        };
        let mut token_guard = SaveTokenGuard::new(token);

        let staging_root = app_dir.join(crate::core::project::backup::STAGING_DIR_NAME);
        std::fs::create_dir_all(&staging_root).map_err(|source| Error::Io {
            path: staging_root.clone(),
            source,
        })?;
        crate::core::project::backup::sweep_stale_staging(&staging_root);

        let staged_zip = staging_root.join(format!(
            "export-{}.zip",
            crate::core::project::backup::random_hex16()
        ));
        let staged_guard = crate::core::project::backup::StagingGuard::file(staged_zip);

        let (shared, _reservation) = {
            let app_state = app_handle.state::<AppState>();
            let open = app_state.lock();
            let Some(proj) = open.as_ref() else {
                return Err(Error::NoProject.into());
            };
            let res = app_state.lifecycle.try_reserve(&proj.root())?;
            (proj.shared(), res)
        };
        let skipped = shared.export_backup_snapshot(&expected, staged_guard.path())?;

        let token = token_guard
            .take()
            .ok_or_else(|| Error::Invalid("backup save token missing".into()))?;
        let path_str = staged_guard
            .path()
            .to_str()
            .ok_or_else(|| Error::Invalid("invalid staging path".into()))?;
        crate::mobile::write_staged_backup_to_token(&token, path_str)
            .map_err(|code| map_android_bridge_err(&code, "backup write"))?;
        Ok(BackupExportResult::Saved {
            skipped: (!skipped.is_empty()).then_some(skipped),
        })
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("backup export task failed: {e}"),
    })?
}

#[tauri::command]
#[cfg(not(target_os = "android"))]
pub async fn project_export_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    expected_instance: String,
    dialog_title: Option<String>,
    filter_label: Option<String>,
) -> Result<BackupExportResult, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    let (suggested_name, project_root, app_dir) = {
        let open = state.lock();
        let Some(proj) = open.as_ref() else {
            return Err(Error::NoProject.into());
        };
        let snap = proj.snapshot()?;
        let inst = snap
            .open
            .as_ref()
            .map(|o| o.instance.as_str())
            .unwrap_or("");
        if inst != expected_instance {
            return Err(Error::Invalid("open project changed before backup started".into()).into());
        }
        (
            suggested_backup_filename(&snap.project.title),
            proj.root(),
            app_data_dir(&app)?,
        )
    };

    let expected = expected_instance.clone();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<BackupExportResult, IpcError> {
        let _busy = crate::core::busy::hold();
        let title = dialog_title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Save backup (.zip)");
        let filter = filter_label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Kalem backup");
        let picked = app_handle
            .dialog()
            .file()
            .set_title(title)
            .set_file_name(&suggested_name)
            .add_filter(filter, &["zip"])
            .blocking_save_file();
        let Some(fp) = picked else {
            return Ok(BackupExportResult::Cancelled);
        };
        let dest = fp.into_path().map_err(|_| {
            Error::Invalid("selected backup location is not a local filesystem path".into())
        })?;
        let staging_root = app_dir.join(crate::core::project::backup::STAGING_DIR_NAME);
        let verified_dest = crate::core::project::backup::desktop::verify_export_dest(
            &project_root,
            &dest,
            Some(&staging_root),
        )?;

        std::fs::create_dir_all(&staging_root).map_err(|source| Error::Io {
            path: staging_root.clone(),
            source,
        })?;
        crate::core::project::backup::sweep_stale_staging(&staging_root);

        let staged_zip = staging_root.join(format!(
            "export-{}.zip",
            crate::core::project::backup::random_hex16()
        ));
        let staged_guard = crate::core::project::backup::StagingGuard::file(staged_zip);

        let (shared, _reservation) = {
            let app_state = app_handle.state::<AppState>();
            let open = app_state.lock();
            let Some(proj) = open.as_ref() else {
                return Err(Error::NoProject.into());
            };
            crate::core::project::backup::desktop::verify_export_containment(
                &proj.root(),
                &verified_dest.path(),
                Some(&staging_root),
            )?;
            let res = app_state.lifecycle.try_reserve(&proj.root())?;
            (proj.shared(), res)
        };
        let skipped = shared.export_backup_snapshot(&expected, staged_guard.path())?;
        crate::core::safe_io::write_external_file_from_staged_verified(
            staged_guard.path(),
            &verified_dest,
        )
        .map_err(|source| Error::Io {
            path: verified_dest.path(),
            source,
        })?;
        Ok(BackupExportResult::Saved {
            skipped: (!skipped.is_empty()).then_some(skipped),
        })
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("backup export task failed: {e}"),
    })?
}

#[tauri::command]
#[cfg(target_os = "android")]
pub async fn project_import_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    _zip_title: Option<String>,
    _folder_title: Option<String>,
    _filter_label: Option<String>,
) -> Result<BackupImportResult, IpcError> {
    super::history::refresh_sync_roots();
    let expected_gen = state.capture_open_gen();
    let app_dir = app_data_dir(&app)?;
    let sync_mode = SyncLookupMode::prepare(&app, &state, &app_dir)?;
    let lifecycle = Arc::clone(&state.lifecycle);

    let promoted = tauri::async_runtime::spawn_blocking(
        move || -> Result<Option<(PathBuf, Option<crate::core::lifecycle::RootReservation>)>, IpcError> {
            let _busy = crate::core::busy::hold();
            let staging_root = app_dir.join(crate::core::project::backup::STAGING_DIR_NAME);
            let projects_root = app_dir.join("projects");
            std::fs::create_dir_all(&staging_root).map_err(|source| Error::Io {
                path: staging_root.clone(),
                source,
            })?;
            crate::core::project::backup::sweep_stale_staging(&staging_root);

            let staged_zip = staging_root.join(format!(
                "import-{}.zip",
                crate::core::project::backup::random_hex16()
            ));
            let staged_guard = crate::core::project::backup::StagingGuard::file(staged_zip);
            let path_str = staged_guard
                .path()
                .to_str()
                .ok_or_else(|| Error::Invalid("invalid staging path".into()))?;
            let picked = crate::mobile::pick_and_stage_backup_import(
                path_str,
                crate::core::project::backup::zip_check::MAX_BACKUP_ZIP_BYTES,
            )
            .map_err(|code| map_android_bridge_err(&code, "backup import"))?;
            if !picked {
                return Ok(None);
            }

            let (dest, reservation) = crate::core::project::backup::import_project_zip_reserved(
                staged_guard.path(),
                &staging_root,
                &projects_root,
                Some(&lifecycle),
                |cand| sync_mode.is_bound(cand),
            )?;
            if sync_mode.is_bound(&dest)? {
                return Err(Error::Invalid(
                    "restored folder conflicts with a Kalem Sync binding".into(),
                )
                .into());
            }
            Ok(Some((dest, reservation)))
        },
    )
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("backup import task failed: {e}"),
    })??;

    let Some((promoted_path, reservation)) = promoted else {
        return Ok(BackupImportResult::Cancelled);
    };

    let open_path = promoted_path.clone();
    let project = tauri::async_runtime::spawn_blocking(move || Project::open(&open_path))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("restored backup could not be opened: {e}"),
        })??;
    let (snapshot, recent_saved) =
        replace_open_with_status(&app, &state, project, Some(expected_gen)).await?;
    drop(reservation);
    Ok(BackupImportResult::Restored {
        snapshot: Box::new(snapshot),
        warning: (!recent_saved).then(|| "recent_not_saved".to_owned()),
    })
}

#[tauri::command]
#[cfg(not(target_os = "android"))]
pub async fn project_import_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    zip_title: Option<String>,
    folder_title: Option<String>,
    filter_label: Option<String>,
) -> Result<BackupImportResult, IpcError> {
    use tauri_plugin_dialog::DialogExt;

    super::history::refresh_sync_roots();
    let expected_gen = state.capture_open_gen();
    let open_root = state.root();
    let app_dir = app_data_dir(&app)?;
    let sync_mode = SyncLookupMode::prepare(&app, &state, &app_dir)?;
    let lifecycle = Arc::clone(&state.lifecycle);
    let app_handle = app.clone();

    let promoted = tauri::async_runtime::spawn_blocking(
        move || -> Result<Option<(PathBuf, Option<crate::core::lifecycle::RootReservation>)>, IpcError> {
            let _busy = crate::core::busy::hold();
            let pick_zip_title = zip_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Choose a backup to restore");
            let pick_folder_title = folder_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Choose where to put the restored book");
            let filter = filter_label
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Kalem backup");
            let picked_zip = app_handle
                .dialog()
                .file()
                .set_title(pick_zip_title)
                .add_filter(filter, &["zip"])
                .blocking_pick_file();
            let Some(zip_fp) = picked_zip else {
                return Ok(None);
            };
            let zip_path = zip_fp.into_path().map_err(|_| {
                Error::Invalid("selected backup file is not a local filesystem path".into())
            })?;

            let picked_dir = app_handle
                .dialog()
                .file()
                .set_title(pick_folder_title)
                .blocking_pick_folder();
            let Some(dir_fp) = picked_dir else {
                return Ok(None);
            };
            let dest_parent = dir_fp.into_path().map_err(|_| {
                Error::Invalid("selected restore folder is not a local filesystem path".into())
            })?;

            let staging_root = app_dir.join(crate::core::project::backup::STAGING_DIR_NAME);
            let (dest, reservation) =
                crate::core::project::backup::desktop::import_project_zip_desktop(
                    &zip_path,
                    &dest_parent,
                    open_root.as_deref(),
                    Some(&staging_root),
                    Some(&lifecycle),
                    |cand| sync_mode.is_bound(cand),
                )?;
            if sync_mode.is_bound(&dest)? {
                return Err(Error::Invalid(
                    "restored folder conflicts with a Kalem Sync binding".into(),
                )
                .into());
            }
            Ok(Some((dest, reservation)))
        },
    )
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("backup import task failed: {e}"),
    })??;

    let Some((promoted_path, reservation)) = promoted else {
        return Ok(BackupImportResult::Cancelled);
    };

    let open_path = promoted_path.clone();
    let project = tauri::async_runtime::spawn_blocking(move || Project::open(&open_path))
        .await
        .map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("restored backup could not be opened: {e}"),
        })??;
    let (snapshot, recent_saved) =
        replace_open_with_status(&app, &state, project, Some(expected_gen)).await?;
    drop(reservation);
    Ok(BackupImportResult::Restored {
        snapshot: Box::new(snapshot),
        warning: (!recent_saved).then(|| "recent_not_saved".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_open_guarded_rejects_concurrent_open_even_starting_from_welcome() {
        let tmp = tempfile::tempdir().unwrap();
        let p1 = Project::create(&tmp.path().join("BookA"), "BookA").unwrap();
        let p2 = Project::create(&tmp.path().join("BookB"), "BookB").unwrap();
        let state = AppState::default();

        let gen_from_welcome = state.capture_open_gen();
        let (old, _) = state
            .replace_open_guarded(p1, Some(gen_from_welcome))
            .unwrap();
        assert!(old.is_none());

        let rejected = state
            .replace_open_guarded(p2, Some(gen_from_welcome))
            .err()
            .expect("concurrent open must reject stale restore adoption");
        rejected.close().unwrap();

        assert_eq!(state.root().unwrap().file_name().unwrap(), "BookA");
        state.close_project();
    }
}
