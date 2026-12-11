use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use kalem_sync_engine::crypto::multipart::{multipart_hash, part_hash};
use kalem_sync_engine::model::{Cursor, Key, Version};
use kalem_sync_engine::remote::{
    Body, Caps, Cond, Conditions, Current, Fault, RemoteExec, RemoteOp, Reply,
};
use kalem_sync_engine::shared::ContractControl;
use kalem_sync_engine::vault::Sealed;
use serde::{Deserialize, Serialize};

mod read;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Hosted,
    ListOnly,
}

impl Dialect {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Hosted => "hosted",
            Self::ListOnly => "list-only",
        }
    }
}

const INDEX_V: u32 = 1;

const DEFAULT_PAGE_LEN: usize = 1000;

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug))]
struct ObjectEntry {
    v: String,
    size: u64,
    sha: [u8; 32],
    #[serde(default = "single_part")]
    parts: u32,
}

fn single_part() -> u32 {
    1
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug))]
struct LogEntry {
    seq: u64,
    key: String,
    live: bool,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug))]
struct Index {
    v: u32,
    dialect: String,
    rpid: String,
    salt: [u8; 32],
    next_version: u64,
    key_versions: BTreeMap<String, u64>,
    next_seq: u64,
    epoch: u64,
    page_len: usize,
    objects: BTreeMap<String, ObjectEntry>,
    log: Vec<LogEntry>,
}

#[cfg(test)]
thread_local! {
    static SALT_OVERRIDE: std::cell::RefCell<Option<[u8; 32]>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn seed_salt_for_test(salt: [u8; 32]) {
    SALT_OVERRIDE.with(|s| *s.borrow_mut() = Some(salt));
}

#[cfg(test)]
pub fn clear_salt_override() {
    SALT_OVERRIDE.with(|s| *s.borrow_mut() = None);
}

impl Index {
    fn fresh(dialect: Dialect, rpid: &str) -> Self {
        Self {
            v: INDEX_V,
            dialect: dialect.as_str().to_owned(),
            rpid: rpid.to_owned(),
            #[cfg(test)]
            salt: SALT_OVERRIDE.with(|s| {
                s.borrow()
                    .as_ref()
                    .copied()
                    .unwrap_or_else(rand::random::<[u8; 32]>)
            }),
            #[cfg(not(test))]
            salt: rand::random::<[u8; 32]>(),
            next_version: 0,
            key_versions: BTreeMap::new(),
            next_seq: 1,
            epoch: 0,
            page_len: DEFAULT_PAGE_LEN,
            objects: BTreeMap::new(),
            log: Vec::new(),
        }
    }
}

pub struct DirRemote {
    root: PathBuf,
    rpid: String,
    dialect: Dialect,
    uploads: BTreeMap<String, OpenUpload>,
    completed: BTreeMap<String, Key>,
    next_upload: u64,
}

struct OpenUpload {
    key: Key,
    cond: Cond,
    size: u64,
    parts: u32,
    hash: [u8; 32],
    received: BTreeMap<u32, Vec<u8>>,
}

impl DirRemote {
    #[must_use]
    pub fn open(root: &Path, rpid: &str, dialect: Dialect) -> Self {
        assert!(
            valid_rpid(rpid),
            "dir-remote: the rpid is not a plain folder name"
        );
        Self {
            root: root.to_owned(),
            rpid: rpid.to_owned(),
            dialect,
            uploads: BTreeMap::new(),
            completed: BTreeMap::new(),
            next_upload: 0,
        }
    }

    pub fn expire_upload(&mut self, upload: &str) -> bool {
        self.uploads.remove(upload).is_some() || self.completed.remove(upload).is_some()
    }

    fn vault_dir(&self) -> PathBuf {
        self.root
            .join("kalem-sync")
            .join("v1")
            .join("p")
            .join(&self.rpid)
    }

    fn meta_dir(&self) -> PathBuf {
        self.root.join(".dir-remote")
    }

    fn index_path(&self) -> PathBuf {
        self.meta_dir().join("index.json")
    }

    fn index_tmp(&self) -> PathBuf {
        self.meta_dir().join("index.json.tmp")
    }

    fn lock_path(&self) -> PathBuf {
        self.meta_dir().join("lock")
    }

    fn object_path(&self, key: &Key) -> PathBuf {
        self.vault_dir().join(key.as_str())
    }

    fn prologue(&self) -> Result<(LockGuard, Index), Fault> {
        let guard = acquire(&self.lock_path())?;
        self.clean_tmp();
        Ok((guard, self.load()))
    }

    fn clean_tmp(&self) {
        let _ = fs::remove_file(self.index_tmp());
        for prefix in ["f", "b"] {
            let Ok(entries) = fs::read_dir(self.vault_dir().join(prefix)) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|ext| ext == "tmp") {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }

    fn load(&self) -> Index {
        let bytes = match fs::read(self.index_path()) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Index::fresh(self.dialect, &self.rpid);
            }
            Err(_) => panic!("dir-remote: cannot read its index"),
        };
        let index: Index = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| panic!("dir-remote: its index does not parse"));
        if index.v != INDEX_V {
            panic!("dir-remote: its index is a newer format");
        }
        if index.dialect != self.dialect.as_str() {
            panic!("dir-remote: its index belongs to the other dialect");
        }
        if index.rpid != self.rpid {
            panic!("dir-remote: its index belongs to another vault");
        }
        for key in index
            .objects
            .keys()
            .chain(index.log.iter().map(|entry| &entry.key))
        {
            must_parse(key);
        }
        index
    }

    fn save(&self, index: &Index) {
        let bytes = serde_json::to_vec(index)
            .unwrap_or_else(|_| panic!("dir-remote: cannot encode its index"));
        let tmp = self.index_tmp();
        if fs::write(&tmp, &bytes).is_err() {
            panic!("dir-remote: cannot write its index");
        }
        if fs::rename(&tmp, self.index_path()).is_err() {
            let _ = fs::remove_file(&tmp);
            panic!("dir-remote: cannot publish its index");
        }
    }

    fn put(
        &self,
        index: &mut Index,
        key: &Key,
        cond: &Cond,
        body: &Sealed,
    ) -> Result<Reply, Fault> {
        if !Self::precondition_holds(index, key, cond) {
            return Ok(Reply::Precondition {
                current: self.current(index, key),
            });
        }
        if part_hash(body.bytes()) != *body.sha256() {
            return Err(Fault::HashMismatch);
        }
        let bytes = body.bytes().to_vec();
        let version = self.commit(index, key, bytes, *body.sha256(), 1);
        Ok(Reply::Stored {
            receipt: None,
            version: Some(Version::new(version)),
        })
    }

    fn precondition_holds(index: &Index, key: &Key, cond: &Cond) -> bool {
        match cond {
            Cond::IfMatch(wanted) => index
                .objects
                .get(key.as_str())
                .is_some_and(|entry| entry.v == wanted.as_str()),
            Cond::IfNoneMatchAny => !index.objects.contains_key(key.as_str()),
        }
    }

    fn commit(
        &self,
        index: &mut Index,
        key: &Key,
        bytes: Vec<u8>,
        hash: [u8; 32],
        parts: u32,
    ) -> String {
        let version = match self.dialect {
            Dialect::Hosted => {
                index.next_version += 1;
                index.next_version.to_string()
            }
            Dialect::ListOnly => {
                let counter = index
                    .key_versions
                    .entry(key.as_str().to_owned())
                    .or_insert(0);
                *counter += 1;
                etag(&index.salt, key, *counter)
            }
        };
        let path = self.object_path(key);
        if let Some(parent) = path.parent()
            && fs::create_dir_all(parent).is_err()
        {
            panic!("dir-remote: cannot make an object's folder");
        }
        let mut tmp = path.into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        if fs::write(&tmp, &bytes).is_err() {
            panic!("dir-remote: cannot write an object");
        }
        if fs::rename(&tmp, self.object_path(key)).is_err() {
            let _ = fs::remove_file(&tmp);
            panic!("dir-remote: cannot publish an object");
        }
        let seq = index.next_seq;
        index.next_seq += 1;
        index.objects.insert(
            key.as_str().to_owned(),
            ObjectEntry {
                v: version.clone(),
                size: bytes.len() as u64,
                sha: hash,
                parts,
            },
        );
        index.log.push(LogEntry {
            seq,
            key: key.as_str().to_owned(),
            live: true,
        });
        self.save(index);
        version
    }

    fn upload_create(
        &mut self,
        key: &Key,
        cond: &Cond,
        size: u64,
        parts: u32,
        hash: [u8; 32],
    ) -> Result<Reply, Fault> {
        if parts < 2 || size == 0 {
            return Err(Fault::NoResend {
                status: 400,
                max: None,
            });
        }
        let held = {
            let (_guard, index) = self.prologue()?;
            Self::precondition_holds(&index, key, cond)
        };
        if !held {
            let (_guard, index) = self.prologue()?;
            return Ok(Reply::Precondition {
                current: self.current(&index, key),
            });
        }
        self.uploads.retain(|_, open| open.key != *key);
        self.next_upload += 1;
        let upload = format!("u{}", self.next_upload);
        self.uploads.insert(
            upload.clone(),
            OpenUpload {
                key: key.clone(),
                cond: cond.clone(),
                size,
                parts,
                hash,
                received: BTreeMap::new(),
            },
        );
        Ok(Reply::UploadCreated {
            upload,
            part_size: u64::MAX,
        })
    }

    fn upload_part(
        &mut self,
        upload: &str,
        n: u32,
        body: &[u8],
        hash: [u8; 32],
    ) -> Result<Reply, Fault> {
        let open = self.uploads.get(upload).ok_or(Fault::UploadExpired)?;
        if n == 0 || n > open.parts {
            return Err(Fault::NoResend {
                status: 400,
                max: None,
            });
        }
        if part_hash(body) != hash {
            return Err(Fault::HashMismatch);
        }
        self.uploads
            .get_mut(upload)
            .expect("an open upload stays open")
            .received
            .insert(n, body.to_vec());
        Ok(Reply::PartStored { n })
    }

    fn upload_complete(&mut self, upload: &str) -> Result<Reply, Fault> {
        if let Some(key) = self.completed.get(upload).cloned() {
            let (_guard, index) = self.prologue()?;
            return Ok(Reply::Precondition {
                current: self.current(&index, &key),
            });
        }
        let Some(open) = self.uploads.remove(upload) else {
            return Err(Fault::UploadExpired);
        };
        let whole = (1..=open.parts).all(|n| open.received.contains_key(&n));
        let mut bytes = Vec::new();
        let mut digests = Vec::new();
        if whole {
            for n in 1..=open.parts {
                let part = &open.received[&n];
                bytes.extend_from_slice(part);
                digests.push(part_hash(part));
            }
        }
        let verified =
            whole && bytes.len() as u64 == open.size && multipart_hash(&digests) == Some(open.hash);
        if !verified {
            let missing = !whole || bytes.len() as u64 != open.size;
            self.uploads.insert(upload.to_owned(), open);
            return Err(if missing {
                Fault::NoResend {
                    status: 400,
                    max: None,
                }
            } else {
                Fault::HashMismatch
            });
        }
        let (_guard, mut index) = self.prologue()?;
        if !Self::precondition_holds(&index, &open.key, &open.cond) {
            let key = open.key.clone();
            self.uploads.insert(upload.to_owned(), open);
            return Ok(Reply::Precondition {
                current: self.current(&index, &key),
            });
        }
        let version = self.commit(&mut index, &open.key, bytes, open.hash, open.parts);
        self.completed.insert(upload.to_owned(), open.key.clone());
        Ok(Reply::Stored {
            receipt: None,
            version: Some(Version::new(version)),
        })
    }

    fn upload_abort(&mut self, upload: &str) -> Result<Reply, Fault> {
        if self.uploads.remove(upload).is_some() {
            Ok(Reply::Aborted)
        } else {
            Err(Fault::UploadExpired)
        }
    }
}

impl RemoteExec for DirRemote {
    fn caps(&self) -> Caps {
        match self.dialect {
            Dialect::Hosted => Caps {
                needs_write_epoch: false,
                changes: true,
                current_on_412: true,
                hash_in_listing: true,
                conditions: Conditions::Honoured,
                single_put_max: u64::MAX,
                part_size: u64::MAX,
            },
            Dialect::ListOnly => Caps {
                needs_write_epoch: false,
                changes: false,
                current_on_412: false,
                hash_in_listing: false,
                conditions: Conditions::Honoured,
                single_put_max: u64::MAX,
                part_size: u64::MAX,
            },
        }
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        match op {
            RemoteOp::UploadCreate {
                key,
                cond,
                size,
                parts,
                hash,
                ..
            } => self.upload_create(key, cond, *size, *parts, *hash),
            RemoteOp::UploadPart {
                upload,
                n,
                body,
                hash,
                ..
            } => self.upload_part(upload, *n, body.bytes(), *hash),
            RemoteOp::UploadComplete { upload, .. } => self.upload_complete(upload),
            RemoteOp::UploadAbort { upload } => self.upload_abort(upload),
            RemoteOp::HistoryAppend { .. } | RemoteOp::HistoryBlobCreate { .. } => {
                Err(Fault::Refused(501))
            }
            _ => {
                let (_guard, mut index) = self.prologue()?;
                match op {
                    RemoteOp::List { prefix, after } => {
                        Ok(self.list(&index, *prefix, after.as_ref()))
                    }
                    RemoteOp::Changes { since, prefix } => {
                        self.changes(&index, since.as_ref(), *prefix)
                    }
                    RemoteOp::Get { key } => self.get(&index, key),
                    RemoteOp::GetRange { key, start, end } => {
                        self.get_range(&index, key, *start, *end)
                    }
                    RemoteOp::Put {
                        key, cond, body, ..
                    } => self.put(&mut index, key, cond, body),
                    _ => unreachable!("uploads run above"),
                }
            }
        }
    }
}

impl ContractControl for DirRemote {
    fn control_page_len(&mut self, len: usize) {
        let (_guard, mut index) = self
            .prologue()
            .expect("dir-remote: its own control finds the lock held");
        index.page_len = len;
        self.save(&index);
    }

    fn control_expire(&mut self) {
        let (_guard, mut index) = self
            .prologue()
            .expect("dir-remote: its own control finds the lock held");
        index.epoch += 1;
        self.save(&index);
    }

    fn control_server_delete(&mut self, key: &Key) -> bool {
        let (_guard, mut index) = self
            .prologue()
            .expect("dir-remote: its own control finds the lock held");
        if index.objects.remove(key.as_str()).is_none() {
            return false;
        }
        if fs::remove_file(self.object_path(key)).is_err() {
            panic!("dir-remote: an object its index names is missing");
        }
        let seq = index.next_seq;
        index.next_seq += 1;
        index.log.push(LogEntry {
            seq,
            key: key.as_str().to_owned(),
            live: false,
        });
        self.save(&index);
        true
    }
}

fn valid_rpid(rpid: &str) -> bool {
    !rpid.is_empty()
        && rpid.len() <= 128
        && rpid != "."
        && rpid != ".."
        && !rpid.contains(['/', '\\'])
}

fn must_parse(text: &str) -> Key {
    Key::parse(text).unwrap_or_else(|| panic!("dir-remote: its index names an unreadable key"))
}

fn decode_cursor(cursor: &Cursor) -> Option<(u64, u64)> {
    let rest = cursor.as_str().strip_prefix("v1.")?;
    let (epoch, rest) = rest.split_once('.')?;
    let (seq, _) = rest.split_once('.')?;
    Some((epoch.parse().ok()?, seq.parse().ok()?))
}

fn etag(salt: &[u8; 32], key: &Key, counter: u64) -> String {
    let keyed = blake3::derive_key("kalem dir remote etag v1", salt);
    let mut input = Vec::with_capacity(key.as_str().len() + 8);
    input.extend_from_slice(key.as_str().as_bytes());
    input.extend_from_slice(&counter.to_le_bytes());
    let hash = blake3::keyed_hash(&keyed, &input);
    let mut out = String::with_capacity(32);
    for byte in &hash.as_bytes()[..16] {
        out.push(char::from_digit(u32::from(*byte) >> 4, 16).expect("a hex digit"));
        out.push(char::from_digit(u32::from(*byte) & 15, 16).expect("a hex digit"));
    }
    out
}

#[cfg_attr(test, derive(Debug))]
struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if fs::remove_file(&self.path).is_err() {
            panic!("dir-remote: cannot release its lock");
        }
    }
}

fn acquire(path: &Path) -> Result<LockGuard, Fault> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent()
        && fs::create_dir_all(parent).is_err()
    {
        panic!("dir-remote: cannot make its own folder");
    }
    let pid = std::process::id();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mine = path.with_extension(format!("{pid}.{n}.new"));
    if fs::write(&mine, format!("{pid}\n")).is_err() {
        panic!("dir-remote: cannot write its lock");
    }
    let result = loop {
        match fs::hard_link(&mine, path) {
            Ok(()) => {
                break Ok(LockGuard {
                    path: path.to_owned(),
                });
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                let judged = fs::read(path).ok();
                if judged.as_deref().is_some_and(lock_names_live_pid) {
                    break Err(Fault::Busy { retry_after: None });
                }
                let aside = path.with_extension(format!("{pid}.{n}.stale"));
                if fs::rename(path, &aside).is_ok() {
                    let taken = fs::read(&aside).ok();
                    if taken != judged {
                        let _ = fs::hard_link(&aside, path);
                    }
                    let _ = fs::remove_file(&aside);
                }
            }
            Err(_) => {
                let _ = fs::remove_file(&mine);
                panic!("dir-remote: cannot take its lock");
            }
        }
    };
    let _ = fs::remove_file(&mine);
    result
}

fn lock_names_live_pid(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let Ok(pid) = text.trim().parse::<u32>() else {
        return false;
    };
    pid_running(pid)
}

#[cfg(target_os = "linux")]
fn pid_running(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(windows)]
fn pid_running(pid: u32) -> bool {
    let Ok(out) = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
    else {
        return true;
    };
    out.status.success()
        && String::from_utf8_lossy(&out.stdout).contains(&format!("\",\"{pid}\",\""))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn pid_running(pid: u32) -> bool {
    std::process::Command::new("ps")
        .args(["-p", &pid.to_string()])
        .output()
        .is_ok_and(|out| out.status.success())
}

#[cfg(test)]
#[path = "dir_tests.rs"]
mod tests;
