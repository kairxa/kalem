// adr:e4-2c-1-account-thread
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use kalem_sync_engine::crypto::derive::{
    auth_key, master, recovery_auth, recovery_unseal, salt, unlock_key,
};
use kalem_sync_engine::crypto::ids::decode_id;
use kalem_sync_engine::crypto::kdf::{KDF_CEILING, KDF_FLOOR, KdfParams, SALT_LEN};
use kalem_sync_engine::crypto::recovery::{decode_recovery, encode_recovery};
use kalem_sync_engine::crypto::secret::{
    AccountKey, AuthKey, RecoveryR, UnlockKey, Zeroizing, random_array,
};
use kalem_sync_engine::crypto::strength::password_is_strong;
use kalem_sync_engine::crypto::unicode::fold_login;
use kalem_sync_engine::crypto::wrap::{
    new_account_key, new_recovery, open_device_label, open_wrap_pw, open_wrap_rec,
    seal_device_label, seal_wrap_pw, seal_wrap_rec,
};
use kalem_sync_engine::gov::{SessionId, SharedGovernor};
use kalem_sync_engine::hosted::account::{
    AccountView, MetaView, Notice, NoticeKind, NoticesFile, PublishAssertion, Severity, Ticket,
    checkout_open_url,
};
use kalem_sync_engine::hosted::auth::{
    Challenge, Device, DeviceToken, RecoverFinish as FinishArgs, RecoveryPair, ServerParams,
    Signup, classify_login, display_login, login_text, pin_accepted, pinned, unpin,
};
use kalem_sync_engine::hosted::{Platform, StopKind};
use kalem_sync_engine::model::Millis;
use kalem_sync_engine::state::{Base, SyncState};

use super::hosted::{
    self, AccountDeleteOut, ChallengePoll as HostedPoll, FlowError, Notices, NoticesOut, ParamsOut,
    PasswordOut, PortalOut, RecoverBeginOut, RecoverFinishOut, RecoveryOut, SigninOut, SignupOut,
    VaultDeleteOut,
};
use super::hosted::{PatchOut, RedeemOut};
use super::http::{Http, SYNC_BASE_URL, Timeouts};
use super::keys::{self, SecretStore};
use super::open::{Link, check, check_final, checkout_day, open_in_browser};
use super::passphrase;
use super::snapshot;
use super::store::{self, SyncPaths};
use super::worker::{Clock, DoorCancel, Feed, Govs, Handle};
use kalem_core::IpcError;
use kalem_core::error::ErrorKind;
use kalem_core::fs::{ProjectFs, StdFs};
use kalem_core::log;
use kalem_core::sync_model::{
    SyncAccount, SyncAccountDelete, SyncAccountView, SyncBilling, SyncBillingRow, SyncBook,
    SyncBookHandle, SyncBookRemove, SyncBookUnreadable, SyncBooks, SyncChallengePoll,
    SyncChallengeStart, SyncDevice, SyncDeviceLabel, SyncDeviceRemove, SyncDevices, SyncKeysChoice,
    SyncKeysRetry, SyncKeysStore, SyncKit, SyncLimitDevice, SyncLogin, SyncNotice, SyncNoticeKind,
    SyncNoticeSeverity, SyncNotices, SyncOpen, SyncPassphrase, SyncPassword, SyncRecoverBegin,
    SyncRecoverFinish, SyncRedeem, SyncReportContext, SyncRotate, SyncSignin, SyncSignout,
    SyncSignup, SyncSizes, SyncUnavailable,
};
mod auth;
mod books;
mod credentials;
mod devices;
mod notices;
mod session;
#[cfg(test)]
use self::auth::fresh_kdf_for_pin;
use self::auth::{
    ParamsRefused, challenge_open, challenge_poll, derive_checked, discard_same_account, note_pin,
    params_checked, recover_begin, recover_finish, signin, signin_replace, signup_finish,
    signup_start,
};
use self::books::{BooksScan, account_delete, book_remove, books, sizes};
use self::credentials::{
    CredsRefused, credentials, kit, kit_done, kit_save, password_change, recovery_rotate,
};
use self::devices::{device_label, device_remove, devices};
use self::notices::{
    checkout_open, notice_dismiss, notice_open, notices, open_url, portal_open, report_context,
};
use self::session::{
    Adopt, account, account_key_of, adopt, billing, confirmed_pending_of, drop_kit_day,
    drop_pending, guard_adopt, hold_busy, keys_retry, login_scope, note_lobby_meta,
    note_worker_day, now_of, pending_of, prev_for_adopt, probe_store, publish_assertion, reap_hold,
    recheck_lobby, redeem, revoke_stale_token, signout, token_of, unconfirmed_of,
};
use super::worker;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub type Opener = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

pub struct Start {
    pub paths: SyncPaths,
    pub fs: Arc<dyn ProjectFs>,
    pub secrets: Arc<dyn SecretStore>,
    pub door: Arc<dyn Fn() -> Http + Send + Sync>,
    pub fresh_gov: Arc<dyn Fn() -> SharedGovernor + Send + Sync>,
    pub govs: Govs,
    pub feed: Arc<dyn Feed>,
    pub open: Opener,
    pub clock: Clock,
    pub wall: super::worker::WallClock,
    pub platform: Platform,
    pub version: String,
    pub pin_host: String,
    pub checkout: bool,
}

pub(crate) const CHECKOUT_ALLOWED: bool = !cfg!(kalem_staging) && !cfg!(target_os = "android");

impl Start {
    #[must_use]
    pub fn production(
        app_local_data: &std::path::Path,
        profile: Option<&str>,
        identifier: &str,
        govs: Govs,
        feed: Arc<Handle>,
    ) -> Self {
        Self {
            paths: SyncPaths::new(app_local_data, profile),
            fs: Arc::new(StdFs),
            secrets: keys::production_store(&keys::service_for(identifier, profile)),
            door: Arc::new(|| Http::new(Timeouts::default())),
            fresh_gov: Arc::new(crate::hosted_governor),
            govs,
            feed,
            open: Arc::new(open_in_browser),
            clock: super::worker::elapsed_clock(),
            wall: super::worker::wall_clock(),
            platform: production_platform(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            pin_host: SYNC_BASE_URL.trim_start_matches("https://").to_owned(),
            checkout: CHECKOUT_ALLOWED,
        }
    }
}

fn production_platform() -> Platform {
    if cfg!(windows) {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else if cfg!(target_os = "android") {
        Platform::Android
    } else {
        Platform::Linux
    }
}

pub enum Req {
    Account,
    Devices,
    DeviceLabel {
        id: String,
        label: String,
    },
    DeviceRemove {
        id: String,
    },
    Redeem {
        code: Zeroizing<String>,
    },
    Billing,
    Signout,
    SignupStart,
    ChallengePoll,
    SignupFinish {
        login: SyncLogin,
        password: Zeroizing<String>,
    },
    Signin {
        login: String,
        password: Zeroizing<String>,
    },
    SigninReplace {
        id: String,
    },
    RecoverBegin {
        login: String,
        recovery_key: Zeroizing<String>,
    },
    RecoverFinish {
        new_password: Zeroizing<String>,
    },
    PasswordChange {
        current_password: Zeroizing<String>,
        new_password: Zeroizing<String>,
        sign_out_others: bool,
    },
    RecoveryRotate {
        password: Zeroizing<String>,
    },
    AccountDelete {
        password: Zeroizing<String>,
    },
    Kit,
    KitDone,
    KitSave {
        path: String,
    },
    KeysRetry {
        choice: SyncKeysChoice,
    },
    Passphrase,
    ChallengeOpen,
    PortalOpen,
    CheckoutOpen,
    NoticeOpen {
        id: String,
    },
    Books,
    BookRemove {
        handle: SyncBookHandle,
        password: Zeroizing<String>,
    },
    Notices,
    NoticeDismiss {
        id: String,
    },
    Sizes {
        root: Option<PathBuf>,
        git_dir: Option<PathBuf>,
    },
    ReportContext,
    PublishAssertion,
    NoteDeleteOn {
        account: String,
        session: SessionId,
        seq: u64,
    },
    #[cfg(test)]
    HeldIds,
}

pub enum Reply {
    Account(SyncAccount),
    Devices(SyncDevices),
    DeviceLabel(SyncDeviceLabel),
    DeviceRemove(SyncDeviceRemove),
    Redeem(SyncRedeem),
    Billing(SyncBilling),
    Signout(SyncSignout),
    SignupStart(SyncChallengeStart),
    ChallengePoll(SyncChallengePoll),
    SignupFinish(SyncSignup),
    Signin(SyncSignin),
    SigninReplace(SyncSignin),
    RecoverBegin(SyncRecoverBegin),
    RecoverFinish(SyncRecoverFinish),
    PasswordChange(SyncPassword),
    RecoveryRotate(SyncRotate),
    AccountDelete(SyncAccountDelete),
    Kit(Option<SyncKit>),
    KitDone,
    KitSave,
    KeysRetry(SyncKeysRetry),
    Passphrase(SyncPassphrase),
    ChallengeOpen(SyncOpen),
    PortalOpen(SyncOpen),
    CheckoutOpen(SyncOpen),
    NoticeOpen(SyncOpen),
    Books(SyncBooks),
    BookRemove(SyncBookRemove),
    Notices(SyncNotices),
    NoticeDismiss,
    Sizes(SyncSizes),
    ReportContext(SyncReportContext),
    PublishAssertion(PublishAssertion),
    Noted,
    #[cfg(test)]
    HeldIds {
        challenge: Option<String>,
        ticket: Option<String>,
    },
}

struct Job {
    req: Req,
    reply: Sender<Result<Reply, IpcError>>,
}

pub struct Lane {
    tx: Sender<Job>,
    cancel: Arc<DoorCancel>,
    exited: Mutex<Option<Receiver<()>>>,
    feed: Arc<Mutex<Arc<dyn Feed>>>,
}

impl Lane {
    // adr:e4-2c-1-account-thread
    pub fn call(&self, req: Req) -> Result<Reply, IpcError> {
        let (reply, heard) = mpsc::channel();
        if self.tx.send(Job { req, reply }).is_err() {
            return Err(closing());
        }
        heard.recv().unwrap_or_else(|_| Err(closing()))
    }

    pub(super) fn set_feed(&self, feed: Arc<Handle>) {
        *lock(&self.feed) = feed;
    }

    pub fn post(&self, req: Req) {
        let (reply, _) = mpsc::channel();
        let _ = self.tx.send(Job { req, reply });
    }

    pub(super) fn is_dead(&self) -> bool {
        lock(&self.exited)
            .as_ref()
            .is_some_and(|exited| matches!(exited.try_recv(), Err(TryRecvError::Disconnected)))
    }

    pub(super) fn shut(&self) {
        self.cancel.shut();
        let (reply, _) = mpsc::channel();
        let _ = self.tx.send(Job {
            req: Req::Account,
            reply,
        });
    }

    pub(super) fn wait_exited(&self, bound: Duration) {
        let exited = lock(&self.exited).take();
        if let Some(exited) = exited
            && let Err(RecvTimeoutError::Timeout) = exited.recv_timeout(bound)
        {
            log("sync: the account lane did not end within the quit bound");
        }
    }
}

fn closing() -> IpcError {
    IpcError {
        kind: ErrorKind::Busy,
        message: "Sync is closing".into(),
    }
}

fn no_worker() -> IpcError {
    IpcError {
        kind: ErrorKind::Busy,
        message: "Sync is not running in this window".into(),
    }
}

fn sign_in_first() -> IpcError {
    IpcError {
        kind: ErrorKind::Invalid,
        message: "sign in to Sync first".into(),
    }
}

fn flow_error(error: FlowError) -> IpcError {
    if matches!(error, FlowError::Cancelled) {
        closing()
    } else {
        super::worker::flow_failure(&error)
    }
}

pub(super) fn unavailable_of(error: &FlowError) -> Option<SyncUnavailable> {
    match error {
        FlowError::Timeout | FlowError::Network => Some(SyncUnavailable::Offline),
        FlowError::Stopped(_) => Some(SyncUnavailable::Stopped),
        FlowError::Refused { retry_at: None, .. } => Some(SyncUnavailable::Stopped),
        FlowError::Refused {
            retry_at: Some(_), ..
        } => Some(SyncUnavailable::Offline),
        FlowError::Cancelled
        | FlowError::Transient
        | FlowError::Failed { .. }
        | FlowError::Clash
        | FlowError::QuotaVaults
        | FlowError::UpdateKalem => None,
    }
}

struct KeysUnavailable;

struct KeysNotSaved {
    prev: Option<PrevItems>,
}

#[derive(Clone)]
struct PrevItems {
    token: Option<Zeroizing<String>>,
    key: Option<Zeroizing<String>>,
    login: Option<Zeroizing<String>>,
    pending: Option<Zeroizing<String>>,
}

const HOLD_MS: u64 = 10 * 60 * 1_000;

fn expired(at: Millis, now: Millis) -> bool {
    now.as_u64().saturating_sub(at.as_u64()) >= HOLD_MS
}

struct Recovering {
    login: String,
    account_id: String,
    ticket: Ticket,
    account_key: AccountKey,
    at: Millis,
}

struct LimitHold {
    devices: Vec<Device>,
    auth_key: AuthKey,
    unlock_key: UnlockKey,
    login: String,
    scope: String,
    kdf: KdfParams,
    at: Millis,
}

struct KeysHold {
    token: DeviceToken,
    account_key: AccountKey,
    recovery: Option<RecoveryR>,
    login: String,
    kdf: KdfParams,
    account_id: String,
    device_id: String,
    view: AccountView,
    receipt: Box<hosted::AuthReceipt>,
    checkout: bool,
    orphaned: bool,
    prev: Option<PrevItems>,
    at: Millis,
}

struct State {
    door: Http,
    lobby: SharedGovernor,
    lobby_meta_at: Option<Millis>,
    challenge: Option<Challenge>,
    recovering: Option<Recovering>,
    limit: Option<LimitHold>,
    keys_hold: Option<KeysHold>,
    checkout: Option<(SessionId, bool)>,
    current_device: Option<(String, String)>,
    notices_last: Option<Millis>,
    notices_err: Option<IpcError>,
    notices_out: Option<(Millis, store::NoticesState)>,
}

pub(super) fn spawn(start: Start) -> Option<Lane> {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(DoorCancel::default());
    let (exit_tx, exit_rx) = mpsc::channel::<()>();
    let feed = Arc::new(Mutex::new(Arc::clone(&start.feed)));
    let thread_cancel = Arc::clone(&cancel);
    let thread_feed = Arc::clone(&feed);
    let spawned = std::thread::Builder::new()
        .name("kalem-sync-account".into())
        .spawn(move || {
            let _exit = exit_tx;
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(start, rx, thread_cancel, thread_feed);
            }));
            if ran.is_err() {
                log("sync: the account lane stopped on a panic");
            }
        });
    match spawned {
        Ok(_) => Some(Lane {
            tx,
            cancel,
            exited: Mutex::new(Some(exit_rx)),
            feed,
        }),
        Err(_) => {
            log("sync: the account thread did not start");
            None
        }
    }
}

struct BooksJob {
    reply: Sender<Result<Reply, IpcError>>,
    scan: BooksScan,
    ready_at: Millis,
}

impl BooksJob {
    fn run(mut self, state: &State, start: &Start, feed: &dyn Feed, pending: &mut Vec<Self>) {
        let outcome = if feed.running() {
            books(state, start, feed, &mut self.scan)
        } else {
            Err(no_worker().into())
        };
        feed.refresh();
        match outcome {
            Err(worker::JobFail::Paced(at)) => {
                self.ready_at = at;
                pending.push(self);
            }
            outcome => {
                let result = outcome.map_err(|error| {
                    self.scan.clear_cache(start, true);
                    match error {
                        worker::JobFail::Error(error) => error,
                        _ => closing(),
                    }
                });
                let _ = self.reply.send(result);
            }
        }
    }
}

fn run(start: Start, rx: Receiver<Job>, cancel: Arc<DoorCancel>, feeds: Arc<Mutex<Arc<dyn Feed>>>) {
    let mut state = State {
        door: (start.door)(),
        lobby: (start.fresh_gov)(),
        lobby_meta_at: None,
        challenge: None,
        recovering: None,
        limit: None,
        keys_hold: None,
        checkout: None,
        current_device: None,
        notices_last: None,
        notices_err: None,
        notices_out: None,
    };
    cancel.install(&state.door.cancel_flag());
    let mut pending = Vec::<BooksJob>::new();
    while !cancel.is_shut() {
        let feed = lock(&feeds).clone();
        let now = now_of(&start);
        let job = match rx.try_recv() {
            Ok(job) => job,
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {
                if let Some(index) = pending
                    .iter()
                    .position(|job| job.ready_at <= now || !job.scan.current(&start, feed.as_ref()))
                {
                    pending
                        .remove(index)
                        .run(&state, &start, feed.as_ref(), &mut pending);
                    continue;
                }
                if let Some(at) = pending.iter().map(|job| job.ready_at).min() {
                    let wait = Duration::from_millis(at.as_u64().saturating_sub(now.as_u64()));
                    match rx.recv_timeout(wait) {
                        Ok(job) => job,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                } else {
                    let Ok(job) = rx.recv() else { break };
                    job
                }
            }
        };
        if cancel.is_shut() {
            break;
        }
        let feed = lock(&feeds).clone();
        let running = feed.running();
        if running {
            reap_hold(&mut state, &start, &cancel);
        }
        if matches!(job.req, Req::Books) {
            BooksJob {
                reply: job.reply,
                scan: BooksScan::default(),
                ready_at: now,
            }
            .run(&state, &start, feed.as_ref(), &mut pending);
        } else {
            let out = if running {
                handle_req(&mut state, &start, feed.as_ref(), &cancel, job.req)
            } else {
                Err(no_worker())
            };
            let _ = job.reply.send(out);
        }
    }
}

fn handle_req(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    req: Req,
) -> Result<Reply, IpcError> {
    match req {
        Req::Account => account(state, start, feed),
        Req::Devices => devices(state, start, feed),
        Req::DeviceLabel { id, label } => device_label(state, start, feed, &id, &label),
        Req::DeviceRemove { id } => device_remove(state, start, feed, cancel, &id),
        Req::Redeem { code } => redeem(state, start, feed, &code),
        Req::Billing => billing(state, start, feed),
        Req::Signout => signout(state, start, feed, cancel),
        Req::SignupStart => signup_start(state, start),
        Req::ChallengePoll => challenge_poll(state, start),
        Req::SignupFinish { login, password } => {
            signup_finish(state, start, feed, cancel, &login, &password)
        }
        Req::Signin { login, password } => signin(state, start, feed, cancel, &login, &password),
        Req::SigninReplace { id } => signin_replace(state, start, feed, &id),
        Req::RecoverBegin {
            login,
            recovery_key,
        } => recover_begin(state, start, &login, &recovery_key),
        Req::RecoverFinish { new_password } => {
            recover_finish(state, start, feed, cancel, &new_password)
        }
        Req::PasswordChange {
            current_password,
            new_password,
            sign_out_others,
        } => password_change(
            state,
            start,
            feed,
            cancel,
            &current_password,
            &new_password,
            sign_out_others,
        ),
        Req::RecoveryRotate { password } => recovery_rotate(state, start, feed, cancel, &password),
        Req::AccountDelete { password } => account_delete(state, start, feed, cancel, &password),
        Req::Kit => kit(state, start, feed),
        Req::KitDone => kit_done(state, start, feed),
        Req::KitSave { path } => kit_save(state, start, feed, &path),
        Req::KeysRetry { choice } => keys_retry(state, start, feed, choice),
        Req::Passphrase => Ok(Reply::Passphrase(SyncPassphrase {
            words: passphrase::passphrase(),
        })),
        Req::ChallengeOpen => challenge_open(state, start),
        Req::PortalOpen => portal_open(state, start, feed),
        Req::CheckoutOpen => checkout_open(state, start, feed),
        Req::NoticeOpen { id } => notice_open(state, start, feed, &id),
        Req::Books => unreachable!("Books runs through its paced lane job"),
        Req::BookRemove { handle, password } => {
            book_remove(state, start, feed, cancel, &handle, &password)
        }
        Req::Notices => notices(state, start, feed),
        Req::NoticeDismiss { id } => notice_dismiss(start, feed, &id),
        Req::Sizes { root, git_dir } => sizes(start, feed, root.as_deref(), git_dir.as_deref()),
        Req::ReportContext => report_context(start, feed),
        Req::PublishAssertion => publish_assertion(state, start, feed),
        Req::NoteDeleteOn {
            account,
            session,
            seq,
        } => note_worker_day(start, &account, session, seq),
        #[cfg(test)]
        Req::HeldIds => Ok(Reply::HeldIds {
            challenge: state.challenge.as_ref().map(|held| held.id.clone()),
            ticket: state
                .recovering
                .as_ref()
                .map(|held| held.ticket.expose().to_owned()),
        }),
    }
}

fn no_randomness() -> IpcError {
    IpcError {
        kind: ErrorKind::Internal,
        message: "the system gave no randomness for the account".into(),
    }
}

fn kit_not_saved() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "the new kit was not saved".into(),
    }
}

fn keychain_unreadable() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "the keychain would not answer the read".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_credentials_rise_to_the_pin_and_stop_at_the_ceiling() {
        let pin = KdfParams {
            m: 131_072,
            t: 4,
            p: 4,
        };
        assert_eq!(
            fresh_kdf_for_pin(KDF_FLOOR, Some(&pin)),
            KdfParams {
                m: 131_072,
                t: 4,
                p: 4
            }
        );
        assert_eq!(fresh_kdf_for_pin(KDF_FLOOR, None), KDF_FLOOR);
        assert_eq!(fresh_kdf_for_pin(KDF_FLOOR, Some(&KDF_FLOOR)), KDF_FLOOR);
        let huge = KdfParams {
            m: u32::MAX,
            t: u32::MAX,
            p: 4,
        };
        assert_eq!(fresh_kdf_for_pin(huge, Some(&pin)), KDF_CEILING);
        assert_eq!(
            fresh_kdf_for_pin(huge, None),
            huge,
            "without a pin the floor stands as read"
        );
    }
}
