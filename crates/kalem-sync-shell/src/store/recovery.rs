use super::*;

#[derive(Serialize, Deserialize)]
pub(crate) struct Recovery {
    pub excluded: String,
    pub previous: Option<Binding>,
    pub target: Option<RecoveryTarget>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh_binding: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum RecoveryTarget {
    Create {
        rpid: String,
        seal: ProjectSeal,
    },
    Claim {
        rpid: String,
        stale: Vec<(String, String, Binding)>,
        moves: Vec<(String, bool)>,
        retired: u64,
    },
}

impl RecoveryTarget {
    pub fn rpid(&self) -> &str {
        match self {
            Self::Create { rpid, .. } | Self::Claim { rpid, .. } => rpid,
        }
    }

    pub fn binding(&self, project_id: &str) -> Binding {
        Binding {
            rpid: self.rpid().to_owned(),
            project_id: project_id.to_owned(),
            off: false,
            settled: matches!(self, Self::Create { .. }),
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct ProjectSeal {
    pub(crate) bytes: Vec<u8>,
    pub(crate) hash: [u8; 32],
}

fn recovery_path(
    paths: &SyncPaths,
    account: &str,
    key: &str,
    project_id: &str,
) -> Result<PathBuf, StoreError> {
    let path = paths.account(account).ok_or(StoreError::Corrupt)?;
    let mut hash = blake3::Hasher::new();
    hash.update(project_id.as_bytes());
    hash.update(&[0]);
    hash.update(key.as_bytes());
    Ok(path.join(format!("recovery-{}.json", hash.finalize())))
}

pub(crate) fn read_recovery(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    project_id: &str,
) -> Result<Option<Recovery>, StoreError> {
    read_opt(fs, &recovery_path(paths, account, key, project_id)?)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt))
        .transpose()
}

pub fn has_recovery_for_root(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    key: &str,
    project_id: &str,
) -> Result<bool, StoreError> {
    let Some(accounts) = super::bindings::accounts(fs, paths) else {
        return Err(StoreError::Unreadable);
    };
    for account in accounts {
        if read_recovery(fs, paths, &account, key, project_id)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn read_recovery_for_write(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    project_id: &str,
) -> Result<Option<Recovery>, StoreError> {
    match read_recovery(fs, paths, account, key, project_id) {
        Err(StoreError::Corrupt) => {}
        other => return other,
    }
    let path = recovery_path(paths, account, key, project_id)?;
    let aside = path.with_extension(format!("json.unreadable-{}", rand::random::<u64>()));
    match fs.rename_once(&path, &aside) {
        Ok(()) => log("sync: a recovery plan did not parse and was moved aside"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            log("sync: a recovery plan did not parse and could not be moved aside");
            return Err(StoreError::Unreadable);
        }
    }
    Ok(None)
}

pub(crate) fn save_recovery(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    project_id: &str,
    recovery: &Recovery,
) -> Result<(), StoreError> {
    let path = recovery_path(paths, account, key, project_id)?;
    let bytes = serde_json::to_vec(recovery).map_err(|_| StoreError::Corrupt)?;
    write(fs, &path, &bytes)
}

pub(crate) fn finish_recovery(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    key: &str,
    project_id: &str,
) -> Result<(), StoreError> {
    let path = recovery_path(paths, account, key, project_id)?;
    let dir = path.parent().ok_or(StoreError::Corrupt)?;
    match fs.remove_file(&path) {
        Ok(()) => fs.sync_dir(dir),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => Err(e),
    }
    .map_err(|e| StoreError::NotSaved { kind: e.kind() })
}

pub(crate) fn recovery_move(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    rpid: &str,
    retired: u64,
    existed: bool,
) -> Result<(), StoreError> {
    let path = paths.vault(account, rpid).ok_or(StoreError::Corrupt)?;
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!(".retired-{retired}"));
    let aside = Path::new(&aside);
    let exists = |at| {
        fs.stat(at)
            .map(|entry| entry.is_some())
            .map_err(|e| StoreError::NotSaved { kind: e.kind() })
    };
    match (existed, exists(&path)?, exists(aside)?) {
        (true, true, false) => fs
            .rename(&path, aside)
            .map_err(|e| StoreError::NotSaved { kind: kind_of(&e) })?,
        (true, false, true) => {}
        (false, false, false) => return Ok(()),
        _ => return Err(StoreError::Corrupt),
    }
    fs.sync_dir(path.parent().ok_or(StoreError::Corrupt)?)
        .map_err(|e| StoreError::NotSaved { kind: e.kind() })
}
