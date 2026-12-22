#[cfg(any(target_os = "android", all(test, unix)))]
use std::collections::{HashMap, HashSet};
#[cfg(any(target_os = "android", all(test, unix)))]
use std::io::Read;
#[cfg(any(target_os = "android", all(test, unix)))]
use std::path::Component;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "android", all(test, unix)))]
use std::sync::{LazyLock, Mutex};
#[cfg(any(target_os = "android", all(test, unix)))]
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
use tauri::Manager;
use tauri::{AppHandle, State};

use super::AppState;
use super::project::{list_recent_projects, update_recent_store};
#[cfg(any(target_os = "android", all(test, unix)))]
use crate::core::error::ErrorKind;
use crate::core::lifecycle::normalize_root_key;
use crate::core::model::{DeletePreflight, RecentProject};
#[cfg(any(target_os = "android", all(test, unix)))]
use crate::core::project::backup::validate::read_bounded_project_identity;
#[cfg(any(target_os = "android", all(test, unix)))]
use crate::core::safe_io::{
    OpenRegularOutcome, is_unsafe_link_or_junction, open_regular_no_follow, quarantine_move_dir,
    remove_dir_verified_in, sync_dir_path, write_file_atomic_synced,
};
use crate::core::{Error, IpcError, recent};
#[cfg(any(target_os = "android", all(test, unix)))]
use crate::core::{guide, log};

#[cfg(any(target_os = "android", all(test, unix)))]
const QUARANTINE_DIR_NAME: &str = ".kalem-delete-quarantine";
#[cfg(any(target_os = "android", all(test, unix)))]
const DELETE_TOKEN_TTL: Duration = Duration::from_secs(300);
#[cfg(any(target_os = "android", all(test, unix)))]
const DELETE_TOKEN_CAP: usize = 32;
#[cfg(any(target_os = "android", all(test, unix)))]
const MAX_INTENT_BYTES: u64 = 4096;

#[cfg(any(target_os = "android", all(test, unix)))]
#[derive(Clone, Debug)]
struct DeleteTicket {
    canonical_path: PathBuf,
    #[cfg(unix)]
    identity: (u64, u64),
    project_id: String,
    title: String,
    issued_at: Instant,
}

#[cfg(any(target_os = "android", all(test, unix)))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct DeleteIntent {
    op_id: String,
    canonical_path: String,
    dev: u64,
    ino: u64,
    project_id: String,
}

#[cfg(any(target_os = "android", all(test, unix)))]
impl DeleteIntent {
    fn to_json_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&serde_json::json!({
            "op_id": self.op_id,
            "canonical_path": self.canonical_path,
            "dev": self.dev,
            "ino": self.ino,
            "project_id": self.project_id,
        }))
    }

    fn from_json_bytes(bytes: &[u8]) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let obj = v.as_object()?;
        Some(Self {
            op_id: obj.get("op_id")?.as_str()?.to_owned(),
            canonical_path: obj.get("canonical_path")?.as_str()?.to_owned(),
            dev: obj.get("dev")?.as_u64()?,
            ino: obj.get("ino")?.as_u64()?,
            project_id: obj.get("project_id")?.as_str()?.to_owned(),
        })
    }
}

#[cfg(any(target_os = "android", all(test, unix)))]
static DELETE_TOKENS: LazyLock<Mutex<HashMap<String, DeleteTicket>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[cfg(any(target_os = "android", all(test, unix)))]
static ACTIVE_DELETES: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
#[cfg(target_os = "android")]
static RECOVERY_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[cfg(any(target_os = "android", all(test, unix)))]
struct ActiveDeleteGuard(String);

#[cfg(any(target_os = "android", all(test, unix)))]
impl ActiveDeleteGuard {
    fn acquire(op_id: &str) -> Option<Self> {
        let mut active = ACTIVE_DELETES.lock().unwrap_or_else(|p| p.into_inner());
        if active.insert(op_id.to_owned()) {
            Some(Self(op_id.to_owned()))
        } else {
            None
        }
    }
}

#[cfg(any(target_os = "android", all(test, unix)))]
impl Drop for ActiveDeleteGuard {
    fn drop(&mut self) {
        let mut active = ACTIVE_DELETES.lock().unwrap_or_else(|p| p.into_inner());
        active.remove(&self.0);
    }
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn is_valid_op_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn random_hex32() -> String {
    use rand::RngExt;
    use std::fmt::Write;
    let mut bytes = [0u8; 16];
    let mut rng = rand::rng();
    for b in &mut bytes {
        *b = rng.random();
    }
    let mut out = String::with_capacity(32);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn root_keys_match(a: &Path, b: &Path) -> bool {
    match (normalize_root_key(a), normalize_root_key(b)) {
        (Ok(ka), Ok(kb)) => ka == kb,
        _ => a == b,
    }
}

#[cfg(any(target_os = "android", all(test, unix)))]
pub(super) fn is_local_android_book(
    projects_dir: &Path,
    guide_base: Option<&Path>,
    path: &Path,
) -> bool {
    resolve_verified_local_book(projects_dir, guide_base, path).is_ok()
}

#[cfg(target_os = "android")]
pub(super) fn is_deletable_local_book_for_app(
    app: &AppHandle,
    projects_dir: &Path,
    guide_base: Option<&Path>,
    path: &Path,
) -> bool {
    let Ok(verified) = resolve_verified_local_book(projects_dir, guide_base, path) else {
        return false;
    };
    let state = app.state::<AppState>();
    let free = !state
        .root()
        .is_some_and(|open| root_keys_match(&open, &verified.safe_target))
        && !state.lifecycle.is_reserved(&verified.safe_target);
    #[cfg(feature = "sync")]
    {
        if !free {
            return false;
        }
        let Ok(base) = app.path().app_local_data_dir() else {
            return false;
        };
        let paths = kalem_sync_shell::store::SyncPaths::new(&base, crate::profile().as_deref());
        let key = kalem_sync_shell::store::root_key(&verified.safe_target);
        kalem_sync_shell::store::check_root_unbound_static(
            &crate::core::fs::StdFs,
            &paths,
            &key,
            &verified.project_id,
            None,
        )
        .is_ok()
    }
    #[cfg(not(feature = "sync"))]
    {
        free
    }
}

#[cfg(any(target_os = "android", all(test, unix)))]
struct VerifiedLocalBook {
    safe_target: PathBuf,
    #[cfg(unix)]
    identity: (u64, u64),
    project_id: String,
    title: String,
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn resolve_verified_local_book(
    projects_dir: &Path,
    guide_base: Option<&Path>,
    raw_path: &Path,
) -> Result<VerifiedLocalBook, IpcError> {
    if is_unsafe_link_or_junction(projects_dir).unwrap_or(true) {
        return Err(Error::Invalid("the local projects folder is not trusted".into()).into());
    }
    let canonical_projects = std::fs::canonicalize(projects_dir).map_err(|_| IpcError {
        kind: ErrorKind::NotFound,
        message: "the local projects folder was not found".into(),
    })?;
    let Some(name_os) = raw_path.file_name() else {
        return Err(Error::Invalid("invalid project path".into()).into());
    };
    let Some(name_str) = name_os.to_str() else {
        return Err(Error::Invalid("invalid project folder name".into()).into());
    };
    let mut comps = Path::new(name_os).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) if !name_str.starts_with('.') => {}
        _ => return Err(Error::Invalid("invalid project folder name".into()).into()),
    }
    let Some(raw_parent) = raw_path.parent() else {
        return Err(Error::Invalid("project path has no parent folder".into()).into());
    };
    let canonical_parent = std::fs::canonicalize(raw_parent).map_err(|_| IpcError {
        kind: ErrorKind::NotFound,
        message: "the project folder was not found".into(),
    })?;
    if canonical_parent != canonical_projects {
        return Err(Error::Invalid("only books inside Kalem storage can be deleted".into()).into());
    }
    let safe_target = canonical_projects.join(name_os);
    if is_unsafe_link_or_junction(&safe_target).unwrap_or(true) {
        return Err(Error::Invalid("linked folders cannot be deleted".into()).into());
    }
    let meta = std::fs::symlink_metadata(&safe_target).map_err(|_| IpcError {
        kind: ErrorKind::NotFound,
        message: "the book was not found".into(),
    })?;
    if !meta.file_type().is_dir() {
        return Err(Error::Invalid("target is not a book folder".into()).into());
    }
    if let Some(base) = guide_base
        && guide::guide_lang_at(base, &safe_target).is_some()
    {
        return Err(Error::Invalid("the built-in guide cannot be deleted".into()).into());
    }
    let Some((project_id, title)) = read_bounded_project_identity(&safe_target) else {
        return Err(Error::Invalid("folder is not a valid Kalem book".into()).into());
    };
    #[cfg(unix)]
    let identity =
        crate::core::safe_io::dir_identity(&safe_target).map_err(|source| Error::Io {
            path: safe_target.clone(),
            source,
        })?;
    Ok(VerifiedLocalBook {
        safe_target,
        #[cfg(unix)]
        identity,
        project_id,
        title,
    })
}

#[cfg(target_os = "android")]
fn check_sync_deletable(
    app: &AppHandle,
    state: &AppState,
    safe_target: &Path,
    project_id: &str,
) -> Result<(), IpcError> {
    #[cfg(feature = "sync")]
    {
        let id = &app.config().identifier;
        if crate::sync::runtime_available(id) {
            let Some(worker) = super::sync::worker(app, state) else {
                return Err(Error::Unavailable("Sync is not ready yet").into());
            };
            return worker.check_root_deletable(safe_target, project_id);
        }
        let base = app
            .path()
            .app_local_data_dir()
            .map_err(|_| Error::Unavailable("app data folder is unavailable"))?;
        let paths = kalem_sync_shell::store::SyncPaths::new(&base, crate::profile().as_deref());
        let key = kalem_sync_shell::store::root_key(safe_target);
        kalem_sync_shell::store::check_root_unbound_static(
            &crate::core::fs::StdFs,
            &paths,
            &key,
            project_id,
            None,
        )
    }
    #[cfg(not(feature = "sync"))]
    {
        let _ = (app, state, safe_target, project_id);
        Ok(())
    }
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn issue_delete_token(verified: &VerifiedLocalBook) -> String {
    let now = Instant::now();
    let mut map = DELETE_TOKENS.lock().unwrap_or_else(|p| p.into_inner());
    map.retain(|_, t| now.saturating_duration_since(t.issued_at) < DELETE_TOKEN_TTL);
    if map.len() >= DELETE_TOKEN_CAP
        && let Some(oldest) = map
            .iter()
            .min_by_key(|(_, t)| t.issued_at)
            .map(|(k, _)| k.clone())
    {
        map.remove(&oldest);
    }
    let token = random_hex32();
    map.insert(
        token.clone(),
        DeleteTicket {
            canonical_path: verified.safe_target.clone(),
            #[cfg(unix)]
            identity: verified.identity,
            project_id: verified.project_id.clone(),
            title: verified.title.clone(),
            issued_at: now,
        },
    );
    token
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn take_delete_token(token: &str) -> Result<DeleteTicket, IpcError> {
    if !is_valid_op_id(token) {
        return Err(Error::Invalid("delete confirmation token is invalid".into()).into());
    }
    let now = Instant::now();
    let mut map = DELETE_TOKENS.lock().unwrap_or_else(|p| p.into_inner());
    map.retain(|_, t| now.saturating_duration_since(t.issued_at) < DELETE_TOKEN_TTL);
    map.remove(token)
        .ok_or_else(|| Error::Invalid("delete confirmation has expired; try again".into()).into())
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn ensure_quarantine_dir(app_dir: &Path) -> Result<PathBuf, IpcError> {
    let dir = app_dir.join(QUARANTINE_DIR_NAME);
    if is_unsafe_link_or_junction(&dir).unwrap_or(true) {
        return Err(Error::Invalid("delete quarantine folder is not trusted".into()).into());
    }
    let existed = dir.exists();
    std::fs::create_dir_all(&dir).map_err(|source| Error::Io {
        path: dir.clone(),
        source,
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(
            |source| Error::Io {
                path: dir.clone(),
                source,
            },
        )?;
    }
    if is_unsafe_link_or_junction(&dir).unwrap_or(true) {
        return Err(Error::Invalid("delete quarantine folder is not trusted".into()).into());
    }
    if !existed {
        sync_dir_path(app_dir).map_err(|source| Error::Io {
            path: app_dir.to_path_buf(),
            source,
        })?;
        sync_dir_path(&dir).map_err(|source| Error::Io {
            path: dir.clone(),
            source,
        })?;
    }
    Ok(dir)
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn read_bounded_intent(intent_path: &Path) -> Option<DeleteIntent> {
    let OpenRegularOutcome::File { file, .. } =
        open_regular_no_follow(intent_path, MAX_INTENT_BYTES).ok()?
    else {
        return None;
    };
    let mut buf = Vec::new();
    file.take(MAX_INTENT_BYTES + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > MAX_INTENT_BYTES {
        return None;
    }
    DeleteIntent::from_json_bytes(&buf)
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn wait_for_target_idle(
    state: &AppState,
    target: &Path,
    wait_bound: Duration,
) -> Result<(), IpcError> {
    if state
        .root()
        .is_some_and(|open| root_keys_match(&open, target))
    {
        return Err(Error::Busy(target.to_path_buf()).into());
    }
    if !state.closes.wait_idle(wait_bound) {
        return Err(Error::Busy(target.to_path_buf()).into());
    }
    if state
        .root()
        .is_some_and(|open| root_keys_match(&open, target))
    {
        return Err(Error::Busy(target.to_path_buf()).into());
    }
    Ok(())
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn quarantine_and_remove_book(
    app_dir: &Path,
    verified: &VerifiedLocalBook,
) -> Result<(PathBuf, ActiveDeleteGuard), IpcError> {
    let quarantine = ensure_quarantine_dir(app_dir)?;
    let op_id = random_hex32();
    let active_guard = ActiveDeleteGuard::acquire(&op_id)
        .ok_or_else(|| Error::Busy(verified.safe_target.clone()))?;
    let intent_path = quarantine.join(format!("{op_id}.intent.json"));
    let quarantined_dir = quarantine.join(&op_id);
    #[cfg(unix)]
    let (dev, ino) = verified.identity;
    #[cfg(not(unix))]
    let (dev, ino) = (0u64, 0u64);
    let intent = DeleteIntent {
        op_id: op_id.clone(),
        canonical_path: verified.safe_target.to_string_lossy().into_owned(),
        dev,
        ino,
        project_id: verified.project_id.clone(),
    };
    let intent_bytes = intent
        .to_json_bytes()
        .map_err(|_| Error::Invalid("could not encode delete intent".into()))?;
    if intent_bytes.len() as u64 > MAX_INTENT_BYTES {
        return Err(Error::Invalid("delete intent exceeded maximum size".into()).into());
    }
    write_file_atomic_synced(&intent_path, &intent_bytes).map_err(|source| Error::Io {
        path: intent_path.clone(),
        source,
    })?;
    if let Err(err) = quarantine_move_dir(&verified.safe_target, &quarantined_dir) {
        if !err.moved {
            let _ = std::fs::remove_file(&intent_path);
        }
        return Err(Error::Io {
            path: verified.safe_target.clone(),
            source: err.source,
        }
        .into());
    }
    #[cfg(unix)]
    let expected = Some((dev, ino));
    #[cfg(not(unix))]
    let expected = None;
    remove_dir_verified_in(&quarantine, &op_id, expected).map_err(|source| {
        if source.kind() == std::io::ErrorKind::InvalidData {
            Error::Invalid(
                "quarantined directory identity did not match confirmed book; preserved for safety"
                    .into(),
            )
        } else {
            Error::Io {
                path: quarantined_dir,
                source,
            }
        }
    })?;
    Ok((intent_path, active_guard))
}

#[cfg(any(target_os = "android", all(test, unix)))]
fn recover_quarantine_in(app_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut reconciled = Vec::new();
    let quarantine = app_dir.join(QUARANTINE_DIR_NAME);
    if is_unsafe_link_or_junction(&quarantine).unwrap_or(true) {
        return reconciled;
    }
    let Ok(entries) = std::fs::read_dir(&quarantine) else {
        return reconciled;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(op_id) = name_str.strip_suffix(".intent.json") else {
            continue;
        };
        if !is_valid_op_id(op_id) {
            continue;
        }
        let Some(_guard) = ActiveDeleteGuard::acquire(op_id) else {
            continue;
        };
        let intent_path = quarantine.join(name_str);
        let Some(intent) = read_bounded_intent(&intent_path) else {
            continue;
        };
        if intent.op_id != op_id {
            continue;
        }
        let target_dir = quarantine.join(op_id);
        match std::fs::symlink_metadata(&target_dir) {
            Ok(_) => {
                #[cfg(unix)]
                let expected = Some((intent.dev, intent.ino));
                #[cfg(not(unix))]
                let expected = None;
                if let Err(e) = remove_dir_verified_in(&quarantine, op_id, expected) {
                    if e.kind() == std::io::ErrorKind::InvalidData {
                        log("delete quarantine recovery: skipped mismatched directory identity");
                    } else {
                        log(&format!("delete quarantine recovery failed: {e}"));
                    }
                    continue;
                }
                reconciled.push((intent.canonical_path, intent_path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let src = Path::new(&intent.canonical_path);
                match std::fs::symlink_metadata(src) {
                    Ok(_) => {
                        let _ = std::fs::remove_file(&intent_path);
                    }
                    Err(se) if se.kind() == std::io::ErrorKind::NotFound => {
                        reconciled.push((intent.canonical_path, intent_path));
                    }
                    Err(_) => continue,
                }
            }
            Err(_) => continue,
        }
    }
    reconciled
}

#[cfg(target_os = "android")]
pub(crate) fn recover_delete_quarantine(app: &AppHandle) {
    let _lock = RECOVERY_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Ok(app_dir) = app.path().app_local_data_dir() else {
        return;
    };
    let pending = recover_quarantine_in(&app_dir);
    if pending.is_empty() {
        return;
    }
    if update_recent_store(app, |list, reopen| {
        for (raw, _) in &pending {
            let target = Path::new(raw);
            let pred = |entry: &str| entry == raw || root_keys_match(Path::new(entry), target);
            *list = recent::remove_matching(std::mem::take(list), pred);
            *reopen = recent::clear_reopen_matching(reopen, pred);
        }
    })
    .is_ok()
    {
        for (_, intent_path) in pending {
            let _ = std::fs::remove_file(&intent_path);
        }
    }
}

#[tauri::command]
pub async fn recent_remove(app: AppHandle, path: String) -> Result<Vec<RecentProject>, IpcError> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "android")]
        {
            let app_dir = app.path().app_local_data_dir().map_err(|e| IpcError {
                kind: ErrorKind::Io,
                message: format!("the app data folder is unknown: {e}"),
            })?;
            let projects_dir = app_dir.join("projects");
            let guide_base = super::guide::guide_base(&app).ok();
            if is_local_android_book(&projects_dir, guide_base.as_deref(), Path::new(&path)) {
                return Err(Error::Invalid(
                    "local Android books must be deleted instead of removed from recents".into(),
                )
                .into());
            }
        }
        let target = PathBuf::from(&path);
        update_recent_store(&app, |list, reopen| {
            let pred = |entry: &str| entry == path || root_keys_match(Path::new(entry), &target);
            *list = recent::remove_matching(std::mem::take(list), pred);
            *reopen = recent::clear_reopen_matching(reopen, pred);
        })?;
        Ok(list_recent_projects(&app))
    })
    .await
    .map_err(|e| IpcError {
        kind: crate::core::error::ErrorKind::Io,
        message: format!("recent remove task failed: {e}"),
    })?
}

#[tauri::command]
#[cfg(target_os = "android")]
pub async fn project_delete_preflight(
    app: AppHandle,
    _state: State<'_, AppState>,
    path: String,
) -> Result<DeletePreflight, IpcError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let app_dir = app.path().app_local_data_dir().map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the app data folder is unknown: {e}"),
        })?;
        let projects_dir = app_dir.join("projects");
        let guide_base = super::guide::guide_base(&app).ok();
        let verified =
            resolve_verified_local_book(&projects_dir, guide_base.as_deref(), Path::new(&path))?;
        if state
            .root()
            .is_some_and(|open| root_keys_match(&open, &verified.safe_target))
            || state.lifecycle.is_reserved(&verified.safe_target)
        {
            return Err(Error::Busy(verified.safe_target.clone()).into());
        }
        check_sync_deletable(&app, &state, &verified.safe_target, &verified.project_id)?;
        let token = issue_delete_token(&verified);
        Ok(DeletePreflight {
            token,
            title: verified.title,
        })
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("book delete preflight task failed: {e}"),
    })?
}

#[tauri::command]
#[cfg(not(target_os = "android"))]
pub async fn project_delete_preflight(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _path: String,
) -> Result<DeletePreflight, IpcError> {
    Err(Error::Invalid("local book deletion is only available on mobile".into()).into())
}

#[tauri::command]
#[cfg(target_os = "android")]
pub async fn project_delete_local(
    app: AppHandle,
    _state: State<'_, AppState>,
    path: String,
    token: String,
) -> Result<Vec<RecentProject>, IpcError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ticket = take_delete_token(&token)?;
        let app_dir = app.path().app_local_data_dir().map_err(|e| IpcError {
            kind: ErrorKind::Io,
            message: format!("the app data folder is unknown: {e}"),
        })?;
        let projects_dir = app_dir.join("projects");
        let guide_base = super::guide::guide_base(&app).ok();
        let pre =
            resolve_verified_local_book(&projects_dir, guide_base.as_deref(), Path::new(&path))?;
        if pre.safe_target != ticket.canonical_path {
            return Err(Error::Invalid("delete target did not match confirmed book".into()).into());
        }
        let _reservation = state.lifecycle.try_reserve(&pre.safe_target)?;
        wait_for_target_idle(&state, &pre.safe_target, super::PENDING_CLOSE_WAIT)?;
        let verified =
            resolve_verified_local_book(&projects_dir, guide_base.as_deref(), Path::new(&path))?;
        if verified.safe_target != ticket.canonical_path
            || verified.project_id != ticket.project_id
            || verified.title != ticket.title
        {
            return Err(
                Error::Invalid("book changed before deletion; please try again".into()).into(),
            );
        }
        #[cfg(unix)]
        if verified.identity != ticket.identity {
            return Err(Error::Invalid(
                "book folder changed before deletion; please try again".into(),
            )
            .into());
        }
        check_sync_deletable(&app, &state, &verified.safe_target, &verified.project_id)?;
        let safe_target = verified.safe_target.clone();
        let (intent_path, _active_guard) = {
            let _busy = crate::core::busy::hold();
            quarantine_and_remove_book(&app_dir, &verified)?
        };
        if update_recent_store(&app, |list, reopen| {
            let pred =
                |entry: &str| entry == path || root_keys_match(Path::new(entry), &safe_target);
            *list = recent::remove_matching(std::mem::take(list), pred);
            *reopen = recent::clear_reopen_matching(reopen, pred);
        })
        .is_ok()
        {
            let _ = std::fs::remove_file(&intent_path);
        }
        Ok(list_recent_projects(&app))
    })
    .await
    .map_err(|e| IpcError {
        kind: ErrorKind::Io,
        message: format!("book deletion task failed: {e}"),
    })?
}

#[tauri::command]
#[cfg(not(target_os = "android"))]
pub async fn project_delete_local(
    _app: AppHandle,
    _state: State<'_, AppState>,
    _path: String,
    _token: String,
) -> Result<Vec<RecentProject>, IpcError> {
    Err(Error::Invalid("local book deletion is only available on mobile".into()).into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::core::project::Project;
    use std::os::unix::fs::symlink;

    #[test]
    fn resolves_and_deletes_valid_book_via_quarantine_preserving_user_dot_deleting_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let projects = tmp.path().join("projects");
        std::fs::create_dir(&projects).unwrap();

        let book = projects.join("MyNovel");
        Project::create(&book, "My Novel").unwrap();

        let user_dot = projects.join(".deleting-draft");
        Project::create(&user_dot, "Dot Book").unwrap();

        let verified = resolve_verified_local_book(&projects, None, &book).unwrap();
        assert!(is_local_android_book(&projects, None, &book));
        assert!(!is_local_android_book(&projects, None, &user_dot));
        let tok = issue_delete_token(&verified);
        let taken = take_delete_token(&tok).unwrap();
        assert_eq!(taken.title, "My Novel");
        assert_eq!(taken.canonical_path, verified.safe_target);
        assert_eq!(taken.project_id, verified.project_id);
        #[cfg(unix)]
        assert_eq!(taken.identity, verified.identity);
        assert!(take_delete_token(&tok).is_err());
        let (intent, _guard) = quarantine_and_remove_book(tmp.path(), &verified).unwrap();
        assert!(!book.exists());
        assert!(intent.exists());
        std::fs::remove_file(&intent).unwrap();

        assert!(user_dot.exists());
        assert!(recover_quarantine_in(tmp.path()).is_empty());
        assert!(user_dot.exists());
    }

    #[test]
    fn refuses_traversal_symlinks_guide_and_non_book_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let projects = tmp.path().join("projects");
        let outside = tmp.path().join("outside");
        std::fs::create_dir(&projects).unwrap();
        std::fs::create_dir(&outside).unwrap();
        Project::create(&outside.join("External"), "External").unwrap();

        let linked = projects.join("Linked");
        symlink(outside.join("External"), &linked).unwrap();
        assert!(resolve_verified_local_book(&projects, None, &linked).is_err());

        let not_a_book = projects.join("RandomDir");
        std::fs::create_dir(&not_a_book).unwrap();
        assert!(resolve_verified_local_book(&projects, None, &not_a_book).is_err());

        assert!(
            resolve_verified_local_book(&projects, None, &projects.join("../outside/External"))
                .is_err()
        );
    }

    #[test]
    fn recovery_preserves_mismatched_inode_and_retains_intent_until_caller_unlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let quarantine = ensure_quarantine_dir(tmp.path()).unwrap();

        let bad_op = "11111111111111111111111111111111";
        let bad_dir = quarantine.join(bad_op);
        std::fs::create_dir(&bad_dir).unwrap();
        std::fs::write(bad_dir.join("keep.txt"), b"keep").unwrap();
        let bad_intent = DeleteIntent {
            op_id: bad_op.into(),
            canonical_path: "/projects/Fake".into(),
            dev: 999_999,
            ino: 999_999,
            project_id: "id".into(),
        };
        std::fs::write(
            quarantine.join(format!("{bad_op}.intent.json")),
            bad_intent.to_json_bytes().unwrap(),
        )
        .unwrap();

        let good_op = "22222222222222222222222222222222";
        let good_dir = quarantine.join(good_op);
        std::fs::create_dir(&good_dir).unwrap();
        std::fs::write(good_dir.join("gone.txt"), b"bye").unwrap();
        let (dev, ino) = crate::core::safe_io::dir_identity(&good_dir).unwrap();
        let good_intent = DeleteIntent {
            op_id: good_op.into(),
            canonical_path: "/projects/OldBook".into(),
            dev,
            ino,
            project_id: "id2".into(),
        };
        let good_intent_path = quarantine.join(format!("{good_op}.intent.json"));
        std::fs::write(&good_intent_path, good_intent.to_json_bytes().unwrap()).unwrap();

        let surviving_book = tmp.path().join("projects").join("StillAlive");
        std::fs::create_dir_all(surviving_book.parent().unwrap()).unwrap();
        Project::create(&surviving_book, "Still Alive").unwrap();
        let (sdev, sino) = crate::core::safe_io::dir_identity(&surviving_book).unwrap();
        let orphan_op = "33333333333333333333333333333333";
        let orphan_intent = DeleteIntent {
            op_id: orphan_op.into(),
            canonical_path: surviving_book.to_string_lossy().into_owned(),
            dev: sdev,
            ino: sino,
            project_id: "id3".into(),
        };
        let orphan_intent_path = quarantine.join(format!("{orphan_op}.intent.json"));
        std::fs::write(&orphan_intent_path, orphan_intent.to_json_bytes().unwrap()).unwrap();

        let pending = recover_quarantine_in(tmp.path());

        assert!(bad_dir.exists());
        assert!(!good_dir.exists());
        assert!(good_intent_path.exists());
        assert!(!orphan_intent_path.exists());
        assert!(surviving_book.exists());
        assert_eq!(
            pending,
            vec![("/projects/OldBook".to_owned(), good_intent_path)]
        );
    }

    #[test]
    fn wait_for_target_idle_blocks_open_book_and_active_close_ticket() {
        let tmp = tempfile::tempdir().unwrap();
        let book = tmp.path().join("BookA");
        let p = Project::create(&book, "Book A").unwrap();
        let state = AppState::default();
        *state.lock() = Some(p);
        assert!(wait_for_target_idle(&state, &book, Duration::from_millis(20)).is_err());

        let ticket = state.close_begun();
        let _old = state.lock().take();
        assert!(wait_for_target_idle(&state, &book, Duration::from_millis(30)).is_err());
        drop(ticket);
        assert!(wait_for_target_idle(&state, &book, Duration::from_millis(30)).is_ok());
    }

    #[test]
    fn lifecycle_blocks_conflicting_delete_reservation() {
        let tmp = tempfile::tempdir().unwrap();
        let projects = tmp.path().join("projects");
        std::fs::create_dir(&projects).unwrap();
        let book = projects.join("BookA");
        Project::create(&book, "Book A").unwrap();
        let life = crate::core::lifecycle::ProjectLifecycle::new();
        let _r = life.try_reserve(&book).unwrap();
        assert!(matches!(life.try_reserve(&book), Err(Error::Busy(_))));
    }
}
