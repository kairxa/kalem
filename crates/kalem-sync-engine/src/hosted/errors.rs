use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopKind {
    Unauthorized,
    ClientTooOld,
    ReadOnly,
    Held,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetScope {
    Writes,
    Reads,
    Download,
    File,
    Large,
}

impl BudgetScope {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Writes => "writes",
            Self::Reads | Self::Download => "reads",
            Self::File => "file",
            Self::Large => "large",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotaKind {
    Storage,
    Objects,
    Vaults,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryReserveResource {
    Bytes,
    Objects,
    Writes,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum HostedError {
    StaleEpoch,
    StaleTip,
    StaleParent,
    ThinningBusy {
        retry_after: Option<u64>,
    },
    HistoryReserve {
        resource: HistoryReserveResource,
        until: Option<Millis>,
        retry_after: Option<u64>,
    },
    NotFound,
    CursorExpired,
    Busy {
        retry_after: Option<u64>,
    },
    NoResend {
        status: u16,
        max: Option<u64>,
    },
    HashMismatch,
    Budget {
        scope: BudgetScope,
        until: Option<Millis>,
        key: Option<Key>,
        retry_after: Option<u64>,
    },
    Stop(StopKind),
    Quota(QuotaKind),
    UploadExpired,
    Edge {
        status: u16,
        retry_after: Option<u64>,
    },
    Refused(u16),
    Unusable(u16),
    Precondition {
        current: Current,
    },
    Flow {
        status: u16,
        code: String,
        body: Vec<u8>,
    },
    NoJsonBody {
        status: u16,
    },
}

impl HostedError {
    #[must_use]
    pub fn for_objects(self) -> Self {
        match self {
            Self::Flow { status, .. } => Self::Refused(status),
            other => other,
        }
    }
}

#[must_use]
pub fn is_success(status: u16) -> bool {
    matches!(status, 200 | 201 | 202 | 204 | 206 | 304)
}

pub(super) fn parse_current(
    map: &BTreeMap<String, Box<RawValue>>,
    decode: impl FnOnce(&BTreeMap<String, Box<RawValue>>) -> Option<Listed>,
) -> Current {
    match strict::raw(map, "current") {
        None => Current::Unknown,
        Some("null") => Current::Known(None),
        Some(_) => {
            let known = strict::object_field(map, "current")
                .and_then(|object| decode(&object))
                .map(Some);
            known.map_or(Current::Unknown, Current::Known)
        }
    }
}

fn budget_details(
    map: &BTreeMap<String, Box<RawValue>>,
) -> Option<(BudgetScope, Millis, Option<Key>)> {
    let scope = match strict::string(map, "scope").as_deref() {
        Some("writes") => BudgetScope::Writes,
        Some("reads") => BudgetScope::Reads,
        Some("file") => BudgetScope::File,
        Some("large") => BudgetScope::Large,
        _ => return None,
    };
    let until = Millis::from_u64(strict::integer(map, "until")?);
    let key = if scope == BudgetScope::File {
        Some(Key::parse_remote(&strict::string(map, "key")?)?)
    } else {
        None
    };
    Some((scope, until, key))
}

fn map_code(
    status: u16,
    code: &str,
    map: &BTreeMap<String, Box<RawValue>>,
    res: &Response,
    current: impl FnOnce(&BTreeMap<String, Box<RawValue>>) -> Current,
) -> HostedError {
    let flow = || HostedError::Flow {
        status,
        code: code.to_owned(),
        body: res.body().to_vec(),
    };
    match (status, code) {
        (400, "invalid") => HostedError::NoResend { status, max: None },
        (400, "hash_mismatch") => HostedError::HashMismatch,
        (400, "login_invalid" | "kdf_too_weak") => flow(),
        (400, _) => HostedError::NoResend { status, max: None },
        (401, "unauthorized") => HostedError::Stop(StopKind::Unauthorized),
        (401, "bad_credentials" | "ticket") => flow(),
        (401, _) => HostedError::Stop(StopKind::Unauthorized),
        (402, _) => HostedError::Stop(StopKind::ReadOnly),
        (403, "held") => HostedError::Stop(StopKind::Held),
        (403, "turnstile" | "challenge" | "closing") => flow(),
        (403, "protected_key") => HostedError::Refused(status),
        (403, _) => HostedError::Stop(StopKind::Held),
        (404, "not_found") => HostedError::NotFound,
        (404, "upload_expired") => HostedError::UploadExpired,
        (404, "code_unknown" | "no_customer") => flow(),
        (404, _) => HostedError::Refused(status),
        (405, _) | (500, _) => HostedError::Refused(status),
        (
            409,
            "login_taken" | "device_limit" | "code_used" | "not_applicable" | "project_claimed",
        ) => flow(),
        (409, "stale_epoch") => HostedError::StaleEpoch,
        (409, "stale_tip") => HostedError::StaleTip,
        (409, "stale_parent") => HostedError::StaleParent,
        (409, _) => HostedError::Refused(status),
        (410, _) => HostedError::CursorExpired,
        (411, _) | (416, _) | (428, _) => HostedError::NoResend { status, max: None },
        (412, _) => HostedError::Precondition {
            current: current(map),
        },
        (413, _) => HostedError::NoResend {
            status,
            max: strict::integer(map, "max").filter(|max| *max > 0),
        },
        (426, _) => HostedError::Stop(StopKind::ClientTooOld),
        (429, "rate") => HostedError::Busy {
            retry_after: retry_after(res),
        },
        (429, "download_budget") => HostedError::Budget {
            scope: BudgetScope::Download,
            until: strict::integer(map, "until").map(Millis::from_u64),
            key: None,
            retry_after: retry_after(res),
        },
        (429, "budget") => match budget_details(map) {
            Some((scope, until, key)) => HostedError::Budget {
                scope,
                until: Some(until),
                key,
                retry_after: retry_after(res),
            },
            None => HostedError::Refused(status),
        },
        (429, "history_reserve") => {
            let resource = match strict::string(map, "resource").as_deref() {
                Some("bytes") => HistoryReserveResource::Bytes,
                Some("objects") => HistoryReserveResource::Objects,
                Some("writes") => HistoryReserveResource::Writes,
                _ => return HostedError::Refused(status),
            };
            HostedError::HistoryReserve {
                resource,
                until: strict::integer(map, "until").map(Millis::from_u64),
                retry_after: retry_after(res),
            }
        }
        (429, _) => HostedError::Busy {
            retry_after: retry_after(res),
        },
        (503, "thinning_busy") => HostedError::ThinningBusy {
            retry_after: retry_after(res),
        },
        (503, _) => HostedError::Busy {
            retry_after: retry_after(res),
        },
        (507, "quota_storage") => HostedError::Quota(QuotaKind::Storage),
        (507, "quota_objects") => HostedError::Quota(QuotaKind::Objects),
        (507, "quota_vaults") => HostedError::Quota(QuotaKind::Vaults),
        (507, _) => HostedError::Quota(QuotaKind::Storage),
        _ => HostedError::Refused(status),
    }
}

#[must_use]
pub fn map_error(res: &Response) -> HostedError {
    map_error_with_current(res, |map| parse_current(map, object_info))
}

pub(super) fn map_error_with_current(
    res: &Response,
    current: impl FnOnce(&BTreeMap<String, Box<RawValue>>) -> Current,
) -> HostedError {
    let status = res.status();
    let bodyless = || {
        if matches!(status, 403 | 429 | 503) {
            HostedError::Edge {
                status,
                retry_after: retry_after(res),
            }
        } else {
            HostedError::NoJsonBody { status }
        }
    };
    let Some(map) = strict::object(res.body()) else {
        return bodyless();
    };
    let Some(code) = strict::string(&map, "error") else {
        return bodyless();
    };
    map_code(status, &code, &map, res, current)
}

impl fmt::Display for HostedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StaleEpoch => write!(f, "the vault epoch changed"),
            Self::StaleTip => write!(f, "the History tip changed"),
            Self::StaleParent => write!(f, "the History parent changed"),
            Self::ThinningBusy { .. } => write!(f, "the vault is thinning History"),
            Self::HistoryReserve { .. } => write!(f, "foreground capacity is reserved"),
            Self::NotFound => write!(f, "the key holds nothing"),
            Self::CursorExpired => write!(f, "the cursor expired"),
            Self::Busy { retry_after } => match retry_after {
                Some(wait) => write!(f, "the service is busy, retry after {wait}s"),
                None => write!(f, "the service is busy"),
            },
            Self::NoResend { status, max } => match max {
                Some(max) => write!(
                    f,
                    "the request is never sent again (status {status}, max {max})"
                ),
                None => write!(f, "the request is never sent again (status {status})"),
            },
            Self::HashMismatch => write!(f, "the bytes differ from their hash"),
            Self::Budget { scope, .. } => {
                write!(f, "the {} budget paused its scope", scope.as_str())
            }
            Self::Stop(kind) => match kind {
                StopKind::Unauthorized => write!(f, "the token is refused: sign in again"),
                StopKind::ClientTooOld => write!(f, "the app is too old: update Kalem"),
                StopKind::ReadOnly => write!(f, "the account is read-only"),
                StopKind::Held => write!(f, "the account is held"),
            },
            Self::Quota(kind) => match kind {
                QuotaKind::Storage => write!(f, "the storage quota is full"),
                QuotaKind::Objects => write!(f, "the object quota is full"),
                QuotaKind::Vaults => write!(f, "the vault quota is full"),
            },
            Self::UploadExpired => write!(f, "the upload expired"),
            Self::Edge { status, .. } => write!(f, "an edge answer paused sync (status {status})"),
            Self::Refused(status) => write!(f, "the service refused the request (status {status})"),
            Self::Unusable(status) => {
                write!(f, "the write's receipt was unusable (status {status})")
            }
            Self::Precondition { .. } => write!(f, "a newer version won the write"),
            Self::Flow { status, .. } => write!(f, "an account-flow answer (status {status})"),
            Self::NoJsonBody { status } => {
                write!(f, "an error answer carried no JSON body (status {status})")
            }
        }
    }
}

// adr:sync-runtime-quirks
