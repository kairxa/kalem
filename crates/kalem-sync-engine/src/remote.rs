pub mod mem;

use zeroize::Zeroizing;

use crate::crypto::Sealed;
use crate::hist::HistoryKey;
use crate::hosted::{BudgetScope, HistoryReserveResource, QuotaKind, StopKind};
use crate::model::{Cursor, Key, ProofEpoch, Version};

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Cond {
    IfMatch(Version),
    IfNoneMatchAny,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Body {
    Inline(Zeroizing<Vec<u8>>),
}

impl Body {
    #[must_use]
    pub fn inline(bytes: Vec<u8>) -> Self {
        Self::Inline(Zeroizing::new(bytes))
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Inline(bytes) => bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    All,
    F,
    B,
}

impl Prefix {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::All => "",
            Self::F => "f/",
            Self::B => "b/",
        }
    }

    #[must_use]
    pub fn matches(&self, key: &Key) -> bool {
        key.as_str().starts_with(self.as_str())
    }
}

pub type HistoryRef = (HistoryKey, Version);

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum RemoteOp {
    List {
        prefix: Prefix,
        after: Option<Key>,
    },
    Changes {
        since: Option<Cursor>,
        prefix: Prefix,
    },
    Get {
        key: Key,
    },
    Put {
        epoch: Option<ProofEpoch>,
        key: Key,
        cond: Cond,
        body: Sealed,
    },
    HistoryAppend {
        epoch: Option<ProofEpoch>,
        key: HistoryKey,
        tip: Option<HistoryRef>,
        parent: Option<HistoryRef>,
        body: Sealed,
    },
    HistoryBlobCreate {
        epoch: Option<ProofEpoch>,
        key: Key,
        body: Sealed,
    },
    UploadCreate {
        epoch: Option<ProofEpoch>,
        key: Key,
        cond: Cond,
        size: u64,
        parts: u32,
        hash: [u8; 32],
    },
    UploadPart {
        epoch: Option<ProofEpoch>,
        upload: String,
        n: u32,
        body: Body,
        hash: [u8; 32],
    },
    UploadComplete {
        epoch: Option<ProofEpoch>,
        upload: String,
    },
    UploadAbort {
        upload: String,
    },
    GetRange {
        key: Key,
        start: u64,
        end: u64,
    },
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Listed {
    pub key: Key,
    pub version: Version,
    pub size: u64,
    pub hash: Option<[u8; 32]>,
    pub parts: u32,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct WriteReceipt {
    pub key: Key,
    pub hash: [u8; 32],
    pub size: u64,
    pub parts: u32,
}

impl WriteReceipt {
    #[must_use]
    pub fn of(listed: &Listed) -> Option<Self> {
        Some(Self {
            key: listed.key.clone(),
            hash: listed.hash?,
            size: listed.size,
            parts: listed.parts,
        })
    }

    #[must_use]
    pub fn states(&self, key: &Key, sent: ([u8; 32], u64, u32)) -> bool {
        &self.key == key && (self.hash, self.size, self.parts) == sent
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Current {
    Known(Option<Listed>),
    Unknown,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Change {
    Now(Listed),
    Gone(Key),
}

impl RemoteOp {
    #[must_use]
    pub fn write_epoch(&self) -> Option<&ProofEpoch> {
        match self {
            Self::Put { epoch, .. }
            | Self::HistoryAppend { epoch, .. }
            | Self::HistoryBlobCreate { epoch, .. }
            | Self::UploadCreate { epoch, .. }
            | Self::UploadPart { epoch, .. }
            | Self::UploadComplete { epoch, .. } => epoch.as_ref(),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_fenced_write(&self) -> bool {
        matches!(
            self,
            Self::Put { .. }
                | Self::HistoryAppend { .. }
                | Self::HistoryBlobCreate { .. }
                | Self::UploadCreate { .. }
                | Self::UploadPart { .. }
                | Self::UploadComplete { .. }
        )
    }

    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn sim_request_key(&self) -> Option<String> {
        match self {
            Self::Get { key }
            | Self::Put { key, .. }
            | Self::HistoryBlobCreate { key, .. }
            | Self::UploadCreate { key, .. }
            | Self::GetRange { key, .. } => Some(key.as_str().to_owned()),
            Self::HistoryAppend { key, .. } => Some(key.wire_key()),
            Self::List { .. }
            | Self::Changes { .. }
            | Self::UploadPart { .. }
            | Self::UploadComplete { .. }
            | Self::UploadAbort { .. } => None,
        }
    }

    #[must_use]
    pub fn lane(&self) -> crate::model::Lane {
        match self {
            Self::Put { .. }
            | Self::HistoryAppend { .. }
            | Self::HistoryBlobCreate { .. }
            | Self::UploadCreate { .. }
            | Self::UploadPart { .. }
            | Self::UploadComplete { .. }
            | Self::UploadAbort { .. } => crate::model::Lane::Writes,
            Self::List { .. } | Self::Changes { .. } | Self::Get { .. } | Self::GetRange { .. } => {
                crate::model::Lane::Reads
            }
        }
    }
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Reply {
    Listed {
        items: Vec<Listed>,
        next: Option<Key>,
        cursor: Option<Cursor>,
    },
    Changes {
        items: Vec<Change>,
        cursor: Cursor,
        more: bool,
    },
    Object {
        version: Version,
        parts: u32,
        body: Body,
    },
    Stored {
        version: Option<Version>,
        receipt: Option<WriteReceipt>,
    },
    Precondition {
        current: Current,
    },
    UploadCreated {
        upload: String,
        part_size: u64,
    },
    PartStored {
        n: u32,
    },
    Range {
        version: Version,
        total: u64,
        parts: u32,
        hash: [u8; 32],
        body: Body,
    },
    Aborted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetWait {
    For(u64),
    Unusable,
}

impl BudgetWait {
    #[must_use]
    pub fn from_ms(ms: u64) -> Self {
        if ms == 0 {
            Self::Unusable
        } else {
            Self::For(ms)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    MissingWriteEpoch,
    StaleEpoch,
    StaleTip,
    StaleParent,
    ThinningBusy(u64),
    HistoryReserve {
        resource: HistoryReserveResource,
        wait: Option<u64>,
    },
    Lost,
    UnusableResponse,
    Cancelled,
    NotFound,
    CursorExpired,
    Busy {
        retry_after: Option<u64>,
    },
    NoResend {
        status: u16,
        max: Option<u64>,
    },
    Refused(u16),
    Budget {
        scope: BudgetScope,
        wait: BudgetWait,
    },
    Edge,
    Stop(StopKind),
    HashMismatch,
    Quota(QuotaKind),
    UploadExpired,
    BrowseTooLarge,
}

pub struct RemoteResult {
    pub account_stamp: Option<crate::gov::AccountStamp>,
    pub charged: u64,
    pub epoch: Option<ProofEpoch>,
    pub result: Result<Reply, Fault>,
    pub budget_key: Option<Key>,
}

impl RemoteResult {
    pub(crate) fn body_charge(result: &Result<Reply, Fault>) -> u64 {
        match result {
            Ok(Reply::Object { body, .. } | Reply::Range { body, .. }) => body.bytes().len() as u64,
            _ => 0,
        }
    }
}

impl From<Result<Reply, Fault>> for RemoteResult {
    fn from(result: Result<Reply, Fault>) -> Self {
        Self {
            account_stamp: None,
            charged: Self::body_charge(&result),
            epoch: None,
            result,
            budget_key: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conditions {
    Honoured,
    Ignored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub needs_write_epoch: bool,
    pub changes: bool,
    pub current_on_412: bool,
    pub hash_in_listing: bool,
    pub conditions: Conditions,
    pub single_put_max: u64,
    pub part_size: u64,
}

pub trait RemoteExec {
    fn caps(&self) -> Caps;

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault>;

    fn exec_proven(&mut self, op: &RemoteOp) -> RemoteResult {
        self.exec(op).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Lane;

    #[test]
    fn ops_take_their_lanes() {
        let key = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key");
        assert_eq!(
            RemoteOp::List {
                prefix: Prefix::F,
                after: None,
            }
            .lane(),
            Lane::Reads
        );
        assert_eq!(
            RemoteOp::Changes {
                since: None,
                prefix: Prefix::F,
            }
            .lane(),
            Lane::Reads
        );
        assert_eq!(RemoteOp::Get { key: key.clone() }.lane(), Lane::Reads);
        assert_eq!(
            RemoteOp::GetRange {
                key: key.clone(),
                start: 0,
                end: 99,
            }
            .lane(),
            Lane::Reads
        );
        for op in [
            RemoteOp::UploadCreate {
                epoch: None,
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                size: 200,
                parts: 2,
                hash: [0xabu8; 32],
            },
            RemoteOp::UploadPart {
                epoch: None,
                upload: "u1".to_owned(),
                n: 1,
                body: Body::inline(vec![7; 100]),
                hash: [0xabu8; 32],
            },
            RemoteOp::UploadComplete {
                epoch: None,
                upload: "u1".to_owned(),
            },
            RemoteOp::UploadAbort {
                upload: "u1".to_owned(),
            },
        ] {
            assert_eq!(op.lane(), Lane::Writes);
        }
    }

    #[test]
    fn history_append_is_a_fenced_write() {
        let epoch = ProofEpoch::parse("exact-epoch");
        let op = RemoteOp::HistoryAppend {
            epoch: epoch.clone(),
            key: crate::hist::HistoryKey::parse("h/abcdefgh/0000000000001").unwrap(),
            tip: None,
            parent: None,
            body: Sealed::seal(
                &[0; 32],
                &crate::crypto::envelope::Context::new("hist", "scope", "h/abcdefgh/0000000000001"),
                br#"{"v":2}"#,
                b"",
            )
            .unwrap(),
        };
        assert_eq!(op.lane(), Lane::Writes);
        assert!(op.is_fenced_write());
        assert_eq!(op.write_epoch(), epoch.as_ref());
    }
}
