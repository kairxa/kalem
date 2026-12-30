use kalem_sync_engine::crypto::encoding::{from_b32, to_b32};
use kalem_sync_engine::crypto::kdf::{KdfError, KdfParams, SALT_LEN};
use kalem_sync_engine::crypto::multipart::part_hash;
use kalem_sync_engine::crypto::secret::{
    AccountKey, AuthKey, RecoveryAuth, Zeroizing, random_array,
};
use kalem_sync_engine::gov::{AccountCall, AccountStamp, SharedGovernor};
use kalem_sync_engine::hosted::account::{
    AccountView, MetaView, NoticesFile, PublishAssertion, Ticket, parse_account, parse_meta,
    parse_notices, parse_publish_assertion, parse_ticket,
};
use kalem_sync_engine::hosted::auth::{
    BillingView, Challenge, Device, ParamsError, PortalView, RecoverBegun, RecoverFinish,
    RecoverFinished, ServerParams, SignedIn, SignedUp, Signup, account_delete_request,
    billing_request, challenge_poll_request, challenge_request, checked_params,
    device_delete_request, device_patch_request, devices_request, params_request, parse_billing,
    parse_challenge, parse_challenge_state, parse_devices, parse_flow_devices, parse_portal,
    parse_recover_begin, parse_recover_finish, parse_redeem, parse_signin, parse_signup,
    password_request, portal_request, recover_begin_request, recover_finish_request,
    recovery_request, redeem_request, signin_request, signout_request, signup_request,
    vault_delete_request,
};
use kalem_sync_engine::hosted::objects::{
    PAGE_LIMIT, PART_SIZE, SINGLE_PUT_MAX, changes_request, changes_response, get_request,
    get_response, list_request, list_response, put_request, put_response, range_request,
    range_response, response_epoch, upload_abort_request, upload_abort_response,
    upload_complete_request, upload_complete_response, upload_create_request,
    upload_create_response, upload_part_request, upload_part_response, with_write_epoch,
};
use kalem_sync_engine::hosted::{
    HostedError, Method, Platform, QuotaKind, Request, Response, StopKind, map_error, parse_empty,
    parse_object, parse_purge_on, quote_etag,
};
use kalem_sync_engine::meta::{ProjectMeta, Refusal};
use kalem_sync_engine::model::{Key, Millis, ProofEpoch, Version, WallMillis};
use kalem_sync_engine::remote::{
    Body, Caps, Cond, Conditions, Current, Fault, RemoteExec, RemoteOp, RemoteResult, Reply,
};
use kalem_sync_engine::shared::ContractControl;
use kalem_sync_engine::vault::{Sealed, open_project, seal_project};

use super::http::{CallError, Http, SendError, budget_wait, parse_date};

mod account_calls;
mod auth;
mod discovery;
mod notices;
mod remote;
#[cfg(test)]
mod tests_auth;
#[cfg(test)]
mod tests_calls;
#[cfg(test)]
mod tests_remote;
#[cfg(test)]
mod tests_stops;
pub(crate) use self::discovery::{KProjectScan, ProjectLookup, ProjectReader, ProjectTitle};
mod vaults;
#[cfg(test)]
pub use self::account_calls::account;
pub use self::account_calls::{
    AccountDeleteOut, PatchOut, PortalOut, RedeemOut, account_delete, account_stamped, billing,
    device_delete, device_patch, devices, meta, portal, publish_assertion, redeem, ticket,
};
pub use self::auth::{
    AuthReceipt, ChallengePoll, ParamsOut, PasswordOut, RecoverBeginOut, RecoverFinishOut,
    RecoveryOut, SigninOut, SignupOut, challenge, challenge_poll, params, password, recover_begin,
    recover_finish, recovery, signin, signout, signup,
};
pub use self::notices::{Notices, NoticesOut};
#[cfg(test)]
use self::remote::fault_of;
use self::remote::kproject_stored;
#[cfg(test)]
pub(super) use self::remote::other_key_version;
pub(crate) use self::remote::{
    BrowseOpts, HistoryLog, current_browse_opts, with_browse_opts, with_history_log,
};
pub use self::remote::{
    HostedRemote, account_request, meta_clears_426, meta_request, note_fresh_account,
    notices_request, publish_assertion_request, ticket_request,
};
#[allow(unused_imports)]
pub use self::remote::{meta_sizes_ok, object_delete_request};
#[cfg(test)]
use self::tests_auth::{TICKET_TEXT, account_json, token_text, wrap_text};
#[cfg(test)]
pub(crate) use self::tests_calls::ordered_vault_id;
#[cfg(test)]
use self::tests_calls::{FlowErr, NOW, TOKEN, id, meta_json, project_meta};
#[cfg(test)]
use self::tests_remote::{
    VAULT, account_key, auth_key, canned, door, kdf, must, project_key, recovery_auth, remote_on,
    sealed_file, timeouts, vault_keys,
};
pub use self::vaults::VaultRow;
pub(super) use self::vaults::project_seal_request;
#[cfg(test)]
pub(super) use self::vaults::vault_create_proven;
pub use self::vaults::{
    KProjectWrite, VaultDeleteOut, VaultsOut, read_kproject, vault_delete, vaults_list,
    vaults_poll, write_kproject,
};
pub(super) use self::vaults::{VaultCreateOut, prove_empty_vault, put_kproject, vault_create_once};
#[cfg(test)]
pub use self::vaults::{discover_vault, vault_create};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowError {
    Refused {
        retry_at: Option<Millis>,
        pace_only: bool,
    },
    Timeout,
    Cancelled,
    Network,
    Stopped(StopKind),
    Transient,
    Failed {
        status: Option<u16>,
    },
    Clash,
    QuotaVaults,
    UpdateKalem,
}

impl FlowError {
    pub(crate) fn pace_deadline(self) -> Option<Millis> {
        match self {
            Self::Refused {
                retry_at,
                pace_only: true,
            } => retry_at,
            _ => None,
        }
    }
}

impl std::fmt::Display for FlowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { .. } => write!(f, "the governor refused the call"),
            Self::Timeout => write!(f, "the request timed out"),
            Self::Cancelled => write!(f, "the request was cancelled"),
            Self::Network => write!(f, "the network failed"),
            Self::Stopped(kind) => write!(f, "sync stopped ({kind:?})"),
            Self::Transient => write!(f, "the server is busy; retry later"),
            Self::Failed {
                status: Some(status),
            } => {
                write!(f, "the answer ({status}) could not be used")
            }
            Self::Failed { status: None } => write!(f, "the request could not be sealed"),
            Self::Clash => write!(f, "vault creation clashed twice"),
            Self::QuotaVaults => write!(f, "too many projects"),
            Self::UpdateKalem => write!(f, "update Kalem"),
        }
    }
}

impl std::error::Error for FlowError {}

impl From<CallError> for FlowError {
    fn from(error: CallError) -> Self {
        match error {
            CallError::Refused {
                retry_at,
                pace_only,
            } => Self::Refused {
                retry_at,
                pace_only,
            },
            CallError::Timeout => Self::Timeout,
            CallError::Cancelled => Self::Cancelled,
            CallError::Network => Self::Network,
        }
    }
}

impl From<SendError> for FlowError {
    fn from(error: SendError) -> Self {
        match error {
            SendError::Timeout => Self::Timeout,
            SendError::Cancelled => Self::Cancelled,
            SendError::Network => Self::Network,
            SendError::TooLarge => Self::Failed { status: None },
        }
    }
}

fn log_failure(flow: &str, error: FlowError) -> FlowError {
    match error {
        FlowError::Stopped(kind) => {
            kalem_core::log(&format!("sync hosted: {flow} stopped ({kind:?})"));
        }
        FlowError::Failed {
            status: Some(status),
        } => {
            kalem_core::log(&format!("sync hosted: {flow} failed to use a {status}"));
        }
        FlowError::Failed { status: None } => {
            kalem_core::log(&format!("sync hosted: {flow} failed to seal"));
        }
        FlowError::Clash => {
            kalem_core::log(&format!("sync hosted: {flow} clashed twice"));
        }
        FlowError::QuotaVaults => {
            kalem_core::log(&format!("sync hosted: {flow} refused (quota vaults)"));
        }
        FlowError::UpdateKalem => {
            kalem_core::log(&format!("sync hosted: {flow} needs a newer Kalem"));
        }
        FlowError::Refused { .. }
        | FlowError::Timeout
        | FlowError::Cancelled
        | FlowError::Network
        | FlowError::Transient => {}
    }
    error
}

fn flow_error_of(error: HostedError, status: u16) -> FlowError {
    match error {
        HostedError::Stop(kind) => FlowError::Stopped(kind),
        HostedError::Busy { .. }
        | HostedError::Refused(_)
        | HostedError::Budget { .. }
        | HostedError::Edge { .. }
        | HostedError::NoJsonBody { .. }
        | HostedError::Unusable(_) => FlowError::Transient,
        HostedError::Flow { .. }
        | HostedError::NotFound
        | HostedError::CursorExpired
        | HostedError::NoResend { .. }
        | HostedError::HashMismatch
        | HostedError::Quota(_)
        | HostedError::UploadExpired
        | HostedError::StaleEpoch
        | HostedError::StaleTip
        | HostedError::StaleParent
        | HostedError::ThinningBusy { .. }
        | HostedError::HistoryReserve { .. }
        | HostedError::Precondition { .. } => FlowError::Failed {
            status: Some(status),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingCheck {
    Match,
    Adopt,
    Mismatch,
}

#[must_use]
pub fn check_binding(local_id: Option<&str>, remote_id: &str) -> BindingCheck {
    match local_id {
        None => BindingCheck::Adopt,
        Some(local) if local == remote_id => BindingCheck::Match,
        Some(_) => BindingCheck::Mismatch,
    }
}

#[must_use]
pub fn random_rpid() -> Option<String> {
    random_array::<16>().ok().map(|bytes| to_b32(&bytes[..]))
}

pub(super) fn hex256(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

fn check_id(text: &str) -> Option<String> {
    let bytes = from_b32(text)?;
    (bytes.len() == 16).then(|| text.to_owned())
}

fn check_day(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    for &i in &[0, 1, 2, 3, 5, 6, 8, 9] {
        if !bytes[i].is_ascii_digit() {
            return None;
        }
    }
    Some(text.to_owned())
}

fn check_cursor(text: &str) -> Option<String> {
    (!text.is_empty() && text.len() <= 256 && text.bytes().all(|b| (0x20..0x7F).contains(&b)))
        .then(|| text.to_owned())
}

fn json_u64(value: &serde_json::Value) -> Option<u64> {
    match value {
        serde_json::Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

fn json_string<'a>(
    map: &'a serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Option<&'a str> {
    match map.get(field) {
        Some(serde_json::Value::String(text)) => Some(text),
        _ => None,
    }
}
