use super::*;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Binding {
    pub remote_project_id: Option<String>,
    pub first_sync: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    ConditionsIgnored,
    NoPartSize,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConditionsIgnored => write!(f, "the storage ignores conditions"),
            Self::NoPartSize => write!(f, "the storage names no part size"),
        }
    }
}

impl std::error::Error for Refused {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersistFailed(pub std::io::ErrorKind);

impl std::fmt::Display for PersistFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the persist failed")
    }
}

impl std::error::Error for PersistFailed {}

pub type PersistFn<'a> = dyn FnMut(&[u8], u64) -> Result<(), PersistFailed> + 'a;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum AskId {
    RemoteMissing(Key),
    OlderCopy(Key),
    BulkDelete,
    FirstSync,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Choice {
    Reupload,
    UploadOlder,
    Dismiss,
    KeepThem,
    DeleteThem,
    KeepBoth,
    UseSynced,
    UseThis,
}

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Event {
    Local(LocalEvent),
    Hint(Hint),
    RemoteMoved,
    Answer(AskId, Choice),
    AppUpdated { version: String },
    ObjectMaxChanged { max: Option<u64> },
    Account(AccountView),
    Meta(MetaView),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Step {
    Io(Io),
    Persist { state: Vec<u8>, floor: u64 },
    Ask(Ask),
    Wait(Option<Millis>),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Io {
    Local(LocalOp),
    Remote(RemoteOp),
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Done {
    Local(Result<LocalReply, crate::local::LocalError>),
    Remote(Result<Reply, Fault>),
    Persisted(Result<(), PersistFailed>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundKind {
    StaleVersion,
    OldCopy,
    Fetch412,
    KeyMissedFetch,
    FileStaleRescan,
    LostWriteResend,
    PushFailedRetry,
    ApplyFailedRetry,
    SealFailed,
    FailedApply,
    EdgePaused,
    WritesParked413,
    ReadsParkedUpdate,
    RelistPause,
    HistoryEvidenceCapacity,
}

impl RoundKind {
    #[must_use]
    pub fn home(&self) -> plan::Home {
        match self {
            Self::StaleVersion
            | Self::OldCopy
            | Self::Fetch412
            | Self::KeyMissedFetch
            | Self::FileStaleRescan
            | Self::LostWriteResend
            | Self::PushFailedRetry
            | Self::ApplyFailedRetry
            | Self::SealFailed => plan::Home::LogOnly,
            Self::FailedApply | Self::WritesParked413 | Self::HistoryEvidenceCapacity => {
                plan::Home::Row
            }
            Self::EdgePaused => plan::Home::Pill,
            Self::ReadsParkedUpdate => plan::Home::RowAndPill,
            Self::RelistPause => plan::Home::PillAndScreen,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundNotice {
    pub kind: RoundKind,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum RoundStage {
    Fetch,
    Local,
    Execute,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryHold {
    LiveEvidence,
    Head,
    NeedsUpdate,
    Capacity,
    Inventory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryWait {
    NeedsUpdate,
    Damaged,
    Capacity,
    Reading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStop {
    ClockExhausted,
}
