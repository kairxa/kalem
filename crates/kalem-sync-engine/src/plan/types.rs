use std::collections::{BTreeMap, BTreeSet};

#[cfg(any(test, feature = "sim", feature = "tomb-proof-for-tests"))]
use crate::local::ApplyOp;
use crate::local::{ApplyBatch, Opaque};
use crate::meta::{FileMeta, TombMeta};
use crate::model::{B3, Ident, Key, Millis, Stamp, Version};
use crate::remote::Cond;
use crate::sched::SchedOrigin;
use crate::state::{Applying, Entry, Pending};

pub struct Config {
    pub rule: u64,
    pub app_version: String,
    pub scope: fn(&str) -> bool,
    pub id_line: fn(&str, &[u8]) -> Option<Ident>,
    pub blob_threshold: u64,
    pub object_max: Option<u64>,
}

impl Config {
    #[must_use]
    pub fn new(
        rule: u64,
        app_version: String,
        scope: fn(&str) -> bool,
        id_line: fn(&str, &[u8]) -> Option<Ident>,
        blob_threshold: u64,
        object_max: Option<u64>,
    ) -> Self {
        Self {
            rule,
            app_version,
            scope,
            id_line,
            blob_threshold,
            object_max,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum RemoteObject {
    Same {
        version: Version,
    },
    File {
        version: Version,
        meta: FileMeta,
        content: Vec<u8>,
    },
    Tomb {
        version: Version,
        meta: TombMeta,
    },
    NeedsUpdate {
        version: Version,
    },
    Unknown {
        expected: Version,
    },
    Unopenable {
        version: Version,
    },
}

impl RemoteObject {
    #[must_use]
    pub fn version(&self) -> &Version {
        match self {
            Self::Unknown { expected } => expected,
            Self::Same { version }
            | Self::File { version, .. }
            | Self::Tomb { version, .. }
            | Self::NeedsUpdate { version }
            | Self::Unopenable { version } => version,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct RemoteView {
    pub objects: BTreeMap<Key, RemoteObject>,
    pub complete: bool,
}

impl RemoteView {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            objects: BTreeMap::new(),
            complete: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct LayoutObject {
    pub path: String,
    pub ident: Option<Ident>,
    pub children: Vec<Ident>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Placed {
    pub path: String,
    pub kind: PlaceKind,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub enum PlaceKind {
    Keep,
    Move,
    Merge,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushReason {
    Edit,
    Create,
    Delete,
    Reupload,
    KeepThem,
    Clash,
    Doubt,
    Repair,
    Place,
    Merge,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Push {
    pub key: Key,
    pub reason: PushReason,
    pub cond: Cond,
    pub path: String,
    pub blake3: Option<B3>,
    pub size: Option<u64>,
    pub ident: Option<Ident>,
    pub base: Option<Stamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Repeating,
    Unopenable,
    NeedsUpdate,
    Shadowed,
    UnsafeName,
    Unparseable,
    Unplaced,
    Deferred,
    Frozen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstSyncAnswer {
    KeepBoth,
    UseSynced,
    UseThis,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Ask {
    RemoteMissing { key: Key },
    OlderCopy { key: Key, present: bool },
    BulkDelete { n: u64 },
    FirstSync { n: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub enum Home {
    LogOnly,
    Row,
    Toast,
    Sheet,
    Pill,
    RowAndPill,
    PillAndScreen,
    FirstSyncLine,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum KeyKind {
    FirstSyncProtection,
    HeldRewrite,
    HeldRewriteOwn,
    BrokenLocal,
    Unparseable,
    RepairedFromVault,
    UnsafeName,
    CaseTwins,
    FolderMerge,
    RenamedToFree,
    CaseFolder,
    HeldNormaliser,
    LockedPath,
    UnreadableFile,
    FrozenBehindHeld,
    OccupiedTarget,
    ClaimWaitsHeld,
    MergeWaitsHeld,
    RenameWaitsHeld,
    Unplaced,
    Deferred,
    Shadowed,
    Unopenable,
    BlobParked,
    ParkedSendsNothing,
    DifferentBook,
    RemoteLostObject,
    KeptFileWaitsBytes,
    StashToKept,
    EditBeatDelete,
    KeptOverDelete,
    KeptOursCopy,
    KeptSynced,
    KeptOldId,
    ClaimWaitsLayout,
    RenameWaitsKey,
    MergeWaitsBytes,
    MergeWaitsParked,
    DeleteWaitsBehind,
    ContradictedWaitsFetch,
    StashHome,
    PlacedAfterGrace,
    IdentJoined,
    UploadedAgain,
    FirstSyncInfo,
    OldCopy,
    FailedApply,
    NeedsUpdate,
    HistoryWait,
    OlderCopy,
}

impl KeyKind {
    #[must_use]
    pub fn home(&self) -> Home {
        match self {
            Self::HeldRewrite
            | Self::HeldRewriteOwn
            | Self::BrokenLocal
            | Self::Unparseable
            | Self::UnsafeName
            | Self::CaseTwins
            | Self::FolderMerge
            | Self::RenamedToFree
            | Self::CaseFolder
            | Self::HeldNormaliser
            | Self::LockedPath
            | Self::UnreadableFile
            | Self::FrozenBehindHeld
            | Self::OccupiedTarget
            | Self::ClaimWaitsHeld
            | Self::MergeWaitsHeld
            | Self::RenameWaitsHeld
            | Self::Unplaced
            | Self::Deferred
            | Self::Shadowed
            | Self::Unopenable
            | Self::BlobParked
            | Self::StashToKept
            | Self::FirstSyncProtection
            | Self::FailedApply
            | Self::NeedsUpdate
            | Self::HistoryWait
            | Self::OlderCopy => Home::Row,
            Self::OldCopy
            | Self::ParkedSendsNothing
            | Self::EditBeatDelete
            | Self::KeptOverDelete
            | Self::KeptOursCopy
            | Self::KeptSynced
            | Self::KeptOldId
            | Self::ClaimWaitsLayout
            | Self::RenameWaitsKey
            | Self::MergeWaitsBytes
            | Self::MergeWaitsParked
            | Self::DeleteWaitsBehind
            | Self::ContradictedWaitsFetch
            | Self::StashHome
            | Self::PlacedAfterGrace
            | Self::IdentJoined
            | Self::UploadedAgain => Home::LogOnly,
            Self::RepairedFromVault => Home::Toast,
            Self::DifferentBook | Self::RemoteLostObject | Self::KeptFileWaitsBytes => Home::Sheet,
            Self::FirstSyncInfo => Home::FirstSyncLine,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Notice {
    pub key: Option<Key>,
    pub kind: KeyKind,
    pub text: String,
}

impl Notice {
    #[must_use]
    pub fn new(key: Option<Key>, kind: KeyKind, text: String) -> Self {
        Self { key, kind, text }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Resend {
    pub stamp: Stamp,
    pub blake3: Option<B3>,
    pub sha256: [u8; 32],
    pub size: u64,
    pub parts: u32,
}

impl Resend {
    pub(crate) fn matches_descriptor(&self, hash: Option<[u8; 32]>, size: u64, parts: u32) -> bool {
        hash == Some(self.sha256) && size == self.size && parts == self.parts
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PlanCtx {
    pub now: Millis,
    pub collisions: BTreeMap<String, Millis>,
    pub scan_index: u64,
    pub unknown_seen: BTreeMap<String, u64>,
    pub vanish_seen: BTreeMap<Key, u64>,
    pub vanish_bare: BTreeSet<Key>,
    pub vacated_entries: BTreeMap<Key, String>,
    pub eol_forms: BTreeMap<B3, [B3; 2]>,
    pub vanish_candidates: BTreeSet<Key>,
    pub repeating: BTreeSet<String>,
    pub resend: Option<Resend>,
    pub replanned_412: BTreeSet<Key>,
    pub remote_project_id: Option<String>,
    pub first_sync: bool,
    pub secs: u64,
    pub doubts: BTreeMap<Key, Millis>,
    pub stale_doubts: BTreeSet<Key>,
    pub missing_seen: BTreeMap<Key, Millis>,
    pub opaque_seen: BTreeSet<String>,
    pub bulk_approved: BTreeSet<Key>,
    pub bulk_keep: BTreeSet<Key>,
    pub first_answer: Option<FirstSyncAnswer>,
    pub first_sync_settled: BTreeSet<Key>,
    pub missing_reupload: BTreeSet<Key>,
    pub older_consent: BTreeSet<Key>,
    pub rollback_reread_confirmed: BTreeSet<Key>,
    pub origins: BTreeMap<String, SchedOrigin>,
    pub apply_failed_cooldown: BTreeSet<String>,
    pub blocked_sources: BTreeSet<String>,
    pub require_base: bool,
}

impl Default for PlanCtx {
    fn default() -> Self {
        Self {
            now: Millis::from_u64(0),
            collisions: BTreeMap::new(),
            scan_index: 0,
            unknown_seen: BTreeMap::new(),
            vanish_seen: BTreeMap::new(),
            vanish_bare: BTreeSet::new(),
            vacated_entries: BTreeMap::new(),
            eol_forms: BTreeMap::new(),
            vanish_candidates: BTreeSet::new(),
            repeating: BTreeSet::new(),
            resend: None,
            replanned_412: BTreeSet::new(),
            remote_project_id: None,
            first_sync: false,
            secs: 0,
            doubts: BTreeMap::new(),
            stale_doubts: BTreeSet::new(),
            missing_seen: BTreeMap::new(),
            opaque_seen: BTreeSet::new(),
            bulk_approved: BTreeSet::new(),
            bulk_keep: BTreeSet::new(),
            first_answer: None,
            first_sync_settled: BTreeSet::new(),
            missing_reupload: BTreeSet::new(),
            older_consent: BTreeSet::new(),
            rollback_reread_confirmed: BTreeSet::new(),
            origins: BTreeMap::new(),
            apply_failed_cooldown: BTreeSet::new(),
            blocked_sources: BTreeSet::new(),
            require_base: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct OpKeys {
    pub planner: Key,
    pub owner: Key,
    pub displaced: Option<Key>,
}

impl OpKeys {
    pub(crate) fn single(key: &Key) -> Self {
        Self {
            planner: key.clone(),
            owner: key.clone(),
            displaced: None,
        }
    }

    pub(crate) fn affected(&self) -> impl Iterator<Item = &Key> {
        std::iter::once(&self.owner).chain(self.displaced.as_ref())
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum OpOwners {
    File(OpKeys),
    Copy(BTreeSet<Key>),
}

impl OpOwners {
    pub(crate) fn affected(&self) -> impl Iterator<Item = &Key> {
        let (file, copy) = match self {
            Self::File(keys) => (Some(keys), None),
            Self::Copy(keys) => (None, Some(keys)),
        };
        file.into_iter()
            .flat_map(OpKeys::affected)
            .chain(copy.into_iter().flatten())
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Plan {
    pub apply: ApplyBatch,
    pub owners: Vec<OpOwners>,
    pub linked: BTreeSet<Key>,
    pub applying: Vec<(Key, Applying)>,
    pub push: Vec<Push>,
    pub adopt: Vec<(Key, Entry)>,
    pub pending: Vec<(Key, Pending)>,
    pub hold: Vec<(Key, Hold)>,
    pub ask: Option<Ask>,
    pub pause: Option<crate::state::Pause>,
    pub notices: Vec<Notice>,
    pub opaque_after: Opaque,
    pub first_sync_paths: Vec<String>,
    pub first_sync_set: Option<BTreeSet<crate::state::FirstSyncRow>>,
}

impl Plan {
    #[cfg(any(test, feature = "sim", feature = "tomb-proof-for-tests"))]
    pub(crate) fn copied_pair_removes(&self) -> BTreeSet<(String, String)> {
        let Some(rows) = &self.first_sync_set else {
            return BTreeSet::new();
        };
        let mut copied = BTreeSet::new();
        let mut paired = BTreeSet::new();
        for (op, owners) in self.apply.ops.iter().zip(&self.owners) {
            match (op, owners) {
                (
                    ApplyOp::Copy {
                        original, bytes, ..
                    },
                    _,
                ) => {
                    copied.insert((original.as_str(), B3::of(bytes.bytes())));
                }
                (
                    ApplyOp::Remove {
                        path,
                        expect,
                        proof,
                    },
                    OpOwners::File(keys),
                ) if proof.key() == &keys.owner && copied.contains(&(path.as_str(), *expect)) => {
                    let expected = expect.to_b64url();
                    if let Some(displaced) = &keys.displaced
                        && rows.iter().any(|row| {
                            row.tomb
                                && row.local_path == *path
                                && row.local_key == displaced.as_str()
                                && row.remote_key == keys.owner.as_str()
                                && row.local_hash.as_deref() == Some(expected.as_str())
                        })
                    {
                        paired.insert((path.clone(), proof.key().as_str().to_owned()));
                    }
                }
                _ => {}
            }
        }
        paired
    }

    #[must_use]
    pub fn empty(opaque: Opaque) -> Self {
        Self {
            apply: ApplyBatch {
                first_sync_prior: Default::default(),
                checkpoint: false,
                ops: Vec::new(),
                opaque: opaque.clone(),
            },
            owners: Vec::new(),
            linked: BTreeSet::new(),
            applying: Vec::new(),
            push: Vec::new(),
            adopt: Vec::new(),
            pending: Vec::new(),
            hold: Vec::new(),
            ask: None,
            pause: None,
            notices: Vec::new(),
            opaque_after: opaque,
            first_sync_paths: Vec::new(),
            first_sync_set: None,
        }
    }
}
