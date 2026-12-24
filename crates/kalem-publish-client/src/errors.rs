use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishErrorCode {
    Invalid,
    InvalidTree,
    DisallowedHtml,
    DisallowedMime,
    HashMismatch,
    UnexpectedBlob,
    MissingBlobs,
    UndeclaredAsset,
    BlobKindMismatch,
    GatedNodeNoImages,
    GatedNodeHasImages,
    GatedPagesUnscanned,
    RollbackGatedPagesUnscanned,
    NodeSourceConflict,
    SlugTakenByOtherSource,
    RollbackCrossesSource,
    Unauthorized,
    InvalidAssertion,
    PaymentRequired,
    Held,
    TakenDown,
    BlockedContent,
    NotFound,
    Method,
    SlugTaken,
    StaleBase,
    Conflict,
    IdempotencyConflict,
    ConflictingAncestorGate,
    DomainAttached,
    DomainTaken,
    DomainInUse,
    DomainTombstoned,
    DomainDetachPending,
    InvalidState,
    NoPreviousRelease,
    RollbackGatedNodeHasImages,
    AlreadyCommitted,
    LengthRequired,
    TooLarge,
    ClientTooOld,
    Rate,
    Unavailable,
    Busy,
    Capacity,
    QuotaSites,
    QuotaStorage,
    QuotaNodes,
    QuotaAssets,
    QuotaPagesPerChapter,
    QuotaPages,
    QuotaDomains,
    QuotaSupport,
    CsrfInvalid,
    TurnstileFailed,
    PreviewExpired,
    QuoteNotPublished,
    QuoteLinksDisabled,
    QuotaQuoteLinks,
}

impl PublishErrorCode {
    pub const ALL: &'static [PublishErrorCode] = &[
        Self::Invalid,
        Self::InvalidTree,
        Self::DisallowedHtml,
        Self::DisallowedMime,
        Self::HashMismatch,
        Self::UnexpectedBlob,
        Self::MissingBlobs,
        Self::UndeclaredAsset,
        Self::BlobKindMismatch,
        Self::GatedNodeNoImages,
        Self::GatedNodeHasImages,
        Self::GatedPagesUnscanned,
        Self::RollbackGatedPagesUnscanned,
        Self::NodeSourceConflict,
        Self::SlugTakenByOtherSource,
        Self::RollbackCrossesSource,
        Self::Unauthorized,
        Self::InvalidAssertion,
        Self::PaymentRequired,
        Self::Held,
        Self::TakenDown,
        Self::BlockedContent,
        Self::NotFound,
        Self::Method,
        Self::SlugTaken,
        Self::StaleBase,
        Self::Conflict,
        Self::IdempotencyConflict,
        Self::ConflictingAncestorGate,
        Self::DomainAttached,
        Self::DomainTaken,
        Self::DomainInUse,
        Self::DomainTombstoned,
        Self::DomainDetachPending,
        Self::InvalidState,
        Self::NoPreviousRelease,
        Self::RollbackGatedNodeHasImages,
        Self::AlreadyCommitted,
        Self::LengthRequired,
        Self::TooLarge,
        Self::ClientTooOld,
        Self::Rate,
        Self::Unavailable,
        Self::Busy,
        Self::Capacity,
        Self::QuotaSites,
        Self::QuotaStorage,
        Self::QuotaNodes,
        Self::QuotaAssets,
        Self::QuotaPagesPerChapter,
        Self::QuotaPages,
        Self::QuotaDomains,
        Self::QuotaSupport,
        Self::CsrfInvalid,
        Self::TurnstileFailed,
        Self::PreviewExpired,
        Self::QuoteNotPublished,
        Self::QuoteLinksDisabled,
        Self::QuotaQuoteLinks,
    ];

    #[must_use]
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Invalid => "invalid",
            Self::InvalidTree => "invalid_tree",
            Self::DisallowedHtml => "disallowed_html",
            Self::DisallowedMime => "disallowed_mime",
            Self::HashMismatch => "hash_mismatch",
            Self::UnexpectedBlob => "unexpected_blob",
            Self::MissingBlobs => "missing_blobs",
            Self::UndeclaredAsset => "undeclared_asset",
            Self::BlobKindMismatch => "blob_kind_mismatch",
            Self::GatedNodeNoImages => "gated_node_no_images",
            Self::GatedNodeHasImages => "gated_node_has_images",
            Self::GatedPagesUnscanned => "gated_pages_unscanned",
            Self::RollbackGatedPagesUnscanned => "rollback_gated_pages_unscanned",
            Self::NodeSourceConflict => "node_source_conflict",
            Self::SlugTakenByOtherSource => "slug_taken_by_other_source",
            Self::RollbackCrossesSource => "rollback_crosses_source",
            Self::Unauthorized => "unauthorized",
            Self::InvalidAssertion => "invalid_assertion",
            Self::PaymentRequired => "payment_required",
            Self::Held => "held",
            Self::TakenDown => "taken_down",
            Self::BlockedContent => "blocked_content",
            Self::NotFound => "not_found",
            Self::Method => "method",
            Self::SlugTaken => "slug_taken",
            Self::StaleBase => "stale_base",
            Self::Conflict => "conflict",
            Self::IdempotencyConflict => "idempotency_conflict",
            Self::ConflictingAncestorGate => "conflicting_ancestor_gate",
            Self::DomainAttached => "domain_attached",
            Self::DomainTaken => "domain_taken",
            Self::DomainInUse => "domain_in_use",
            Self::DomainTombstoned => "domain_tombstoned",
            Self::DomainDetachPending => "domain_detach_pending",
            Self::InvalidState => "invalid_state",
            Self::NoPreviousRelease => "no_previous_release",
            Self::RollbackGatedNodeHasImages => "rollback_gated_node_has_images",
            Self::AlreadyCommitted => "already_committed",
            Self::LengthRequired => "length_required",
            Self::TooLarge => "too_large",
            Self::ClientTooOld => "client_too_old",
            Self::Rate => "rate",
            Self::Unavailable => "unavailable",
            Self::Busy => "busy",
            Self::Capacity => "capacity",
            Self::QuotaSites => "quota_sites",
            Self::QuotaStorage => "quota_storage",
            Self::QuotaNodes => "quota_nodes",
            Self::QuotaAssets => "quota_assets",
            Self::QuotaPagesPerChapter => "quota_pages_per_chapter",
            Self::QuotaPages => "quota_pages",
            Self::QuotaDomains => "quota_domains",
            Self::QuotaSupport => "quota_support",
            Self::CsrfInvalid => "csrf_invalid",
            Self::TurnstileFailed => "turnstile_failed",
            Self::PreviewExpired => "preview_expired",
            Self::QuoteNotPublished => "quote_not_published",
            Self::QuoteLinksDisabled => "quote_links_disabled",
            Self::QuotaQuoteLinks => "quota_quote_links",
        }
    }

    #[must_use]
    pub fn from_wire(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.as_wire() == s)
    }

    #[must_use]
    pub fn is_hard_stop(self) -> bool {
        matches!(
            self,
            Self::PaymentRequired
                | Self::Held
                | Self::TakenDown
                | Self::BlockedContent
                | Self::ClientTooOld
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PublishApiError {
    Api {
        status: u16,
        code: PublishErrorCode,
        details: Option<Value>,
        retry_after_secs: Option<u64>,
    },
    WafRateLimited {
        retry_after_secs: Option<u64>,
    },
    ServiceUnavailable {
        retry_after_secs: Option<u64>,
    },
    Network(String),
    Timeout,
    ClientTooOld {
        min_client: Option<String>,
    },
    ContractMismatch {
        server_contract: String,
    },
    InvalidResponse(String),
}

impl PublishApiError {
    #[must_use]
    pub fn from_http_error(status: u16, body: &[u8], retry_after_secs: Option<u64>) -> Self {
        if let Ok(val) = serde_json::from_slice::<Value>(body)
            && let Some(err_str) = val.get("error").and_then(Value::as_str)
            && let Some(code) = PublishErrorCode::from_wire(err_str)
        {
            if code == PublishErrorCode::ClientTooOld || status == 426 {
                let min_client = val
                    .get("minClient")
                    .and_then(Value::as_str)
                    .filter(|s| {
                        !s.is_empty()
                            && s.len() <= 64
                            && s.bytes().all(|b| {
                                b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+')
                            })
                    })
                    .map(str::to_string);
                return Self::ClientTooOld { min_client };
            }
            let details = if matches!(
                code,
                PublishErrorCode::Unauthorized | PublishErrorCode::InvalidAssertion
            ) {
                None
            } else {
                Some(val)
            };
            return Self::Api {
                status,
                code,
                details,
                retry_after_secs,
            };
        }
        match status {
            401 => Self::Api {
                status: 401,
                code: PublishErrorCode::Unauthorized,
                details: None,
                retry_after_secs,
            },
            426 => Self::ClientTooOld { min_client: None },
            429 => Self::WafRateLimited { retry_after_secs },
            500..=599 => Self::ServiceUnavailable { retry_after_secs },
            _ => Self::InvalidResponse(format!("HTTP {status}")),
        }
    }

    #[must_use]
    pub fn code_str(&self) -> &'static str {
        match self {
            Self::Api { code, .. } => code.as_wire(),
            Self::WafRateLimited { .. } => "rate",
            Self::ServiceUnavailable { .. } => "unavailable",
            Self::Network(_) => "network",
            Self::Timeout => "timeout",
            Self::ClientTooOld { .. } => "client_too_old",
            Self::ContractMismatch { .. } => "contract_mismatch",
            Self::InvalidResponse(_) => "invalid_response",
        }
    }

    #[must_use]
    pub fn is_unauthorized(&self) -> bool {
        matches!(
            self,
            Self::Api {
                status: 401,
                code,
                ..
            } if *code != PublishErrorCode::InvalidAssertion
        )
    }

    #[must_use]
    pub fn is_retryable_blob_upload(&self) -> bool {
        match self {
            Self::Network(_) | Self::Timeout | Self::ServiceUnavailable { .. } => true,
            Self::Api { code, .. } => {
                matches!(code, PublishErrorCode::Busy | PublishErrorCode::Unavailable)
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn retry_after_secs(&self) -> Option<u64> {
        match self {
            Self::Api {
                retry_after_secs, ..
            }
            | Self::WafRateLimited { retry_after_secs }
            | Self::ServiceUnavailable { retry_after_secs } => *retry_after_secs,
            _ => None,
        }
    }
}

impl std::fmt::Display for PublishApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Api { status, code, .. } => {
                write!(f, "publish api error {status}: {}", code.as_wire())
            }
            Self::WafRateLimited { .. } => write!(f, "rate limited"),
            Self::ServiceUnavailable { .. } => write!(f, "service unavailable"),
            Self::Network(msg) => write!(f, "network error: {msg}"),
            Self::Timeout => write!(f, "request timed out"),
            Self::ClientTooOld { min_client } => match min_client {
                Some(v) => write!(f, "client too old (minimum {v})"),
                None => write!(f, "client too old"),
            },
            Self::ContractMismatch { server_contract } => {
                write!(f, "server contract {server_contract} is older than 0.12")
            }
            Self::InvalidResponse(msg) => write!(f, "invalid server response: {msg}"),
        }
    }
}

impl std::error::Error for PublishApiError {}
