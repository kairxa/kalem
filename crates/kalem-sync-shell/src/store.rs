use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kalem_sync_engine::gov::SharedGovernor;
use kalem_sync_engine::hosted::auth::{Pins, parse_pins, pins_json};
use kalem_sync_engine::model::{DeviceId, Millis, WallMillis};
use kalem_sync_engine::state::{DayBound, DeviceState, SyncState, VaultActivity};
use serde::{Deserialize, Serialize};

use kalem_core::{fs::ProjectFs, log};
mod bindings;
pub use bindings::*;
mod durable;
pub use durable::write_confirmed as write_vault;
use durable::{kind_of, write, write_confirmed, write_pointer};
mod recovery;
#[cfg(test)]
mod timing_tests;
pub use recovery::{ProjectSeal, has_recovery_for_root};

pub fn check_root_unbound_static(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    key: &str,
    project_id: &str,
    current_account: Option<&str>,
) -> Result<(), kalem_core::IpcError> {
    match lookup_key(fs, paths, key, current_account) {
        Lookup::Unbound => {}
        Lookup::Bound(_) => {
            return Err(kalem_core::Error::Invalid(
                "This book is linked to Kalem Sync and cannot be deleted from this device yet."
                    .into(),
            )
            .into());
        }
        Lookup::Unknown => {
            return Err(kalem_core::Error::Unavailable(
                "Sync bindings could not be checked right now",
            )
            .into());
        }
    }
    match has_recovery_for_root(fs, paths, key, project_id) {
        Ok(false) => Ok(()),
        Ok(true) => Err(kalem_core::Error::Invalid(
            "This book has pending Kalem Sync recovery state and cannot be deleted yet.".into(),
        )
        .into()),
        Err(_) => Err(kalem_core::Error::Unavailable(
            "Sync recovery state could not be checked right now",
        )
        .into()),
    }
}
pub(super) use recovery::{
    Recovery, RecoveryTarget, finish_recovery, read_recovery, read_recovery_for_write,
    recovery_move, save_recovery,
};

pub const RESERVE_BLOCK: u64 = 200;
pub const RESERVE_MARGIN: u64 = 50;
#[cfg(test)]
const DAY_MS: u64 = 86_400_000;

#[derive(Debug)]
pub enum StoreError {
    Corrupt,
    Unreadable,
    NotSaved { kind: std::io::ErrorKind },
}

const READ_TRIES: [std::time::Duration; 3] = [
    std::time::Duration::from_millis(150),
    std::time::Duration::from_millis(300),
    std::time::Duration::from_millis(500),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncPaths {
    root: PathBuf,
}

impl SyncPaths {
    #[must_use]
    pub fn new(app_local_data: &Path, profile: Option<&str>) -> Self {
        let base = match profile {
            Some(p) => app_local_data.join("profiles").join(p),
            None => app_local_data.to_path_buf(),
        };
        Self {
            root: base.join("sync"),
        }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn lock(&self) -> PathBuf {
        self.root.join("lock")
    }

    #[must_use]
    pub fn account(&self, account: &str) -> Option<PathBuf> {
        safe_name(account).then(|| self.root.join(account))
    }

    #[must_use]
    pub fn vault(&self, account: &str, rpid: &str) -> Option<PathBuf> {
        if !safe_name(rpid) {
            return None;
        }
        self.account(account)
            .map(|dir| dir.join(format!("{rpid}.json")))
    }

    #[must_use]
    pub fn device(&self, account: &str) -> Option<PathBuf> {
        self.account(account).map(|dir| dir.join("device.json"))
    }

    #[must_use]
    pub fn bindings(&self, account: &str) -> Option<PathBuf> {
        self.account(account).map(|dir| dir.join("bindings.json"))
    }

    #[must_use]
    pub fn pins(&self) -> PathBuf {
        self.root.join("pins.json")
    }

    #[must_use]
    pub fn current(&self) -> PathBuf {
        self.root.join("account.json")
    }

    #[must_use]
    pub fn notices(&self, account: &str) -> Option<PathBuf> {
        self.account(account).map(|dir| dir.join("notices.json"))
    }
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
#[must_use]
pub fn utc_day(now: Millis) -> u64 {
    now.as_u64() / DAY_MS
}

#[must_use]
pub fn utc_day_string(wall: WallMillis) -> Option<String> {
    let millis = i64::try_from(wall.unix_ms()).ok()?;
    let day = chrono::DateTime::from_timestamp_millis(millis)?.date_naive();
    Some(day.format("%Y-%m-%d").to_string())
}

#[cfg(test)]
#[must_use]
pub fn next_midnight(now: Millis) -> u64 {
    utc_day(now).saturating_add(1).saturating_mul(DAY_MS)
}

fn read_opt(fs: &dyn ProjectFs, path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    let mut waits = READ_TRIES.iter();
    loop {
        match fs.read(path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => match waits.next() {
                Some(wait) => std::thread::sleep(*wait),
                None => return Err(StoreError::Unreadable),
            },
        }
    }
}

pub fn read_vault(fs: &dyn ProjectFs, path: &Path) -> Result<Option<SyncState>, StoreError> {
    let Some(bytes) = read_opt(fs, path)? else {
        return Ok(None);
    };
    let (state, dropped_receipts) =
        SyncState::parse_with_migration_stats(&bytes).map_err(|_| StoreError::Corrupt)?;
    if dropped_receipts != 0 {
        log(&format!(
            "sync: dropped {dropped_receipts} legacy applying receipts"
        ));
    }
    Ok(Some(state))
}

pub(super) struct HistorySegments {
    fs: Arc<dyn ProjectFs>,
    root: PathBuf,
}

impl HistorySegments {
    pub(super) fn open(fs: Arc<dyn ProjectFs>, vault: &Path, state: &SyncState) -> Self {
        let segments = Self {
            fs,
            root: vault.with_extension("history"),
        };
        let _ = segments.sweep(&state.history.segment_names());
        segments
    }

    fn sweep(&self, keep: &std::collections::BTreeSet<String>) -> std::io::Result<()> {
        use std::io::ErrorKind;
        let entries = match self.fs.list(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let name = entry.name.strip_suffix(".kalem-tmp").unwrap_or(&entry.name);
            if entry.is_file && segment_name(name) && (name != entry.name || !keep.contains(name)) {
                match self.fs.remove_file(&self.root.join(entry.name)) {
                    Ok(()) => {}
                    Err(error) if error.kind() == ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }

    pub(super) fn read(&self, name: &str, size: u64) -> Option<Vec<u8>> {
        if !segment_name(name) {
            return None;
        }
        let max_sealed = kalem_sync_engine::hist::HISTORY_READER_SEALED_MAX as u64;
        let capped = size.min(max_sealed);
        let bytes = self
            .fs
            .read_regular_max(&self.root.join(name), capped)
            .ok()?;
        (bytes.len() as u64 <= capped).then_some(bytes)
    }

    pub(super) fn exec(
        &self,
        op: &kalem_sync_engine::local::HistoryIo,
    ) -> kalem_sync_engine::local::LocalReply {
        use kalem_sync_engine::local::{HistoryIo, LocalReply};
        match op {
            HistoryIo::Read { name, size } if segment_name(name) => {
                LocalReply::HistoryRead(self.fs.read_max(&self.root.join(name), *size).ok())
            }
            HistoryIo::Save { name, bytes } if segment_name(name) => {
                let saved = self.fs.create_dir_all(&self.root).is_ok()
                    && self.fs.write_secret(&self.root.join(name), bytes).is_ok();
                LocalReply::HistorySaved(saved)
            }
            HistoryIo::Sweep(keep) => LocalReply::HistorySwept(self.sweep(keep).is_ok()),
            _ => LocalReply::HistorySaved(false),
        }
    }
}

fn segment_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn read_pins(fs: &dyn ProjectFs, paths: &SyncPaths) -> Result<Pins, StoreError> {
    let Some(bytes) = read_opt(fs, &paths.pins())? else {
        return Ok(Pins::empty());
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| StoreError::Corrupt)?;
    parse_pins(text).map_err(|_| StoreError::Corrupt)
}

pub fn write_pins(fs: &dyn ProjectFs, paths: &SyncPaths, pins: &Pins) -> Result<(), StoreError> {
    write(fs, &paths.pins(), pins_json(pins).as_bytes())
}

pub fn read_current(fs: &dyn ProjectFs, paths: &SyncPaths) -> Result<Option<String>, StoreError> {
    let Some(bytes) = read_opt(fs, &paths.current())? else {
        return Ok(None);
    };
    let file: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
    let id = file
        .get("account")
        .and_then(serde_json::Value::as_str)
        .filter(|_| file.get("v").and_then(serde_json::Value::as_u64) == Some(1))
        .filter(|id| safe_name(id));
    id.map(str::to_owned).map(Some).ok_or(StoreError::Corrupt)
}

pub fn write_current(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
) -> Result<(), StoreError> {
    if !safe_name(account) {
        return Err(StoreError::Corrupt);
    }
    let bytes = serde_json::json!({"v": 1, "account": account}).to_string();
    write_pointer(fs, &paths.current(), bytes.as_bytes())
}

pub fn clear_current(fs: &dyn ProjectFs, paths: &SyncPaths) -> Result<(), StoreError> {
    match fs.remove_file(&paths.current()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(StoreError::NotSaved { kind: e.kind() }),
    }
}

#[must_use]
pub fn delete_on_of(fs: &dyn ProjectFs, paths: &SyncPaths, account: &str) -> Option<u64> {
    let bytes = read_opt(fs, &paths.current()).ok()??;
    let file: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    if file.get("account").and_then(serde_json::Value::as_str) != Some(account) {
        return None;
    }
    file.get("delete_on").and_then(serde_json::Value::as_u64)
}

pub fn note_delete_on(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    delete_on: Option<u64>,
) -> Result<(), StoreError> {
    let current = read_current(fs, paths).map_err(|_| StoreError::NotSaved {
        kind: std::io::ErrorKind::Other,
    })?;
    if current.as_deref() != Some(account) {
        return Ok(());
    }
    let mut file = serde_json::json!({"v": 1, "account": account});
    if let Some(day) = delete_on {
        file["delete_on"] = serde_json::Value::from(day);
    }
    write_pointer(fs, &paths.current(), file.to_string().as_bytes())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticesState {
    pub etag: Option<String>,
    pub rev: String,
    pub dismissed: Vec<String>,
    pub file: serde_json::Value,
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn read_notices(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
) -> Result<Option<NoticesState>, StoreError> {
    let Some(path) = paths.notices(account) else {
        return Ok(None);
    };
    let Some(bytes) = read_opt(fs, &path)? else {
        return Ok(None);
    };
    let file: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
    let map = file.as_object().ok_or(StoreError::Corrupt)?;
    if map.get("v").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err(StoreError::Corrupt);
    }
    let etag = match map.get("etag") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(etag)) => Some(etag.clone()),
        Some(_) => return Err(StoreError::Corrupt),
    };
    let rev = map
        .get("rev")
        .and_then(serde_json::Value::as_str)
        .ok_or(StoreError::Corrupt)?;
    let dismissed = map
        .get("dismissed")
        .and_then(serde_json::Value::as_array)
        .ok_or(StoreError::Corrupt)?
        .iter()
        .map(|id| id.as_str().map(str::to_owned).ok_or(StoreError::Corrupt))
        .collect::<Result<Vec<_>, _>>()?;
    let body = map
        .get("file")
        .filter(|body| body.is_object())
        .ok_or(StoreError::Corrupt)?;
    Ok(Some(NoticesState {
        etag,
        rev: rev.to_owned(),
        dismissed,
        file: body.clone(),
    }))
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn write_notices(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    state: &NoticesState,
) -> Result<(), StoreError> {
    let Some(path) = paths.notices(account) else {
        return Err(StoreError::Corrupt);
    };
    let bytes = serde_json::json!({
        "v": 1,
        "etag": state.etag,
        "rev": state.rev,
        "dismissed": state.dismissed,
        "file": state.file,
    })
    .to_string();
    write(fs, &path, bytes.as_bytes())
}

#[must_use]
pub fn device_id_from(bytes: [u8; 5]) -> DeviceId {
    let text = kalem_sync_engine::crypto::encoding::to_b32(&bytes);
    DeviceId::parse(&text).expect("five bytes are eight base32 characters")
}

// adr:e4-2b-1-keyless-seed
pub struct DeviceOwner {
    fs: Arc<dyn ProjectFs>,
    path: PathBuf,
    image: DeviceState,
}

impl DeviceOwner {
    pub fn open(
        fs: Arc<dyn ProjectFs>,
        path: PathBuf,
        fresh: DeviceId,
    ) -> Result<Self, StoreError> {
        let image = match read_opt(fs.as_ref(), &path)? {
            Some(bytes) => DeviceState::parse(&bytes).map_err(|_| StoreError::Corrupt)?,
            None => {
                let image = DeviceState {
                    device: fresh,
                    floor: 0,
                    day: None,
                    hosted_device_id: None,
                };
                write(fs.as_ref(), &path, image.to_json().as_bytes())?;
                image
            }
        };
        Ok(Self { fs, path, image })
    }

    #[must_use]
    pub fn image(&self) -> &DeviceState {
        &self.image
    }

    fn commit(&mut self, next: DeviceState) -> Result<(), StoreError> {
        if next == self.image {
            return Ok(());
        }
        write(self.fs.as_ref(), &self.path, next.to_json().as_bytes())?;
        self.image = next;
        Ok(())
    }

    pub fn note_floor(&mut self, floor: u64) -> Result<(), StoreError> {
        if floor <= self.image.floor {
            return Ok(());
        }
        let mut next = self.image.clone();
        next.floor = floor;
        self.commit(next)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_hosted_device_id(&mut self, id: &str) -> Result<(), StoreError> {
        let mut next = self.image.clone();
        next.hosted_device_id = Some(id.to_owned());
        self.commit(next)
    }

    pub fn resume(&self, gov: &SharedGovernor, now: Millis) {
        let Some(day) = &self.image.day else {
            return;
        };
        let mut gov = gov.lock();
        gov.set_reserved(day.utc_day, day.reserved);
        gov.resume_day(now, day.utc_day, day.reserved);
    }

    pub fn reserve(&mut self, gov: &SharedGovernor, now: Millis) -> Result<(), StoreError> {
        let (today, used) = {
            let gov = gov.lock();
            let today = gov.request_day(now);
            (today, gov.day_used(now))
        };
        let today = self
            .image
            .day
            .as_ref()
            .map_or(today, |day| today.max(day.utc_day));
        let current = self
            .image
            .day
            .as_ref()
            .filter(|day| day.utc_day == today)
            .map(|day| day.reserved);
        let wanted = match current {
            Some(reserved) if used.saturating_add(RESERVE_MARGIN) < reserved => {
                gov.lock().set_reserved(today, reserved);
                return Ok(());
            }
            Some(reserved) => reserved.max(used).saturating_add(RESERVE_BLOCK),
            None => used.saturating_add(RESERVE_BLOCK),
        };
        let mut next = self.image.clone();
        next.day = Some(DayBound {
            utc_day: today,
            reserved: wanted,
        });
        match self.commit(next) {
            Ok(()) => {
                gov.lock().set_reserved(today, wanted);
                Ok(())
            }
            Err(e) => {
                gov.lock()
                    .note_reserve_failed(now, today, current.unwrap_or(used));
                Err(e)
            }
        }
    }
}

pub fn remove_account(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
) -> Result<(), StoreError> {
    let Some(dir) = paths.account(account) else {
        return Ok(());
    };
    let entries = match fs.list(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(StoreError::NotSaved { kind: e.kind() }),
    };
    for entry in entries {
        let path = dir.join(&entry.name);
        if entry.is_file {
            fs.remove_file(&path)
                .map_err(|e| StoreError::NotSaved { kind: e.kind() })?;
        } else if entry.is_dir && entry.name.strip_suffix(".history").is_some_and(safe_name) {
            remove_history_dir(fs, &path)?;
        }
    }
    match fs.remove_dir(&dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(StoreError::NotSaved { kind: e.kind() }),
    }
}

fn remove_history_dir(fs: &dyn ProjectFs, dir: &Path) -> Result<(), StoreError> {
    let saved = |error: std::io::Error| StoreError::NotSaved { kind: error.kind() };
    let files = match fs.list(dir) {
        Ok(files) => files,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(saved(error)),
    };
    for file in files {
        if file.is_file && segment_name(file.name.strip_suffix(".kalem-tmp").unwrap_or(&file.name))
        {
            match fs.remove_file(&dir.join(file.name)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(saved(error)),
            }
        }
    }
    match fs.remove_dir(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(saved(error)),
    }
}

pub fn retire_vault(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    rpid: &str,
    retired_at: WallMillis,
) -> Result<bool, StoreError> {
    let Some(path) = paths.vault(account, rpid) else {
        return Err(StoreError::NotSaved {
            kind: std::io::ErrorKind::InvalidInput,
        });
    };
    let retired = match fs.stat(&path) {
        Ok(None) => false,
        Ok(Some(_)) => {
            let mut aside = path.clone().into_os_string();
            aside.push(format!(".retired-{}", retired_at.unix_ms()));
            fs.rename(&path, Path::new(&aside))
                .map_err(|e| StoreError::NotSaved { kind: kind_of(&e) })?;
            true
        }
        Err(e) => return Err(StoreError::NotSaved { kind: e.kind() }),
    };
    remove_history_dir(fs, &path.with_extension("history"))?;
    Ok(retired)
}

fn vault_state_id(name: &str) -> Option<&str> {
    let rpid = name.strip_suffix(".json")?;
    (!matches!(rpid, "device" | "bindings") && !rpid.starts_with("recovery-") && safe_name(rpid))
        .then_some(rpid)
}

#[must_use]
pub fn vault_ids(fs: &dyn ProjectFs, paths: &SyncPaths, account: &str) -> Vec<String> {
    let Some(entries) = paths.account(account).and_then(|dir| fs.list(&dir).ok()) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter(|entry| entry.is_file)
        .filter_map(|entry| vault_state_id(&entry.name).map(str::to_owned))
        .collect()
}

#[must_use]
pub fn read_activity(fs: &dyn ProjectFs, path: &Path) -> VaultActivity {
    match read_opt(fs, path) {
        Ok(Some(bytes)) => VaultActivity::from_state_file(&bytes),
        _ => VaultActivity::default(),
    }
}

pub fn write_vault_state(fs: &dyn ProjectFs, path: &Path, state: &[u8]) -> Result<(), StoreError> {
    let refused = match write_vault(fs, path, state) {
        Err(StoreError::NotSaved { kind }) if out_of_room(kind) => StoreError::NotSaved { kind },
        done => return done,
    };
    let Ok(mut core) = SyncState::parse(state) else {
        return Err(refused);
    };
    if core.activity == VaultActivity::default() {
        return Err(refused);
    }
    core.activity = VaultActivity::default();
    let saved = write_vault(fs, path, core.to_json().as_bytes());
    log(if saved.is_ok() {
        "sync: the state did not fit with its activity counts; saved without them"
    } else {
        "sync: the state did not fit, with or without its activity counts"
    });
    saved
}

fn out_of_room(kind: std::io::ErrorKind) -> bool {
    use std::io::ErrorKind;
    matches!(
        kind,
        ErrorKind::StorageFull | ErrorKind::FileTooLarge | ErrorKind::QuotaExceeded
    )
}

#[must_use]
pub fn all_states(fs: &dyn ProjectFs, paths: &SyncPaths) -> Option<Vec<SyncState>> {
    let mut out = Vec::new();
    for account in accounts(fs, paths)? {
        let Some(dir) = paths.account(&account) else {
            continue;
        };
        let entries = fs.list(&dir).ok()?;
        for entry in entries {
            if !entry.is_file || vault_state_id(&entry.name).is_none() {
                continue;
            }
            match read_vault(fs, &dir.join(&entry.name)) {
                Ok(Some(state)) => out.push(state),
                Err(StoreError::Unreadable) => return None,
                Ok(None) | Err(_) => {}
            }
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
