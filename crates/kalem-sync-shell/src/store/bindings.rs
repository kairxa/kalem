use super::*;
use crate::history_capture::replay::Replay;
use kalem_core::fs::with_background_io;
use kalem_core::git::checkpoint_key::CheckpointBinding;

type ExtraFields = BTreeMap<String, serde_json::Value>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryConsent {
    pub id: u64,
    pub key_id: String,
    pub repository: String,
    pub start: Option<String>,
    #[cfg(any(test, feature = "test-hooks"))]
    #[serde(default, skip_serializing_if = "Replay::is_empty")]
    pub replay: Replay,
    #[cfg(not(any(test, feature = "test-hooks")))]
    #[serde(default, skip_serializing_if = "Replay::is_empty")]
    pub(crate) replay: Replay,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedHistoryConsent {
    pub interval: HistoryConsent,
    pub end: Option<String>,
    #[serde(flatten)]
    extra: ExtraFields,
}

const CLOSED_HISTORY_LIMIT: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub rpid: String,
    pub project_id: String,
    #[serde(default)]
    pub off: bool,
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub fetched: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<Box<HistoryConsent>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history_closed: Vec<ClosedHistoryConsent>,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

// adr:e4-2b-1-keyless-seed
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupersededBinding {
    pub root: String,
    pub binding: Binding,
    pub at_ms: u64,
    #[serde(flatten)]
    extra: ExtraFields,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bindings {
    format: u32,
    pub bindings: BTreeMap<String, Binding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub superseded: Vec<SupersededBinding>,
    #[serde(flatten)]
    extra: ExtraFields,
}

impl Bindings {
    #[must_use]
    pub fn new() -> Self {
        Self {
            format: 1,
            bindings: BTreeMap::new(),
            superseded: Vec::new(),
            extra: ExtraFields::new(),
        }
    }

    pub fn read(fs: &dyn ProjectFs, path: &Path) -> Result<Self, StoreError> {
        let Some(bytes) = read_opt(fs, path)? else {
            return Ok(Self::new());
        };
        Self::decode(&bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, StoreError> {
        match serde_json::from_slice::<Self>(bytes) {
            Ok(file) if file.format == 1 => Ok(file),
            _ => Err(StoreError::Corrupt),
        }
    }

    pub fn write(&self, fs: &dyn ProjectFs, path: &Path) -> Result<(), StoreError> {
        write(fs, path, &self.encode()?)
    }

    fn encode(&self) -> Result<Vec<u8>, StoreError> {
        serde_json::to_vec(self).map_err(|_| StoreError::NotSaved {
            kind: std::io::ErrorKind::Other,
        })
    }
}

#[must_use]
pub fn root_key(root: &Path) -> String {
    kalem_core::fs::canonical(root)
        .unwrap_or_else(|| root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn equivalent_key_norm(path: &Path) -> String {
    kalem_core::project::backup::desktop::normalize_for_compare(path)
        .to_string_lossy()
        .into_owned()
}

#[must_use]
pub fn lookup_equivalent(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    root: &Path,
    current: Option<&str>,
) -> Lookup {
    let exact = root_key(root);
    let target_norm = equivalent_key_norm(root);
    let Some(mut accounts) = accounts(fs, paths) else {
        kalem_core::log("sync: the sync store does not list; a book opens held, not driven");
        return Lookup::Unknown;
    };
    if let Some(current) = current
        && let Some(i) = accounts.iter().position(|a| a == current)
    {
        let first = accounts.remove(i);
        accounts.insert(0, first);
    }
    for account in accounts {
        let Some(path) = paths.bindings(&account) else {
            continue;
        };
        match Bindings::read(fs, &path) {
            Ok(mut file) => {
                if let Some(binding) = file.bindings.remove(&exact) {
                    return Lookup::Bound(Bound { account, binding });
                }
                let matched = file
                    .bindings
                    .keys()
                    .find(|k| equivalent_key_norm(Path::new(k)) == target_norm)
                    .cloned();
                if let Some(k) = matched
                    && let Some(binding) = file.bindings.remove(&k)
                {
                    return Lookup::Bound(Bound { account, binding });
                }
            }
            Err(_) => {
                kalem_core::log(
                    "sync: a bindings file does not read; a book opens held, not driven",
                );
                return Lookup::Unknown;
            }
        }
    }
    Lookup::Unbound
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub account: String,
    pub binding: Binding,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    Bound(Bound),
    Unbound,
    Unknown,
}

#[cfg(test)]
impl Lookup {
    pub fn bound(self) -> Option<Bound> {
        match self {
            Self::Bound(bound) => Some(bound),
            Self::Unbound | Self::Unknown => None,
        }
    }
}

pub(super) fn accounts(fs: &dyn ProjectFs, paths: &SyncPaths) -> Option<Vec<String>> {
    let entries = match fs.list(paths.root()) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut accounts: Vec<String> = entries
        .into_iter()
        .filter(|entry| entry.is_dir && safe_name(&entry.name))
        .map(|entry| entry.name)
        .collect();
    accounts.sort();
    Some(accounts)
}

#[must_use]
pub fn lookup(fs: &dyn ProjectFs, paths: &SyncPaths, root: &Path, current: Option<&str>) -> Lookup {
    lookup_key(fs, paths, &root_key(root), current)
}

#[must_use]
pub fn lookup_key(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    key: &str,
    current: Option<&str>,
) -> Lookup {
    let Some(mut accounts) = accounts(fs, paths) else {
        kalem_core::log("sync: the sync store does not list; a book opens held, not driven");
        return Lookup::Unknown;
    };
    if let Some(current) = current
        && let Some(i) = accounts.iter().position(|a| a == current)
    {
        let first = accounts.remove(i);
        accounts.insert(0, first);
    }
    for account in accounts {
        let Some(path) = paths.bindings(&account) else {
            continue;
        };
        match Bindings::read(fs, &path) {
            Ok(mut file) => {
                if let Some(binding) = file.bindings.remove(key) {
                    return Lookup::Bound(Bound { account, binding });
                }
            }
            Err(_) => {
                kalem_core::log(
                    "sync: a bindings file does not read; a book opens held, not driven",
                );
                return Lookup::Unknown;
            }
        }
    }
    Lookup::Unbound
}

pub fn bindings_to(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    rpid: &str,
) -> Result<Vec<(String, String, Binding)>, StoreError> {
    let mut out = Vec::new();
    for account in accounts(fs, paths).ok_or(StoreError::Unreadable)? {
        let Some(path) = paths.bindings(&account) else {
            continue;
        };
        let file = Bindings::read(fs, &path).map_err(|_| StoreError::Unreadable)?;
        for (key, binding) in file.bindings {
            if binding.rpid == rpid {
                out.push((account.clone(), key, binding));
            }
        }
    }
    Ok(out)
}

pub fn unbind(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
) -> Result<(), StoreError> {
    let path = paths.bindings(account).ok_or(StoreError::Corrupt)?;
    let mut file = Bindings::read(fs, &path)?;
    if file.bindings.remove(key).is_some() {
        file.write(fs, &path)?;
    }
    Ok(())
}

pub fn set_settled(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
) -> Result<bool, StoreError> {
    let path = paths.bindings(account).ok_or(StoreError::Corrupt)?;
    let mut file = Bindings::read(fs, &path)?;
    let Some(binding) = file.bindings.get_mut(key) else {
        return Ok(false);
    };
    if binding.settled {
        return Ok(true);
    }
    binding.settled = true;
    file.write(fs, &path)?;
    Ok(true)
}

pub fn binding_of(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
) -> Result<Option<Binding>, StoreError> {
    let path = paths.bindings(account).ok_or(StoreError::Corrupt)?;
    Ok(Bindings::read(fs, &path)?.bindings.remove(key))
}

pub(crate) struct BindingEnd {
    pub at: WallMillis,
    pub tip: Option<String>,
}

#[cfg(test)]
pub fn bind(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    binding: Binding,
) -> Result<(), StoreError> {
    bind_at(fs, paths, account, key, binding, || BindingEnd {
        at: WallMillis::from_unix_ms(0),
        tip: None,
    })
}

pub(crate) fn bind_at(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    mut binding: Binding,
    close: impl FnOnce() -> BindingEnd,
) -> Result<(), StoreError> {
    let path = paths.bindings(account).ok_or(StoreError::Corrupt)?;
    let mut file = Bindings::read(fs, &path)?;
    let current = file.bindings.get_mut(key);
    if let Some(current) = current
        && current.rpid == binding.rpid
        && current.project_id == binding.project_id
    {
        current.off = binding.off;
        current.settled = binding.settled;
        current.fetched = binding.fetched;
        current.extra.append(&mut binding.extra);
        if current.off && current.history.is_some() {
            set_history_consent(current, None, close().tip);
        }
    } else {
        binding.history = None;
        binding.history_closed.clear();
        if let Some(current) = file.bindings.insert(key.to_owned(), binding)
            && current.history.is_some()
        {
            file.superseded.push(ended_binding(key, current, close()));
        }
    }
    file.write(fs, &path)
}

fn ended_binding(key: &str, mut binding: Binding, end: BindingEnd) -> SupersededBinding {
    set_history_consent(&mut binding, None, end.tip);
    SupersededBinding {
        root: key.to_owned(),
        binding,
        at_ms: end.at.unix_ms(),
        extra: ExtraFields::new(),
    }
}

pub(crate) fn supersede_binding(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    excluded: &str,
    mut binding: Binding,
    close: impl FnOnce() -> BindingEnd,
) -> Result<(), StoreError> {
    let path = paths.bindings(account).ok_or(StoreError::Corrupt)?;
    let mut file = Bindings::read(fs, &path)?;
    let current = file.bindings.get(key).ok_or(StoreError::Corrupt)?;
    if current.rpid == binding.rpid && current.project_id == binding.project_id {
        return Ok(());
    }
    if current.rpid != excluded || current.project_id != binding.project_id {
        return Err(StoreError::Corrupt);
    }
    file.superseded
        .push(ended_binding(key, current.clone(), close()));
    binding.history = None;
    binding.history_closed.clear();
    file.bindings.insert(key.to_owned(), binding);
    file.write(fs, &path)
}

pub fn set_off(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    off: bool,
    boundary: Option<String>,
) -> Result<bool, StoreError> {
    let path = paths.bindings(account).ok_or(StoreError::Corrupt)?;
    let mut file = Bindings::read(fs, &path)?;
    let Some(binding) = file.bindings.get_mut(key) else {
        return Ok(false);
    };
    if binding.off == off && (!off || binding.history.is_none()) {
        return Ok(true);
    }
    binding.off = off;
    if off {
        set_history_consent(binding, None, boundary);
    }
    file.write(fs, &path)?;
    Ok(true)
}

pub fn save_history_replay(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    root: &str,
    scope: &CheckpointBinding,
    replay: &Replay,
) -> Result<bool, StoreError> {
    with_background_io(|| {
        let path = paths.bindings(&scope.account).ok_or(StoreError::Corrupt)?;
        let bytes = match fs.read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(_) => return Err(StoreError::Unreadable),
        };
        let mut file = Bindings::decode(&bytes)?;
        let Some(binding) = file.bindings.get_mut(root).filter(|binding| {
            !binding.off
                && binding.settled
                && binding.rpid == scope.rpid
                && binding.project_id == scope.project_id
        }) else {
            return Ok(false);
        };
        let Some(interval) = binding
            .history
            .as_mut()
            .filter(|record| record.id == scope.interval && record.repository == scope.repository)
        else {
            return Ok(false);
        };
        interval.replay = replay.clone();
        write_confirmed(fs, &path, &file.encode()?)?;
        Ok(true)
    })
}

pub fn set_history_consent(
    binding: &mut Binding,
    next: Option<HistoryConsent>,
    end: Option<String>,
) {
    if let Some(mut interval) = binding.history.take() {
        interval.replay = Replay::default();
        binding.history_closed.push(ClosedHistoryConsent {
            interval: *interval,
            end,
            extra: ExtraFields::new(),
        });
        let stale = binding
            .history_closed
            .len()
            .saturating_sub(CLOSED_HISTORY_LIMIT);
        binding.history_closed.drain(..stale);
    }
    binding.history = next.map(Box::new);
}

#[cfg(test)]
mod equivalent_tests {
    use super::*;
    use kalem_core::fs::StdFs;

    #[cfg(unix)]
    #[test]
    fn lookup_equivalent_matches_nonexistent_candidate_under_symlinked_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let real_parent = tmp.path().join("real");
        std::fs::create_dir(&real_parent).unwrap();
        let link_parent = tmp.path().join("link");
        std::os::unix::fs::symlink(&real_parent, &link_parent).unwrap();

        let paths = SyncPaths::new(&tmp.path().join("data"), None);
        let acct_dir = paths.root().join("acct_1");
        std::fs::create_dir_all(&acct_dir).unwrap();
        let mut file = Bindings::new();
        let stored_key = real_parent.join("MyBook").to_string_lossy().into_owned();
        file.bindings.insert(
            stored_key,
            Binding {
                rpid: "rpid_1".into(),
                project_id: "proj_1".into(),
                off: false,
                settled: true,
                fetched: true,
                history: None,
                history_closed: Vec::new(),
                extra: BTreeMap::new(),
            },
        );
        file.write(&StdFs, &paths.bindings("acct_1").unwrap())
            .unwrap();

        let candidate = link_parent.join("MyBook");
        assert!(matches!(
            lookup_equivalent(&StdFs, &paths, &candidate, None),
            Lookup::Bound(_)
        ));
        let other = link_parent.join("MyBook-2");
        assert_eq!(
            lookup_equivalent(&StdFs, &paths, &other, None),
            Lookup::Unbound
        );
    }
}
