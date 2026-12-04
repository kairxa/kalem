use std::collections::{BTreeMap, BTreeSet};

use crate::model::{B3, IdentOf, Key, Origin};
use crate::remote::Body;

pub type Opaque = BTreeMap<String, BTreeSet<B3>>;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Scope {
    All,
    Touched(BTreeSet<String>),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum LocalOp {
    Scan {
        scope: Scope,
        opaque: Opaque,
    },
    Read(Vec<String>),
    StageFirstSync {
        source: String,
        target: String,
        expect: B3,
    },
    CleanFirstSync(Vec<(String, B3)>),
    Apply(ApplyBatch),
    History(HistoryIo),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum HistoryIo {
    Read {
        name: String,
        size: u64,
    },
    Save {
        name: String,
        bytes: std::sync::Arc<[u8]>,
    },
    Sweep(BTreeSet<String>),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct LocalView {
    pub files: BTreeMap<String, LocalEntry>,
    pub stashes: BTreeMap<Key, B3>,
    pub project_id: Option<String>,
    pub complete: bool,
    pub case_insensitive: bool,
    pub adopted: Vec<AdoptedFile>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct AdoptedFile {
    pub path: String,
    pub id: String,
    pub before: B3,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct LocalEntry {
    pub size: u64,
    pub blake3: Option<B3>,
    pub ident: IdentOf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Expect {
    Absent,
    Is(B3),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ApplyBatch {
    pub first_sync_prior: std::collections::BTreeMap<String, String>,
    pub checkpoint: bool,
    pub ops: Vec<ApplyOp>,
    pub opaque: Opaque,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyOrigin {
    LocalPreserved,
    OtherPreserved,
    OtherClash,
    FirstSyncLocal,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum ApplyOp {
    Copy {
        original: String,
        bytes: Body,
        secs: u64,
        origin: CopyOrigin,
    },
    Rename {
        from: String,
        to: String,
        expect: B3,
    },
    Remove {
        path: String,
        expect: B3,
        proof: TombProof,
    },
    Write {
        path: String,
        bytes: Body,
        expect: Expect,
    },
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct TombProof {
    key: Key,
}

impl TombProof {
    #[allow(dead_code)]
    pub(crate) fn new(key: &Key) -> Self {
        Self { key: key.clone() }
    }

    #[cfg(feature = "tomb-proof-for-tests")]
    pub fn for_tests(key: &Key) -> Self {
        Self { key: key.clone() }
    }

    pub(crate) fn key(&self) -> &Key {
        &self.key
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Outcome {
    Done(Option<B3>),
    Stale(Option<B3>),
    Failed(LocalFail),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalFail {
    Locked,
    TargetOccupied,
    Protection,
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ReadFile {
    pub path: String,
    pub bytes: Option<Body>,
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum LocalReply {
    Scanned(LocalView),
    Read(Vec<ReadFile>),
    FirstSyncStaged(bool),
    FirstSyncCleaned(Vec<bool>),
    Applied(Vec<Outcome>),
    HistoryRead(Option<Vec<u8>>),
    HistorySaved(bool),
    HistorySwept(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalError {
    CheckpointFailed,
}

impl std::fmt::Display for LocalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CheckpointFailed => write!(f, "the checkpoint failed"),
        }
    }
}

impl std::error::Error for LocalError {}

pub trait Local {
    #[cfg(feature = "tomb-proof-for-tests")]
    fn observe_apply(
        &mut self,
        _ops: &[ApplyOp],
        _owners: &[crate::plan::types::OpOwners],
        _paired_removes: std::collections::BTreeSet<(String, String)>,
    ) {
    }

    fn exec(&mut self, op: &LocalOp) -> Result<LocalReply, LocalError>;
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum LocalEvent {
    Changed { path: String, by: Origin },
    HookDead,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Hint {
    SceneSwitch(String),
    Hidden,
    Close,
    Open,
    Retry,
}
