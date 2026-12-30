#![cfg_attr(not(test), warn(clippy::too_many_lines, clippy::cognitive_complexity))]

use std::path::Path;
use std::sync::Arc;

use kalem_sync_engine::engine::{
    Binding, DRIVE_BOUND, Done, Engine, Event, Io, PersistFailed, Refused, Status, Step, drive,
};
use kalem_sync_engine::gov::{Policy, SharedGovernor};
use kalem_sync_engine::local::Local;
use kalem_sync_engine::model::Millis;
use kalem_sync_engine::plan::{Ask, Config, opaque_set, opaque_set_keyless};
#[cfg(test)]
use kalem_sync_engine::remote::Fault;
use kalem_sync_engine::remote::{Caps, RemoteExec, RemoteOp, RemoteResult, Reply};
use kalem_sync_engine::shared::SplitMix64;
use kalem_sync_engine::state::SyncState;
use kalem_sync_engine::vault::VaultKeys;

use kalem_core::fs::ProjectFs;
use kalem_core::project::{Project, Shared};

fn log_timing(event: std::fmt::Arguments<'_>) {
    use std::sync::OnceLock;
    use std::time::Instant;

    static START: OnceLock<Instant> = OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis();
    kalem_core::log(&format!("sync timing +{ms}ms: {event}"));
}

fn hosted_governor() -> SharedGovernor {
    SharedGovernor::with_policy(Policy::Hosted).with_trace(log_timing)
}

pub const IS_STAGING: bool = cfg!(kalem_staging);

pub mod account;
#[cfg(test)]
pub(crate) mod account_tests;
pub mod bind;
#[cfg(test)]
mod bind_tests;
#[allow(dead_code)]
mod dir;
#[cfg(test)]
mod history_browse_tests;
#[allow(dead_code)]
mod hosted;
#[cfg(test)]
mod hosted_fake;
#[allow(dead_code)]
mod http;
#[allow(dead_code)]
pub mod keys;
#[allow(dead_code)]
mod live;
#[cfg(any(test, feature = "test-hooks"))]
#[cfg_attr(not(test), allow(dead_code))]
pub mod local;
#[cfg(not(any(test, feature = "test-hooks")))]
#[allow(dead_code)]
mod local;
#[allow(dead_code)]
mod open;
pub use open::open_legal;
mod passphrase;
#[cfg_attr(not(test), allow(dead_code))]
mod snapshot;
#[cfg(test)]
mod staging;
#[cfg(any(test, kalem_staging))]
mod staging_file;

#[cfg(target_os = "android")]
pub fn set_android_staging_dir(dir: std::path::PathBuf) {
    #[cfg(kalem_staging)]
    staging_file::set_android_fallback_dir(dir);
    #[cfg(not(kalem_staging))]
    let _ = dir;
}

pub fn preview(_identifier: &str) -> Option<kalem_core::model::SyncPreview> {
    #[cfg(kalem_staging)]
    if identity_available(_identifier) {
        return Some(staging_preview(runtime_available(_identifier)));
    }
    None
}

#[cfg(any(test, kalem_staging))]
fn staging_preview(ready: bool) -> kalem_core::model::SyncPreview {
    use kalem_core::model::{SyncPreview, SyncPreviewCopy};
    SyncPreview {
        ready,
        en: SyncPreviewCopy {
            pill: "Staging".into(),
            off: "Staging needs its header file, so Sync stays off.".into(),
            account: "This build uses the staging server, not your real Sync account.".into(),
        },
        id: SyncPreviewCopy {
            pill: "Staging".into(),
            off: "Staging perlu file header-nya, jadi Sync tetap mati.".into(),
            account: "Build ini memakai server staging, bukan akun Sync-mu yang asli.".into(),
        },
    }
}

pub const fn preview_build() -> bool {
    cfg!(kalem_staging)
}

fn identity_matches(identifier: &str, staging: bool) -> bool {
    identifier != "ink.kalem.staging-order" && staging == (identifier == keys::STAGING_IDENTIFIER)
}

pub fn identity_available(identifier: &str) -> bool {
    let ok = identity_matches(identifier, preview_build());
    if !ok {
        static LOG: std::sync::Once = std::sync::Once::new();
        LOG.call_once(|| kalem_core::log("sync: staging build identity mismatch; Sync stays off"));
    }
    ok
}

pub fn runtime_available(identifier: &str) -> bool {
    #[cfg(kalem_staging)]
    {
        identity_available(identifier) && staging_file::header().is_some()
    }
    #[cfg(not(kalem_staging))]
    {
        identity_available(identifier)
    }
}

#[cfg(test)]
#[test]
fn staging_identity_and_copy() {
    for (identifier, staging, allowed) in [
        ("ink.kalem", false, true),
        ("ink.kalem.updatetest", false, true),
        ("ink.kalem", true, false),
        ("ink.kalem.staging", false, false),
        ("ink.kalem.staging", true, true),
        ("ink.kalem.staging-order", false, false),
        ("ink.kalem.staging-order", true, false),
    ] {
        assert_eq!(identity_matches(identifier, staging), allowed);
    }
    let wrong = if preview_build() {
        "ink.kalem"
    } else {
        "ink.kalem.staging"
    };
    for _ in 0..2 {
        assert!(!runtime_available(wrong));
    }
    assert_eq!(
        kalem_core::captured_log()
            .iter()
            .filter(|line| line.as_str() == "sync: staging build identity mismatch; Sync stays off")
            .count(),
        1
    );
    let copy = staging_preview(false);
    assert!(!copy.ready);
    assert_eq!(copy.en.pill, "Staging");
    assert_eq!(copy.id.pill, "Staging");
    assert_eq!(
        copy.en.off,
        "Staging needs its header file, so Sync stays off."
    );
    assert_eq!(
        copy.id.off,
        "Staging perlu file header-nya, jadi Sync tetap mati."
    );
    assert_eq!(
        copy.en.account,
        "This build uses the staging server, not your real Sync account."
    );
    assert_eq!(
        copy.id.account,
        "Build ini memakai server staging, bukan akun Sync-mu yang asli."
    );
}
#[cfg(test)]
#[test]
fn core_log_capture_is_observable_across_crates() {
    let canary = "kalem-sync-shell-log-capture-canary";
    kalem_core::log(canary);
    assert!(
        kalem_core::captured_log().iter().any(|line| line == canary),
        "kalem_core::captured_log() must observe logs emitted into kalem-core"
    );
}

#[cfg(test)]
#[test]
fn kalem_client_and_core_versions_match_tauri_conf() {
    let conf_path = kalem_core::workspace_root().join("src-tauri/tauri.conf.json");
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&conf_path).unwrap()).unwrap();
    let expected = conf["version"].as_str().expect("tauri.conf.json version");
    assert_eq!(env!("CARGO_PKG_VERSION"), expected);
    let client = kalem_sync_engine::hosted::kalem_client(
        env!("CARGO_PKG_VERSION"),
        kalem_sync_engine::hosted::Platform::Linux,
    );
    assert!(
        client.starts_with(&format!("kalem/{expected} ")),
        "unexpected Kalem-Client header: {client}"
    );
    assert_eq!(
        kalem_core::research::net::user_agent(),
        format!("kalem/{expected} (web clip)")
    );
}

pub mod connectivity;
#[cfg(any(test, feature = "test-hooks"))]
pub mod history_capture;
#[cfg(not(any(test, feature = "test-hooks")))]
mod history_capture;
pub mod most_synced;
#[cfg(all(test, unix))]
mod settle_interleave_tests;
#[cfg(all(test, unix))]
mod settle_tests;
pub mod store;
#[cfg(any(test, feature = "test-hooks"))]
mod stub;
#[cfg(test)]
mod tests;
mod tls;
pub mod worker;
#[cfg(any(test, feature = "test-hooks"))]
pub mod worker_tests;

#[allow(unused_imports)]
pub use dir::{Dialect, DirRemote};
pub use local::FolderLocal;
#[allow(unused_imports)]
pub use local::id_line_ident;

#[cfg_attr(not(test), allow(dead_code))]
pub enum OpenError {
    Project(#[allow(dead_code)] kalem_core::Error),
    Refused(Refused),
}

impl std::fmt::Debug for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Project(_) => write!(f, "Project(..)"),
            Self::Refused(e) => write!(f, "Refused({e:?})"),
        }
    }
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Project(_) => write!(f, "the project did not open"),
            Self::Refused(e) => write!(f, "the engine refused the backend: {e}"),
        }
    }
}

impl std::error::Error for OpenError {}

#[cfg_attr(not(test), allow(dead_code))]
pub enum Next {
    Remote(RemoteOp),
    Ask(Ask),
    Wait(Option<Millis>),
}

#[cfg_attr(not(test), allow(dead_code))]
pub struct Driver<P> {
    observed_save: Option<kalem_core::model::SyncSaveStamp>,
    engine: Engine,
    local: FolderLocal,
    remote: Option<Box<dyn RemoteExec>>,
    gov: SharedGovernor,
    outstanding: Option<RemoteOp>,
    first_sync: bool,
    first_sync_rows: u64,
    allowance_topped: bool,
    persist: P,
    rng: SplitMix64,
    #[cfg(test)]
    book: Option<Project>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl<P> Driver<P>
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        shared: Arc<Shared>,
        state: SyncState,
        floor: u64,
        keys: VaultKeys,
        bind: Binding,
        cfg: Config,
        remote: Box<dyn RemoteExec>,
        gov: SharedGovernor,
        persist: P,
        rng_seed: u64,
    ) -> Result<Self, OpenError> {
        let caps = remote.caps();
        Self::build(
            shared,
            state,
            floor,
            keys,
            bind,
            cfg,
            caps,
            Some(remote),
            gov,
            persist,
            rng_seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_split(
        shared: Arc<Shared>,
        state: SyncState,
        floor: u64,
        keys: VaultKeys,
        bind: Binding,
        cfg: Config,
        caps: Caps,
        gov: SharedGovernor,
        persist: P,
        rng_seed: u64,
    ) -> Result<Self, OpenError> {
        Self::build(
            shared, state, floor, keys, bind, cfg, caps, None, gov, persist, rng_seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        shared: Arc<Shared>,
        state: SyncState,
        floor: u64,
        keys: VaultKeys,
        bind: Binding,
        cfg: Config,
        caps: Caps,
        remote: Option<Box<dyn RemoteExec>>,
        gov: SharedGovernor,
        persist: P,
        rng_seed: u64,
    ) -> Result<Self, OpenError> {
        let first_sync = bind.first_sync;
        let engine =
            Engine::new(state, floor, keys, bind, caps, cfg).map_err(OpenError::Refused)?;
        Ok(Self {
            observed_save: None,
            engine,
            local: FolderLocal::new(shared),
            remote,
            gov,
            outstanding: None,
            first_sync,
            first_sync_rows: 0,
            allowance_topped: false,
            persist,
            rng: SplitMix64::new(rng_seed),
            #[cfg(test)]
            book: None,
        })
    }

    pub fn step(&mut self, now: Millis) -> Step {
        self.drain_local(now);
        let remote: &mut dyn RemoteExec = self
            .remote
            .as_mut()
            .expect("step needs the owned remote; the split path drives next/finish")
            .as_mut();
        let mut gov = self.gov.lock();
        assert!(
            gov.policy() != Policy::Hosted,
            "step needs E2's policy; a hosted driver steps next/finish"
        );
        let rng = &mut self.rng;
        drive(
            &mut self.engine,
            now,
            &mut self.local,
            remote,
            &mut gov,
            &mut self.persist,
            &mut || rng.next_u64(),
        )
    }

    pub fn next(&mut self, now: Millis) -> Next {
        self.drain_local(now);
        let mut ran: u64 = 0;
        loop {
            let snapshot = {
                let Some(mut gov) = self.gov.lock_current() else {
                    return Next::Wait(None);
                };
                if self.engine.has_retry_tap() && gov.retry(now) {
                    self.engine.take_retry_tap();
                    self.engine.apply_retry();
                }
                gov.clone()
            };
            let staged = {
                let rng = &mut self.rng;
                self.engine.poll(now, &snapshot, &mut || rng.next_u64())
            };
            match staged {
                Step::Io(Io::Local(op)) => {
                    if ran >= DRIVE_BOUND {
                        return self.abort_to_wait(now);
                    }
                    #[cfg(test)]
                    self.engine.observe_local_apply(&op, &mut self.local);
                    let reply = self.local.exec(&op);
                    self.engine.finish(now, Done::Local(reply));
                    ran += 1;
                }
                Step::Persist { state, floor } => {
                    if ran >= DRIVE_BOUND {
                        return self.abort_to_wait(now);
                    }
                    let result = (self.persist)(&state, floor);
                    self.engine.finish(now, Done::Persisted(result));
                    ran += 1;
                }
                Step::Io(Io::Remote(op)) => {
                    self.outstanding = Some(op.clone());
                    return Next::Remote(op);
                }
                Step::Ask(ask) => return Next::Ask(ask),
                Step::Wait(until) => return Next::Wait(until),
            }
        }
    }

    fn abort_to_wait(&mut self, now: Millis) -> Next {
        self.engine.abort_round();
        let gov = self.gov.lock();
        Next::Wait(self.engine.wake(now, &gov))
    }

    #[cfg(test)]
    pub fn finish(&mut self, now: Millis, result: Result<Reply, Fault>) {
        self.finish_proven(now, result.into());
    }

    pub fn finish_proven(&mut self, now: Millis, response: RemoteResult) -> bool {
        self.finish_proven_logged(now, response, None)
    }

    pub(crate) fn finish_proven_logged(
        &mut self,
        now: Millis,
        response: RemoteResult,
        history_log: Option<crate::hosted::HistoryLog>,
    ) -> bool {
        let op = self
            .outstanding
            .take()
            .expect("finish answers the op next handed out");
        if self.first_sync && !self.allowance_topped {
            let (rows, last) = match &response.result {
                Ok(Reply::Listed { items, next, .. }) => (Some(items.len() as u64), next.is_none()),
                Ok(Reply::Changes { items, more, .. }) => (Some(items.len() as u64), !more),
                _ => (None, false),
            };
            if let Some(rows) = rows {
                self.first_sync_rows += rows;
                if last && let Some(mut gov) = self.gov.lock_current() {
                    gov.add_day_allowance(now, self.first_sync_rows);
                    self.allowance_topped = true;
                }
            }
        }
        let account_stamp = response.account_stamp;
        let judged = self.engine.judge_remote(response);
        if let Some(log) = history_log {
            log.end(judged.result());
        }
        if !matches!(
            judged.result(),
            Err(kalem_sync_engine::remote::Fault::MissingWriteEpoch)
        ) {
            self.gov.report_for_session(now, Some(op.lane()), |gov| {
                let rng = &mut self.rng;
                gov.report_judged(now, &op, &judged, &mut || rng.next_u64());
            });
        }
        self.drain_local(now);
        let accepted = self.engine.finish_judged(now, judged);
        if self.engine.take_bulk_grant()
            && let Some(mut gov) = self.gov.lock_current()
        {
            gov.add_day_allowance(now, 0);
        }
        if self.engine.take_quota_delete()
            && let Some(mut gov) = self.gov.lock_current()
        {
            gov.note_quota_delete(now, account_stamp);
        }
        accepted
    }

    fn drain_local(&mut self, now: Millis) {
        self.observed_save = Some(self.local.save_stamp());
        for event in self.local.drain() {
            self.engine.event(now, Event::Local(event));
        }
    }

    pub fn observed_save(&self) -> Option<kalem_core::model::SyncSaveStamp> {
        self.observed_save.clone()
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.engine.status(&self.gov.lock())
    }

    #[must_use]
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    fn live_work_due(&self, now: Millis) -> bool {
        self.engine.live_work_due(now, &self.gov.lock())
    }

    fn set_history_segments(&mut self, segments: store::HistorySegments) {
        self.local.history = Some(segments);
    }

    pub(crate) fn read_history_segment(&self, name: &str, size: u64) -> Option<Vec<u8>> {
        self.local.history.as_ref()?.read(name, size)
    }

    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    pub fn accept_first_sync(&mut self, answer: kalem_sync_engine::plan::FirstSyncAnswer) -> bool {
        self.engine.accept_first_sync(answer, &mut self.persist)
    }

    pub fn set_waker(&mut self, waker: local::Waker) {
        self.local.set_waker(waker);
    }

    #[cfg(test)]
    pub fn set_recorder(&mut self, recorder: local::LocalLogHandle) {
        self.local.set_recorder(recorder);
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn open_synced(
    fs: Arc<dyn ProjectFs>,
    root: &Path,
    state: &SyncState,
    keys: &VaultKeys,
) -> kalem_core::Result<Project> {
    let seed = opaque_set(state, keys);
    let idents = kalem_core::project::syncapply::ident_paths(state);
    Project::open_env_seeded(
        fs,
        root,
        &|k| std::env::var(k).ok(),
        cfg!(windows),
        seed,
        idents,
    )
}

pub fn open_synced_keyless(
    fs: Arc<dyn ProjectFs>,
    root: &Path,
    state: &SyncState,
) -> kalem_core::Result<Project> {
    let seed = opaque_set_keyless(state);
    let idents = kalem_core::project::syncapply::ident_paths(state);
    Project::open_env_seeded(
        fs,
        root,
        &|k| std::env::var(k).ok(),
        cfg!(windows),
        seed,
        idents,
    )
}

#[cfg(test)]
impl<P> Driver<P>
where
    P: FnMut(&[u8], u64) -> Result<(), PersistFailed>,
{
    #[allow(clippy::too_many_arguments)]
    pub fn open_at(
        root: &Path,
        state: SyncState,
        floor: u64,
        keys: VaultKeys,
        bind: Binding,
        cfg: Config,
        remote: Box<dyn RemoteExec>,
        gov: SharedGovernor,
        persist: P,
        rng_seed: u64,
    ) -> Result<Self, OpenError> {
        Self::open_at_with_fs(
            root,
            Arc::new(kalem_core::fs::fault::NoSyncFs),
            state,
            floor,
            keys,
            bind,
            cfg,
            remote,
            gov,
            persist,
            rng_seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_at_with_fs(
        root: &Path,
        fs: Arc<dyn ProjectFs>,
        state: SyncState,
        floor: u64,
        keys: VaultKeys,
        bind: Binding,
        cfg: Config,
        remote: Box<dyn RemoteExec>,
        gov: SharedGovernor,
        persist: P,
        rng_seed: u64,
    ) -> Result<Self, OpenError> {
        let project = open_synced(fs, root, &state, &keys).map_err(OpenError::Project)?;
        let mut driver = Self::open(
            project.shared(),
            state,
            floor,
            keys,
            bind,
            cfg,
            remote,
            gov,
            persist,
            rng_seed,
        )?;
        driver.book = Some(project);
        Ok(driver)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_split_at(
        root: &Path,
        state: SyncState,
        floor: u64,
        keys: VaultKeys,
        bind: Binding,
        cfg: Config,
        caps: Caps,
        gov: SharedGovernor,
        persist: P,
        rng_seed: u64,
    ) -> Result<Self, OpenError> {
        let project = open_synced(
            Arc::new(kalem_core::fs::fault::NoSyncFs),
            root,
            &state,
            &keys,
        )
        .map_err(OpenError::Project)?;
        let mut driver = Self::open_split(
            project.shared(),
            state,
            floor,
            keys,
            bind,
            cfg,
            caps,
            gov,
            persist,
            rng_seed,
        )?;
        driver.book = Some(project);
        Ok(driver)
    }

    #[must_use]
    pub fn project(&self) -> &Project {
        self.book.as_ref().expect("the test opened the book")
    }

    pub fn project_mut(&mut self) -> &mut Project {
        self.book.as_mut().expect("the test opened the book")
    }
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod driver_tests;
