use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpCounts {
    pub puts: usize,
    pub gets: usize,
    pub lists: usize,
    pub uploads: usize,
    pub ranges: usize,
    pub scans: usize,
    pub persists: usize,
    pub first_sync_staged: usize,
    pub first_sync_protection_refused: usize,
}

#[derive(Clone)]
pub struct PutSeen {
    pub op: usize,
    pub at: u64,
    pub dev: usize,
    pub key: Key,
    pub sealed_len: usize,
    pub sealed_hash: B3,
    pub opened: PutOpened,
    pub markers: BTreeSet<Marker>,
    pub stored: bool,
    pub lost: bool,
    pub sighted: BTreeSet<String>,
    pub history_witness: Option<(u64, String)>,
}

#[derive(Clone)]
pub enum PutOpened {
    File {
        path: String,
        stamp: Stamp,
        base: Option<Stamp>,
        blake3: B3,
        ident: Option<Ident>,
        id_line: Option<String>,
        blob: Option<String>,
    },
    Tomb {
        path: String,
        stamp: Stamp,
        base: Option<Stamp>,
        ident: Option<Ident>,
    },
    Blob {
        size: u64,
    },
    Unopenable,
}

#[derive(Clone)]
pub struct BatchSeen {
    pub op: usize,
    pub dev: usize,
    pub at: u64,
    pub copies: Vec<(String, BTreeSet<Marker>)>,
    pub renames: Vec<(String, String)>,
    pub failed_renames: Vec<(String, String, String)>,
    pub removes: Vec<(String, BTreeSet<Marker>, Option<String>, String)>,
    pub paired_removes: BTreeSet<(String, String)>,
    pub writes: Vec<(String, B3, Option<String>)>,
    pub order: Vec<char>,
    pub entries: BTreeMap<String, (String, u64, String)>,
    pub keys_at: BTreeMap<String, BTreeSet<String>>,
    pub stamps: BTreeMap<String, (u64, String)>,
    pub sources: BTreeMap<String, (B3, Option<String>)>,
    pub stales: usize,
    pub copied: Vec<B3>,
    pub dropped: Vec<(String, B3, BTreeSet<Marker>, Option<String>)>,
    pub eol_forms: BTreeMap<B3, [B3; 2]>,
    pub id_swaps: Vec<(String, String, String)>,
}

#[derive(Clone)]
pub struct RequestSeen {
    pub op: usize,
    pub dev: usize,
    pub at: u64,
    pub lane: Lane,
    pub listing: bool,
    pub lost: bool,
    pub key: Option<String>,
}

#[derive(Clone)]
pub struct RefusalSeen {
    pub op: usize,
    pub dev: usize,
    pub lane: Lane,
    pub key: Option<String>,
    pub status: u16,
    pub max: Option<u64>,
}

#[derive(Clone)]
pub struct AdoptionSeen {
    pub op: usize,
    pub dev: usize,
    pub path: String,
    pub before: B3,
}

#[derive(Clone)]
pub struct ScanSeen {
    pub op: usize,
    pub dev: usize,
    pub at: u64,
    pub files: BTreeSet<String>,
    pub complete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum DropCause {
    Delete,
    DeleteThem,
    UseSynced,
    UseThis,
    ExtStrip,
    ExtBreak,
}

#[derive(Clone)]
pub struct ExemptDrop {
    pub op: usize,
    pub dev: usize,
    pub markers: BTreeSet<Marker>,
    pub cause: DropCause,
}

#[derive(Clone)]
pub struct WriterAct {
    pub op: usize,
    pub dev: usize,
    pub path: String,
    pub from: Option<String>,
    pub key: Option<String>,
    pub ident: Option<String>,
    pub broke: bool,
    pub added: BTreeSet<Marker>,
    pub kalem: bool,
    pub deleted: bool,
    pub renamed: bool,
    pub created: bool,
    pub folder: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DeferralSeen {
    pub op: usize,
    pub dev: usize,
    pub vanish: String,
    pub unknown: String,
}

#[derive(Clone)]
pub struct CrashSeen {
    pub op: usize,
    pub dev: usize,
    pub lost_state: bool,
}

#[derive(Clone)]
pub struct AnswerSeen {
    pub op: usize,
    pub dev: usize,
    pub ask: AskKind,
    pub choice: Choice,
    pub keys: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct RestoreSeen {
    pub op: usize,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum AskKind {
    Bulk,
    FirstSync,
    Missing,
    OlderCopy,
}
