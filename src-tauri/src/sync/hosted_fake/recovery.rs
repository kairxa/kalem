use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use kalem_sync_engine::gov::SharedGovernor;
use kalem_sync_engine::meta::ProjectMeta;
use kalem_sync_engine::model::Millis;
use kalem_sync_engine::remote::{Cond, RemoteExec, RemoteOp};

use super::{Fx, Method, account_key, project_key, timeouts};
use crate::core::error::ErrorKind;
use crate::core::fs::StdFs;
use crate::core::project::Project;
use crate::core::project::format::PROJECT_FILE;
use crate::core::sync_model::{SyncChoice, SyncEnable, SyncFetch, SyncKeys, SyncPause};
use crate::sync::hosted::{KProjectWrite, read_kproject, vaults_list, write_kproject};
use crate::sync::http::Http;
use crate::sync::keys::{
    MemorySecrets, SecretStore as _, account_key_user, encode_account_key, token_user,
};
use crate::sync::store::{self, Binding, SyncPaths};
use crate::sync::worker::{Handle, HostedDoors, Msg, OpenBook, Slot, Start, fresh_state};
use crate::sync::worker_tests::{StoreFs, fast_tuning, sign_in, wait_for};

const WAIT: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug)]
enum Boundary {
    Intent,
    Plan,
    CreateReply,
    SealReply,
    State,
    Binding,
}

struct RecoveryRig {
    fx: Rc<Fx>,
    token: Option<String>,
    key: kalem_sync_engine::crypto::secret::AccountKey,
    _data: tempfile::TempDir,
    paths: SyncPaths,
    fs: Arc<StoreFs>,
    slot: Slot,
    _folder: tempfile::TempDir,
    root: PathBuf,
    project_id: String,
    old_state: Vec<u8>,
    words: String,
    clock: Arc<AtomicU64>,
}

impl RecoveryRig {
    fn new(sealed_mismatch: bool) -> Option<Self> {
        let fx = Fx::setup(serde_json::json!({}))?;
        let data = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(data.path(), None);
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("current book");
        let mut project = Project::create(&root, "Current book").unwrap();
        let words = crate::sync::worker_tests::add_scene(
            &mut project,
            "The harbour",
            "A lantern lit the harbour.\n",
        );
        let project_id = project.shared().sync_book().0;
        project.close().unwrap();
        let key = account_key();
        let remote_project = if sealed_mismatch {
            "old-book"
        } else {
            &project_id
        };
        seal(&fx, &key, &fx.vault, remote_project);
        store::bind(
            &StdFs,
            &paths,
            fx.account_id(),
            &store::root_key(&root),
            Binding {
                rpid: fx.vault.clone(),
                project_id: if sealed_mismatch {
                    project_id.clone()
                } else {
                    "old-book".into()
                },
                off: false,
                settled: true,
                fetched: false,
                history: None,
                history_closed: Default::default(),
                extra: Default::default(),
            },
        )
        .unwrap();
        let mut old = fresh_state(store::device_id_from([1; 5]));
        old.lamport = 7;
        let state = old.to_json().into_bytes();
        store::write_vault(
            &StdFs,
            &paths.vault(fx.account_id(), &fx.vault).unwrap(),
            &state,
        )
        .unwrap();
        let clock = Arc::new(AtomicU64::new(fx.now.as_u64()));
        Some(Self {
            fx: Rc::new(fx),
            token: None,
            key,
            _data: data,
            paths,
            fs: Arc::new(StoreFs::default()),
            slot: Slot::default(),
            _folder: folder,
            root,
            project_id,
            old_state: state,
            words,
            clock,
        })
    }

    fn start(
        &self,
        hook: impl Fn(&kalem_sync_engine::hosted::Request, &kalem_sync_engine::hosted::Response) -> bool
        + Send
        + Sync
        + 'static,
    ) -> Arc<Handle> {
        self.start_with_doors(hook, |doors| Box::new(doors))
    }

    fn start_with_doors(
        &self,
        hook: impl Fn(&kalem_sync_engine::hosted::Request, &kalem_sync_engine::hosted::Response) -> bool
        + Send
        + Sync
        + 'static,
        wrap: impl FnOnce(HostedDoors) -> Box<dyn crate::sync::worker::Doors + Send>,
    ) -> Arc<Handle> {
        self.start_with_http(hook, |_| {}, wrap)
    }

    fn start_with_http(
        &self,
        hook: impl Fn(&kalem_sync_engine::hosted::Request, &kalem_sync_engine::hosted::Response) -> bool
        + Send
        + Sync
        + 'static,
        observe: impl Fn(&Http) + Send + Sync + 'static,
        wrap: impl FnOnce(HostedDoors) -> Box<dyn crate::sync::worker::Doors + Send>,
    ) -> Arc<Handle> {
        let secrets = Arc::new(MemorySecrets::new("recovery"));
        let account = self.fx.account_id();
        secrets
            .set(
                &token_user(account),
                self.token.as_deref().unwrap_or_else(|| self.fx.token()),
            )
            .unwrap();
        secrets
            .set(
                &account_key_user(account),
                &encode_account_key(self.key.expose()),
            )
            .unwrap();
        let base = self.fx.fake.base.clone();
        let hook = Arc::new(hook);
        let clock = self.clock.clone();
        let wall = self.clock.clone();
        let doors = HostedDoors::for_test(
            secrets,
            Box::new(move || {
                let http = Http::for_test(&base, timeouts());
                http.on_account_reply(hook.clone());
                observe(&http);
                http
            }),
        );
        let handle = self
            .slot
            .start(|| {
                Some(Start {
                    paths: self.paths.clone(),
                    doors: wrap(doors),
                    fs: self.fs.clone(),
                    emit: Arc::new(|_| {}),
                    clock: Arc::new(move || Millis::from_u64(clock.load(Ordering::SeqCst))),
                    wall: crate::sync::worker_tests::wall_of(Arc::new(move || {
                        Millis::from_u64(wall.load(Ordering::SeqCst))
                    })),
                    tuning: fast_tuning(),
                })
            })
            .unwrap();
        sign_in(&handle, account);
        handle
    }

    fn matching_binding(&self) {
        let binding = Binding {
            project_id: self.project_id.clone(),
            ..self.binding()
        };
        store::bind(
            &StdFs,
            &self.paths,
            self.fx.account_id(),
            &store::root_key(&self.root),
            binding,
        )
        .unwrap();
    }

    fn saved(&self) -> Option<store::Recovery> {
        store::read_recovery(
            &StdFs,
            &self.paths,
            self.fx.account_id(),
            &store::root_key(&self.root),
            &self.project_id,
        )
        .unwrap()
    }

    fn target(&self) -> String {
        let target = loop {
            let candidate = super::random_rpid().unwrap();
            if candidate > self.fx.vault {
                break candidate;
            }
        };
        crate::sync::hosted::vault_create(
            &self.fx.http,
            &self.fx.gov,
            self.fx.now,
            self.fx.token(),
            &target,
            &|| unreachable!(),
        )
        .unwrap();
        seal(&self.fx, &self.key, &target, &self.project_id);
        target
    }

    fn answer_join(&self, handle: &Handle, project: &Project) {
        assert!(wait_for(WAIT, || handle.snapshot().ask.is_some()));
        handle.answer_join_for_test(project.shared(), SyncChoice::Join, 1);
    }

    fn disable(&self, handle: &Handle, project: &Project) {
        let done = handle.snapshot().enable_done;
        handle.send(Msg::Disable {
            request: None,
            key: store::root_key(&self.root),
            shared: Some(project.shared()),
        });
        assert!(matches!(self.finish(handle, done), SyncEnable::Idle));
    }

    fn open(&self, handle: &Handle) -> Project {
        let (bound, project) = crate::sync::bind::open(handle, &self.root);
        let project = project.unwrap();
        crate::sync::bind::drive(
            handle,
            &project.shared(),
            &bound.expect("open has a Sync link"),
        );
        project
    }

    fn wrong(&self, handle: &Handle) -> Project {
        let project = self.open(handle);
        assert!(wait_for(WAIT, || {
            let snap = handle.snapshot();
            !snap.bound
                && snap.ask.is_none()
                && snap
                    .book
                    .is_some_and(|b| b.pause == Some(SyncPause::DifferentBook))
        }));
        project
    }

    fn enable(&self, handle: &Handle, project: &Project) -> u64 {
        let done = handle.snapshot().enable_done;
        let shared = project.shared();
        let (project_id, title) = shared.sync_book();
        handle.send(Msg::Enable {
            fresh_binding: false,
            allow_upload: true,
            request: None,
            key: store::root_key(&self.root),
            book: Some(OpenBook {
                shared,
                project_id,
                title,
            }),
        });
        done
    }

    fn finish(&self, handle: &Handle, previous: u64) -> SyncEnable {
        assert!(wait_for(WAIT, || handle.snapshot().enable_done > previous));
        handle.snapshot().enable
    }

    fn binding(&self) -> Binding {
        store::binding_of(
            &StdFs,
            &self.paths,
            self.fx.account_id(),
            &store::root_key(&self.root),
        )
        .unwrap()
        .unwrap()
    }

    fn rows(&self) -> Vec<crate::sync::hosted::VaultRow> {
        vaults_list(&self.fx.http, &self.fx.gov, self.fx.now, self.fx.token()).unwrap()
    }

    fn meta(&self, rpid: &str) -> Option<ProjectMeta> {
        read_kproject(
            &self.fx.http,
            &self.fx.gov,
            self.fx.now,
            rpid,
            self.fx.token(),
            &self.key,
        )
        .unwrap()
    }

    fn reserved(&self) -> String {
        let rows = self.rows();
        assert_eq!(rows.len(), 2);
        rows.into_iter()
            .find(|row| row.id != self.fx.vault)
            .unwrap()
            .id
    }

    fn assert_old(&self, row: &crate::sync::hosted::VaultRow) {
        assert_eq!(
            &self
                .rows()
                .into_iter()
                .find(|r| r.id == self.fx.vault)
                .unwrap(),
            row
        );
        let path = self
            .paths
            .vault(self.fx.account_id(), &self.fx.vault)
            .unwrap();
        assert_eq!(std::fs::read(path).unwrap(), self.old_state);
    }

    fn assert_reopen(&self, handle: &Handle, project: Project, rpid: &str, saw_state: bool) {
        assert_eq!(self.binding().rpid, rpid);
        assert!(!handle.snapshot().bound, "the old open was not driven");
        assert!(handle.drain(&project.shared()));
        project.close().unwrap();
        self.assert_open(handle, rpid, saw_state);
    }

    fn assert_open(&self, handle: &Handle, rpid: &str, saw_state: bool) {
        let (bound, opened) = crate::sync::bind::open(handle, &self.root);
        let bound = bound.unwrap();
        assert_eq!(bound.bound.binding.rpid, rpid);
        assert_eq!(bound.saw_state, saw_state);
        let fresh = opened.unwrap();
        crate::sync::bind::drive(handle, &fresh.shared(), &bound);
        assert!(wait_for(WAIT, || handle.snapshot().bound
            && fresh.shared().syncs_through_kalem()));
        assert_eq!(fresh.shared().sync_book().0, self.project_id);
        assert_eq!(
            fresh.doc_read(&self.words).unwrap().body,
            "A lantern lit the harbour.\n"
        );
        assert!(
            store::read_recovery(
                &StdFs,
                &self.paths,
                self.fx.account_id(),
                &store::root_key(&self.root),
                &self.project_id
            )
            .unwrap()
            .is_none()
        );
        self.slot.shutdown();
    }
}

fn seal(
    fx: &Fx,
    key: &kalem_sync_engine::crypto::secret::AccountKey,
    rpid: &str,
    project_id: &str,
) {
    assert!(matches!(
        write_kproject(
            &fx.http,
            &fx.gov,
            fx.now,
            rpid,
            fx.token(),
            key,
            &ProjectMeta {
                pk: project_key(),
                project_id: project_id.to_owned(),
                title: "Synced copy".into(),
            },
            &Cond::IfNoneMatchAny
        )
        .unwrap(),
        KProjectWrite::Created
    ));
}

fn replay_create(boundary: Boundary) {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let struck = Arc::new(AtomicBool::new(false));
    let noted = struck.clone();
    let first = rig.start(move |req, res| {
        if req.method() != Method::Put || res.status() != 201 {
            return false;
        }
        let hit = match boundary {
            Boundary::CreateReply => !req.path().contains("/o/"),
            Boundary::SealReply => req.path().ends_with("/o/k/project"),
            _ => false,
        };
        hit && !noted.swap(true, Ordering::SeqCst)
    });
    let open = rig.wrong(&first);
    if matches!(boundary, Boundary::State | Boundary::Binding) {
        let noted = struck.clone();
        rig.fs.crash_at(Box::new(move |path| {
            let name = path.file_name().unwrap().to_string_lossy();
            let hit = match boundary {
                Boundary::State => name.len() == 31 && name.ends_with(".json"),
                Boundary::Binding => name == "bindings.json",
                _ => false,
            };
            if hit {
                noted.store(true, Ordering::SeqCst);
            }
            hit
        }));
    }
    let done = rig.enable(&first, &open);
    assert!(
        wait_for(WAIT, || struck.load(Ordering::SeqCst)),
        "{boundary:?}"
    );
    if matches!(boundary, Boundary::CreateReply | Boundary::SealReply) {
        assert!(matches!(
            rig.finish(&first, done),
            SyncEnable::Failed { .. }
        ));
    }
    rig.slot.shutdown();
    open.close().unwrap();
    let reserved = rig.reserved();
    let before = rig.meta(&reserved);
    assert_eq!(before.is_some(), !matches!(boundary, Boundary::CreateReply));
    assert_eq!(
        rig.binding().rpid == reserved,
        matches!(boundary, Boundary::Binding)
    );
    rig.assert_old(&old);

    let fresh = rig.start(|_, _| false);
    if matches!(boundary, Boundary::Binding) {
        let (bound, open) = crate::sync::bind::open(&fresh, &rig.root);
        let bound = bound.unwrap();
        assert!(bound.saw_state);
        assert_eq!(bound.bound.binding.rpid, reserved);
        rig.assert_reopen(&fresh, open.unwrap(), &reserved, true);
    } else {
        let open = rig.wrong(&fresh);
        assert!(matches!(
            rig.finish(&fresh, rig.enable(&fresh, &open)),
            SyncEnable::Reopen
        ));
        assert_eq!(rig.reserved(), reserved);
        let after = rig.meta(&reserved).unwrap();
        assert_eq!(after.project_id, rig.project_id);
        if let Some(before) = before {
            assert_eq!(before.pk.expose(), after.pk.expose());
        }
        rig.assert_reopen(&fresh, open, &reserved, true);
    }
    assert_eq!(rig.reserved(), reserved);
    rig.assert_old(&old);
}

#[test]
fn recovery_replays_create_and_seal_replies_lost_after_the_server_wrote() {
    replay_create(Boundary::CreateReply);
    replay_create(Boundary::SealReply);
}

#[test]
fn replay_checks_the_reserved_project_key_before_binding() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let first = rig.start(|req, res| {
        req.method() == Method::Put && res.status() == 201 && !req.path().contains("/o/")
    });
    let open = rig.wrong(&first);
    assert!(matches!(
        rig.finish(&first, rig.enable(&first, &open)),
        SyncEnable::Failed { .. }
    ));
    rig.slot.shutdown();
    open.close().unwrap();
    let reserved = rig.reserved();
    assert!(rig.meta(&reserved).is_none());
    seal(&rig.fx, &rig.key, &reserved, &rig.project_id);

    let fresh = rig.start(|_, _| false);
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Failed {
            error: crate::core::IpcError {
                kind: crate::core::error::ErrorKind::Conflict,
                ..
            }
        }
    ));
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    assert_eq!(rig.reserved(), reserved);
    assert!(!fresh.snapshot().bound);
    rig.assert_old(&old);
    rig.slot.shutdown();
    open.close().unwrap();
}

#[test]
fn recovery_replays_a_crash_after_writing_state_or_binding() {
    replay_create(Boundary::State);
    replay_create(Boundary::Binding);
}

#[test]
fn recovery_replays_a_claim_after_retiring_state_before_binding() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let target = rig.target();
    let stale = store::root_key(&rig.root.with_file_name("gone book"));
    let account = rig.fx.account_id();
    store::bind(
        &StdFs,
        &rig.paths,
        account,
        &stale,
        Binding {
            rpid: target.clone(),
            project_id: rig.project_id.clone(),
            off: false,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();
    let path = rig.paths.vault(account, &target).unwrap();
    let mut other_state = fresh_state(store::device_id_from([2; 5]));
    other_state.lamport = 3;
    let old_target = other_state.to_json().into_bytes();
    store::write_vault(&StdFs, &path, &old_target).unwrap();

    let first = rig.start(|_, _| false);
    let open = rig.wrong(&first);
    assert!(matches!(
        rig.finish(&first, rig.enable(&first, &open)),
        SyncEnable::Idle
    ));
    let retired = Arc::new(std::sync::Mutex::new(None));
    let recorded = retired.clone();
    rig.fs.crash_at(Box::new(move |path| {
        if path.to_string_lossy().contains(".retired-") {
            *recorded.lock().unwrap() = Some(path.to_owned());
            true
        } else {
            false
        }
    }));
    first.answer_join_for_test(open.shared(), SyncChoice::Join, 1);
    assert!(wait_for(WAIT, || retired.lock().unwrap().is_some()));
    rig.slot.shutdown();
    open.close().unwrap();
    let retired = retired.lock().unwrap().take().unwrap();
    assert_eq!(std::fs::read(&retired).unwrap(), old_target);
    assert!(!path.exists());
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    assert!(
        store::binding_of(&StdFs, &rig.paths, account, &stale)
            .unwrap()
            .is_none()
    );

    let fresh = rig.start(|_, _| false);
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Reopen
    ));
    assert!(
        fresh.snapshot().ask.is_none(),
        "the earlier join answer stands"
    );
    assert_eq!(rig.reserved(), target);
    assert_eq!(std::fs::read(retired).unwrap(), old_target);
    assert!(!path.exists());
    assert_eq!(rig.meta(&target).unwrap().project_id, rig.project_id);
    assert!(fresh.drain(&open.shared()));
    open.close().unwrap();
    rig.fs.block_recovery_cleanup(true);
    let blocked = rig.open(&fresh);
    assert!(wait_for(WAIT, || rig.fs.tried_recovery_cleanup()));
    assert!(!wait_for(Duration::from_millis(300), || fresh
        .snapshot()
        .book
        .is_some_and(|book| book.keys == SyncKeys::Ok)));
    assert!(
        !path.exists(),
        "an unretired claim leaves the target state absent"
    );
    rig.slot.shutdown();
    blocked.close().unwrap();
    rig.fs.block_recovery_cleanup(false);
    let fresh = rig.start(|_, _| false);
    rig.assert_open(&fresh, &target, false);
    rig.assert_old(&old);
}

#[test]
fn sealed_mismatch_stays_excluded_on_a_fresh_open() {
    let Some(rig) = RecoveryRig::new(true) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let first = rig.start(|_, _| false);
    let open = rig.wrong(&first);
    rig.slot.shutdown();
    open.close().unwrap();

    let fresh = rig.start(|_, _| false);
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Reopen
    ));
    let rpid = rig.reserved();
    rig.slot.shutdown();
    let fresh = rig.start(|_, _| false);
    rig.assert_reopen(&fresh, open, &rpid, true);
    rig.assert_old(&old);
}

fn return_to_context(switch_account: bool) {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let (reached, heard) = mpsc::channel();
    let (resume, paused) = mpsc::channel();
    let paused = std::sync::Mutex::new(paused);
    let first = rig.start(move |req, res| {
        if req.method() == Method::Put && res.status() == 201 && !req.path().contains("/o/") {
            reached.send(()).unwrap();
            paused.lock().unwrap().recv_timeout(WAIT).unwrap();
        }
        false
    });
    let open = rig.wrong(&first);
    let done = rig.enable(&first, &open);
    heard.recv_timeout(WAIT).unwrap();
    if switch_account {
        first.signed_in(
            "other-account",
            "other-device",
            SharedGovernor::with_policy(super::Policy::Hosted),
        );
    } else {
        let (done, _drained) = mpsc::channel();
        first.send(Msg::Close {
            shared: open.shared(),
            deadline: Instant::now() + WAIT,
            done,
        });
    }
    resume.send(()).unwrap();
    assert!(matches!(
        rig.finish(&first, done),
        SyncEnable::Failed { .. }
    ));
    let reserved = rig.reserved();
    assert!(rig.meta(&reserved).is_none());
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    rig.assert_old(&old);
    rig.slot.shutdown();
    open.close().unwrap();

    let fresh = rig.start(|_, _| false);
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Reopen
    ));
    assert_eq!(rig.reserved(), reserved);
    rig.assert_reopen(&fresh, open, &reserved, true);
    rig.assert_old(&old);
}

#[test]
fn book_and_account_switches_end_recovery_until_the_context_returns() {
    return_to_context(false);
    return_to_context(true);
}

#[test]
fn a_live_wrong_book_must_reopen_before_the_replacement_drives() {
    let Some(mut rig) = RecoveryRig::new(false) else {
        return;
    };
    let (tmp, _, other, _) = crate::sync::worker_tests::book("Replacement");
    let replacement = std::fs::read(other.root().join(PROJECT_FILE)).unwrap();
    let previous = rig.project_id.clone();
    rig.project_id = other.shared().sync_book().0;
    let path = rig.paths.vault(rig.fx.account_id(), &rig.fx.vault).unwrap();
    let mut binding = rig.binding();
    binding.project_id = previous;
    store::bind(
        &StdFs,
        &rig.paths,
        rig.fx.account_id(),
        &store::root_key(&rig.root),
        binding,
    )
    .unwrap();
    let handle = rig.start(|_, _| false);
    let mut open = rig.open(&handle);
    open.start_watching(Arc::new(|_| {}));
    assert!(wait_for(WAIT, || handle
        .snapshot()
        .book
        .is_some_and(|b| b.last_settled.is_some())));
    let old = rig.rows().pop().unwrap();
    std::fs::write(rig.root.join(PROJECT_FILE), replacement).unwrap();
    assert!(wait_for(WAIT, || open.shared().sync_book().0 == rig.project_id));
    rig.clock.fetch_add(600_000, Ordering::SeqCst);
    handle.send(Msg::Wake);
    assert!(wait_for(WAIT, || {
        let snap = handle.snapshot();
        snap.bound
            && snap
                .book
                .is_some_and(|b| b.pause == Some(SyncPause::DifferentBook))
    }));
    rig.old_state = std::fs::read(path).unwrap();
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Reopen
    ));
    let reserved = rig.reserved();
    assert_eq!(rig.meta(&reserved).unwrap().project_id, rig.project_id);
    assert!(wait_for(WAIT, || handle.driven_books() == 0));

    assert!(handle.drain(&open.shared()));
    let yaml = rig.root.join(PROJECT_FILE);
    let valid = std::fs::read(&yaml).unwrap();
    std::fs::write(&yaml, "[unterminated").unwrap();
    let (bound, failed) = crate::sync::bind::open(&handle, &rig.root);
    assert!(failed.is_err());
    crate::sync::bind::redrive(&handle, &open.shared(), &bound.unwrap());
    std::fs::write(&yaml, valid).unwrap();
    assert!(!wait_for(Duration::from_millis(300), || handle
        .driven_books()
        != 0));
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Reopen
    ));
    rig.assert_reopen(&handle, open, &reserved, true);
    rig.assert_old(&old);
    drop(tmp);
}

#[test]
fn restoring_a_live_book_keeps_its_original_vault() {
    for turn_off in [false, true] {
        let Some(rig) = RecoveryRig::new(false) else {
            return;
        };
        rig.matching_binding();
        let handle = rig.start(|_, _| false);
        let mut open = rig.open(&handle);
        open.start_watching(Arc::new(|_| {}));
        assert!(wait_for(WAIT, || handle
            .snapshot()
            .book
            .is_some_and(|b| b.last_settled.is_some())));
        let yaml = rig.root.join(PROJECT_FILE);
        let original = std::fs::read(&yaml).unwrap();
        let (_temp, _, other, _) = crate::sync::worker_tests::book("Replacement");
        let replacement = std::fs::read(other.root().join(PROJECT_FILE)).unwrap();
        std::fs::write(&yaml, replacement).unwrap();
        assert!(wait_for(WAIT, || open.shared().sync_book().0
            == other.shared().sync_book().0));
        rig.clock.fetch_add(600_000, Ordering::SeqCst);
        handle.send(Msg::Wake);
        assert!(wait_for(WAIT, || handle
            .snapshot()
            .book
            .is_some_and(|b| b.pause == Some(SyncPause::DifferentBook))));
        if turn_off {
            rig.disable(&handle, &open);
            assert!(wait_for(WAIT, || handle.driven_books() == 0));
        }
        std::fs::write(&yaml, original).unwrap();
        assert!(wait_for(WAIT, || open.shared().sync_book().0 == rig.project_id));
        assert!(matches!(
            rig.finish(&handle, rig.enable(&handle, &open)),
            SyncEnable::Reopen
        ));
        assert_eq!(rig.rows().len(), 1);
        assert_eq!(rig.binding().rpid, rig.fx.vault);
        assert!(rig.saved().is_none());
        assert!(handle.drain(&open.shared()));
        open.close().unwrap();
        let reopened = rig.open(&handle);
        assert!(wait_for(WAIT, || handle
            .snapshot()
            .book
            .is_some_and(|b| b.pause.is_none())
            && reopened.shared().syncs_through_kalem()));
        rig.slot.shutdown();
    }
}

#[test]
fn fetch_relinks_a_root_and_clears_its_saved_recovery() {
    let Some(rig) = RecoveryRig::new(true) else {
        return;
    };
    let target = rig.target();
    use kalem_sync_engine::crypto::derive::{blob_key, content_key, ident_key, name_key};
    let meta = rig.meta(&target).unwrap();
    let keys = kalem_sync_engine::vault::VaultKeys {
        rpid: target.clone(),
        content: content_key(&meta.pk),
        name: name_key(&meta.pk),
        blob: blob_key(&meta.pk),
        ident: ident_key(&meta.pk),
    };
    let yaml = std::fs::read(rig.root.join(PROJECT_FILE)).unwrap();
    let (key, body) = super::sealed_file(&keys, PROJECT_FILE, &yaml);
    let mut remote = crate::sync::hosted::HostedRemote::bind(
        &rig.fx.http,
        &rig.fx.gov,
        target.clone(),
        rig.fx.token(),
        rig.fx.now,
    );
    let epoch = remote
        .exec_proven(&RemoteOp::List {
            prefix: kalem_sync_engine::remote::Prefix::F,
            after: None,
        })
        .epoch
        .expect("the target vault provides its epoch");
    remote
        .exec(&RemoteOp::Put {
            epoch: Some(epoch),
            key,
            cond: Cond::IfNoneMatchAny,
            body,
        })
        .unwrap();

    let handle = rig.start(|_, _| false);
    let open = rig.wrong(&handle);
    assert!(rig.saved().is_some());
    assert!(handle.drain(&open.shared()));
    open.close().unwrap();
    std::fs::rename(&rig.root, rig.root.with_file_name("previous folder")).unwrap();
    handle.send(Msg::FetchBook {
        book: Some((rig.fx.account_id().to_owned(), target.clone())),
        folder: rig.root.to_str().unwrap().to_owned(),
    });
    assert!(wait_for(WAIT, || handle.snapshot().fetch_done == 1));
    let fetch = handle.snapshot().fetch;
    assert!(matches!(fetch, SyncFetch::Ready { .. }), "{fetch:?}");
    assert_eq!(rig.binding().rpid, target);
    assert!(
        rig.saved().is_none(),
        "fetch clears the plan before reopening"
    );
    let open = rig.open(&handle);
    assert!(wait_for(WAIT, || open.shared().syncs_through_kalem()));
    rig.disable(&handle, &open);
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Idle
    ));
    assert_eq!(rig.binding().rpid, target);
    assert_eq!(rig.rows().len(), 2);
    rig.slot.shutdown();
}

#[test]
fn a_deleted_saved_claim_returns_to_discovery() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let target = rig.target();
    let fail = Arc::new(AtomicBool::new(false));
    let armed = Arc::clone(&fail);
    let path = format!("/vaults/{target}/o/k/project");
    let handle = rig.start(move |req, res| {
        req.method() == Method::Get
            && req.path().ends_with(&path)
            && res.status() == 200
            && armed.swap(false, Ordering::SeqCst)
    });
    let open = rig.wrong(&handle);
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Idle
    ));
    fail.store(true, Ordering::SeqCst);
    rig.answer_join(&handle, &open);
    assert!(wait_for(WAIT, || matches!(
        handle.snapshot().enable,
        SyncEnable::Failed { .. }
    )));
    assert!(
        matches!(rig.saved().unwrap().target, Some(store::RecoveryTarget::Claim { rpid, .. }) if rpid == target)
    );
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    assert!(matches!(
        crate::sync::hosted::vault_delete(
            &rig.fx.http,
            &rig.fx.gov,
            rig.fx.now,
            rig.fx.token(),
            &target,
            &rig.fx.auth
        )
        .unwrap(),
        crate::sync::hosted::VaultDeleteOut::PurgeOn(_)
    ));
    assert!(rig.meta(&target).is_none());
    rig.slot.shutdown();
    open.close().unwrap();

    let fresh = rig.start(|_, _| false);
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Reopen
    ));
    let replacement = rig.reserved();
    assert_ne!(replacement, target);
    assert_eq!(rig.meta(&replacement).unwrap().project_id, rig.project_id);
    rig.assert_reopen(&fresh, open, &replacement, true);
    rig.assert_old(&old);
}

#[test]
fn discovery_cannot_offer_the_excluded_vault() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let handle = rig.start_with_doors(
        |_, _| false,
        |doors| {
            Box::new(super::two_profile::RecordingDoors::reporting_excluded(
                doors,
            ))
        },
    );
    let open = rig.wrong(&handle);
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Failed { .. }
    ));
    assert!(handle.snapshot().ask.is_none());
    assert!(rig.saved().is_none());
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    assert_eq!(rig.rows().len(), 1);
    rig.assert_old(&old);
    rig.slot.shutdown();
}

#[test]
fn a_join_answer_cannot_claim_the_excluded_vault() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    rig.target();
    let handle = rig.start(|_, _| false);
    let open = rig.wrong(&handle);
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Idle
    ));
    assert!(wait_for(WAIT, || handle.snapshot().ask.is_some()));
    handle.send(Msg::SetJoinTargetForTest(rig.fx.vault.clone()));
    rig.answer_join(&handle, &open);
    assert!(wait_for(WAIT, || matches!(
        handle.snapshot().enable,
        SyncEnable::Failed { .. }
    )));
    assert!(
        rig.saved().unwrap().target.is_none(),
        "the excluded claim was rejected before a plan was saved"
    );
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    assert_eq!(rig.rows().len(), 2);
    rig.assert_old(&old);
    rig.slot.shutdown();
}

fn hold_first_seal_read(rig: &RecoveryRig) -> (Arc<Handle>, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (reached, receipt) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let paused = std::sync::Mutex::new(paused);
    let once = AtomicBool::new(true);
    let handle = rig.start(move |req, res| {
        if req.method() == Method::Get
            && req.path().ends_with("/o/k/project")
            && res.status() == 200
            && once.swap(false, Ordering::SeqCst)
        {
            reached.send(()).unwrap();
            paused.lock().unwrap().recv_timeout(WAIT).unwrap();
        }
        false
    });
    (handle, receipt, release)
}

#[test]
fn a_briefly_unreadable_project_waits_for_the_next_focus() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    rig.matching_binding();
    let (handle, receipt, release) = hold_first_seal_read(&rig);
    let _open = rig.open(&handle);
    receipt.recv_timeout(WAIT).unwrap();
    let yaml = rig.root.join(PROJECT_FILE);
    let backup = rig.root.join("saved project");
    std::fs::rename(&yaml, &backup).unwrap();
    let done = handle.snapshot().enable_done;
    handle.send(Msg::Disable {
        request: None,
        key: store::root_key(&rig.root.with_file_name("other folder")),
        shared: None,
    });
    release.send(()).unwrap();
    assert!(matches!(rig.finish(&handle, done), SyncEnable::Idle));
    assert!(
        handle
            .snapshot()
            .book
            .is_some_and(|book| book.keys == SyncKeys::Waiting)
    );
    std::fs::rename(backup, yaml).unwrap();
    handle.send(Msg::Focus);
    assert!(wait_for(WAIT, || handle
        .snapshot()
        .book
        .is_some_and(|book| book.keys == SyncKeys::Ok)));
    rig.slot.shutdown();
}

#[test]
fn queued_ordinary_enable_reports_which_book_changed() {
    for (event, expected) in [
        ("own close", Some(ErrorKind::NoProject)),
        ("other close", None),
        ("own deletion", Some(ErrorKind::NotFound)),
        ("other deletion", None),
    ] {
        let Some(rig) = RecoveryRig::new(false) else {
            return;
        };
        rig.matching_binding();
        let (handle, receipt, release) = hold_first_seal_read(&rig);
        let open = rig.open(&handle);
        receipt.recv_timeout(WAIT).unwrap();
        let done = rig.enable(&handle, &open);
        let (_temp, _, other, _) = crate::sync::worker_tests::book("Other book");
        if event.ends_with("close") {
            let (done, _drained) = mpsc::channel();
            handle.send(Msg::Close {
                shared: if event.starts_with("own") {
                    open.shared()
                } else {
                    other.shared()
                },
                deadline: Instant::now() + WAIT,
                done,
            });
        } else {
            handle.send(Msg::VaultGone {
                account: rig.fx.account_id().to_owned(),
                rpid: if event.starts_with("own") {
                    rig.fx.vault.clone()
                } else {
                    super::random_rpid().unwrap()
                },
            });
        }
        release.send(()).unwrap();
        let outcome = rig.finish(&handle, done);
        match (expected, outcome) {
            (None, SyncEnable::Idle) => {}
            (Some(kind), SyncEnable::Failed { error }) => assert_eq!(error.kind, kind, "{event}"),
            (_, other) => panic!("{event}: {other:?}"),
        }
        assert_eq!(rig.rows().len(), 1);
        rig.slot.shutdown();
    }
}

#[test]
fn a_damaged_plan_is_moved_aside_and_the_book_can_open() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    rig.matching_binding();
    let account = rig.fx.account_id();
    store::save_recovery(
        &StdFs,
        &rig.paths,
        account,
        &store::root_key(&rig.root),
        &rig.project_id,
        &store::Recovery {
            excluded: rig.fx.vault.clone(),
            previous: Some(rig.binding()),
            target: None,
            fresh_binding: false,
        },
    )
    .unwrap();
    let folder = rig.paths.account(account).unwrap();
    let plan = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("recovery-")
        })
        .unwrap();
    std::fs::write(&plan, b"broken plan").unwrap();

    let handle = rig.start(|_, _| false);
    let open = rig.wrong(&handle);
    assert!(!plan.exists());
    let aside = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .contains(".unreadable-")
        })
        .unwrap();
    assert_eq!(std::fs::read(aside).unwrap(), b"broken plan");
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Reopen
    ));
    assert_eq!(rig.rows().len(), 1);
    rig.assert_reopen(&handle, open, &rig.fx.vault, true);
}

#[test]
fn an_unbound_root_is_not_trapped_by_a_saved_recovery() {
    for reopen in [false, true] {
        let Some(rig) = RecoveryRig::new(true) else {
            return;
        };
        let handle = rig.start(|_, _| false);
        let mut open = rig.wrong(&handle);
        assert!(rig.saved().is_some());
        let key = store::root_key(&rig.root);
        store::unbind(&StdFs, &rig.paths, rig.fx.account_id(), &key).unwrap();
        if reopen {
            assert!(handle.drain(&open.shared()));
            open.close().unwrap();
            let (bound, plain) = crate::sync::bind::open(&handle, &rig.root);
            assert!(bound.is_none());
            open = plain.unwrap();
            assert!(wait_for(WAIT, || rig.saved().is_none()));
        }
        assert!(matches!(
            rig.finish(&handle, rig.enable(&handle, &open)),
            SyncEnable::Idle
        ));
        assert!(rig.saved().is_none());
        assert_eq!(rig.binding().rpid, rig.reserved());
        rig.slot.shutdown();
    }
}

#[test]
fn opening_a_relinked_book_clears_its_plan_even_with_sync_off() {
    let Some(rig) = RecoveryRig::new(true) else {
        return;
    };
    let target = rig.target();
    let handle = rig.start(|_, _| false);
    let open = rig.wrong(&handle);
    assert!(rig.saved().is_some());
    assert!(handle.drain(&open.shared()));
    open.close().unwrap();
    store::bind(
        &StdFs,
        &rig.paths,
        rig.fx.account_id(),
        &store::root_key(&rig.root),
        Binding {
            rpid: target.clone(),
            project_id: rig.project_id.clone(),
            off: true,
            settled: true,
            fetched: false,
            history: None,
            history_closed: Default::default(),
            extra: Default::default(),
        },
    )
    .unwrap();

    let open = rig.open(&handle);
    let decision = open.snapshot().unwrap().open.unwrap();
    assert_eq!(decision.binding, crate::core::model::OpenBinding::Off);
    assert!(wait_for(WAIT, || rig.saved().is_none()));
    assert_eq!(handle.driven_books(), 0);
    assert!(matches!(
        rig.finish(&handle, rig.enable(&handle, &open)),
        SyncEnable::Idle
    ));
    assert_eq!(rig.binding().rpid, target);
    assert!(!rig.binding().off);
    assert_eq!(open.snapshot().unwrap().open.unwrap(), decision);
    let (_, reopened) = crate::sync::bind::open(&handle, &rig.root);
    let next = reopened.unwrap().snapshot().unwrap().open.unwrap();
    assert_ne!(next.instance, decision.instance);
    assert_eq!(next.binding, crate::core::model::OpenBinding::MatchingOn);
    assert_eq!(rig.rows().len(), 2);
    rig.slot.shutdown();
}

#[test]
fn root_warning_fixtures_use_the_binding_seen_by_a_real_open() {
    use crate::core::model::OpenBinding;

    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/contract/conflict-open.json"
    ))
    .unwrap();
    let handle = rig.start(|_, _| false);
    let key = store::root_key(&rig.root);
    let mut binding = rig.binding();
    std::fs::write(rig.root.join(".owncloudsync.log"), "").unwrap();
    let tool =
        crate::core::project::syncroot::detect_tool(&StdFs, &rig.root, &|_| None, &[], false);
    for (case, state) in [
        ("root-open-other", OpenBinding::Mismatched),
        ("root-open-off", OpenBinding::Off),
        ("root-open-delayed", OpenBinding::Off),
        ("root-open-on", OpenBinding::MatchingOn),
    ] {
        if state != OpenBinding::Mismatched {
            binding.project_id = rig.project_id.clone();
        }
        binding.off = state == OpenBinding::Off;
        store::bind(
            &StdFs,
            &rig.paths,
            rig.fx.account_id(),
            &key,
            binding.clone(),
        )
        .unwrap();
        let (_, project) = crate::sync::bind::open(&handle, &rig.root);
        let open = project.unwrap();
        let captured = open.snapshot().unwrap().open.unwrap();
        assert_eq!(captured.binding, state, "{case}");
        assert_eq!(
            serde_json::to_value(captured.binding).unwrap(),
            fixtures["roots"][case]["binding"],
            "{case}"
        );
        assert_eq!(
            serde_json::to_value(tool).unwrap(),
            fixtures["roots"][case]["tool"],
            "{case}"
        );
        open.close().unwrap();
    }
    store::unbind(&StdFs, &rig.paths, rig.fx.account_id(), &key).unwrap();
    let (bound, open) = crate::sync::bind::open(&handle, &rig.root);
    assert!(bound.is_none());
    assert_eq!(
        open.unwrap().snapshot().unwrap().open.unwrap().binding,
        OpenBinding::Unknown
    );
    rig.slot.shutdown();
}

fn damage_history(rig: &RecoveryRig) {
    let reply = super::put_history(
        &rig.fx,
        &rig.fx.vault,
        &rig.fx.epoch,
        "h/abcdefgh/0000000000001",
        b"unreadable History head",
        "*",
        None,
    );
    assert_eq!(reply.status(), 201);
}

impl RecoveryRig {
    fn damaged_open(&self, handle: &Handle) -> Project {
        use crate::core::sync_model::SyncHistoryWait;
        let project = self.open(handle);
        assert!(wait_for(WAIT, || handle.snapshot().book.is_some_and(
            |book| {
                book.history_wait == Some(SyncHistoryWait::Damaged)
                    && (book.last_settled.is_some() || book.write_stop.is_some())
            }
        )));
        project
    }

    fn send_fresh_binding(&self, handle: &Handle, project: &Project, allow_upload: bool) -> u64 {
        let done = handle.snapshot().enable_done;
        let shared = project.shared();
        let (project_id, title) = shared.sync_book();
        handle.send(Msg::Enable {
            allow_upload,
            fresh_binding: true,
            request: None,
            key: store::root_key(&self.root),
            book: Some(OpenBook {
                shared,
                project_id,
                title,
            }),
        });
        done
    }

    fn fresh_binding(&self, handle: &Handle, project: &Project, allow_upload: bool) -> SyncEnable {
        self.finish(
            handle,
            self.send_fresh_binding(handle, project, allow_upload),
        )
    }

    fn old_path(&self) -> PathBuf {
        self.paths
            .vault(self.fx.account_id(), &self.fx.vault)
            .unwrap()
    }

    fn old_objects(&self) -> Vec<(String, String, Vec<u8>)> {
        use kalem_sync_engine::hosted::objects::{get_request, list_request, list_response};
        use kalem_sync_engine::remote::{Prefix, Reply};
        let listing = self
            .fx
            .http
            .send(
                &list_request(&self.fx.vault, Prefix::All, None, 100),
                Some(self.fx.token()),
            )
            .unwrap();
        let Reply::Listed {
            items, next: None, ..
        } = list_response(&listing).ok().unwrap()
        else {
            panic!("one complete fixture inventory");
        };
        items
            .into_iter()
            .map(|row| {
                let res = self
                    .fx
                    .http
                    .send(
                        &get_request(&self.fx.vault, &row.key),
                        Some(self.fx.token()),
                    )
                    .unwrap();
                assert_eq!(res.status(), 200);
                (
                    row.key.as_str().to_owned(),
                    res.header("ETag").unwrap().to_owned(),
                    res.body().to_vec(),
                )
            })
            .collect()
    }

    fn second_device(&self, token: String) -> Self {
        let data = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(data.path(), None);
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("second device");
        crate::sync::worker_tests::copy_tree(&self.root, &root);
        let account = self.fx.account_id();
        store::bind(
            &StdFs,
            &paths,
            account,
            &store::root_key(&root),
            self.binding(),
        )
        .unwrap();
        store::write_vault(
            &StdFs,
            &paths.vault(account, &self.fx.vault).unwrap(),
            &self.old_state,
        )
        .unwrap();
        Self {
            fx: self.fx.clone(),
            token: Some(token),
            key: kalem_sync_engine::crypto::secret::AccountKey::from_bytes(
                kalem_sync_engine::crypto::secret::Zeroizing::new(*self.key.expose()),
            ),
            _data: data,
            paths,
            fs: Arc::new(StoreFs::default()),
            slot: Slot::default(),
            _folder: folder,
            root,
            project_id: self.project_id.clone(),
            old_state: self.old_state.clone(),
            words: self.words.clone(),
            clock: self.clock.clone(),
        }
    }

    fn assert_superseded(&self, previous: &Binding) {
        let path = self.paths.bindings(self.fx.account_id()).unwrap();
        let file = store::Bindings::read(&StdFs, &path).unwrap();
        assert_eq!(file.superseded.len(), 1);
        assert_eq!(file.superseded[0].binding, *previous);
        assert_eq!(file.superseded[0].root, store::root_key(&self.root));
        assert_eq!(file.superseded[0].at_ms, self.fx.now.as_u64());
    }
}

#[test]
fn c5_step9_1_fresh_binding_keeps_the_old_vault_byte_identical() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    rig.matching_binding();
    damage_history(&rig);
    let doors = Arc::new(std::sync::Mutex::new(Vec::new()));
    let capture = doors.clone();
    let handle = rig.start_with_http(
        |_, _| false,
        move |door| {
            door.set_tap();
            capture.lock().unwrap().push(door.for_vault());
        },
        |doors| Box::new(doors),
    );
    let project = rig.damaged_open(&handle);
    let path = rig.old_path();
    let bindings_path = rig.paths.bindings(rig.fx.account_id()).unwrap();
    let root_key = store::root_key(&rig.root);
    let mut bindings = store::Bindings::read(&StdFs, &bindings_path).unwrap();
    store::set_history_consent(
        bindings.bindings.get_mut(&root_key).unwrap(),
        Some(store::HistoryConsent {
            id: 7,
            key_id: blake3::Hash::from_bytes([1; 32]).to_hex().to_string(),
            repository: "prior-repository".into(),
            start: None,
            replay: Default::default(),
            extra: Default::default(),
        }),
        None,
    );
    bindings.write(&StdFs, &bindings_path).unwrap();
    let old_binding = rig.binding();
    let old_objects = rig.old_objects();
    let old_state = std::fs::read(&path).unwrap();
    let history = path.with_extension("history");
    std::fs::create_dir_all(&history).unwrap();
    let segment = history.join("fixture-segment");
    std::fs::write(&segment, b"retained History segment").unwrap();
    let names = || {
        std::fs::read_dir(&history)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let old_names = names();

    for door in &*doors.lock().unwrap() {
        assert!(
            door.take_tap()
                .iter()
                .any(|req| req.path.contains(&rig.fx.vault))
        );
        door.set_tap();
    }
    assert_eq!(
        rig.fresh_binding(&handle, &project, false),
        SyncEnable::NeedsUpload
    );
    assert_eq!(rig.binding(), old_binding);
    assert_eq!(rig.rows().len(), 1);
    assert_eq!(
        rig.fresh_binding(&handle, &project, true),
        SyncEnable::Reopen
    );
    let target = rig.reserved();
    let mut ended = old_binding;
    store::set_history_consent(&mut ended, None, None);
    rig.assert_superseded(&ended);
    assert!(rig.binding().history.is_none());
    rig.assert_reopen(&handle, project, &target, true);
    let requests: Vec<_> = doors
        .lock()
        .unwrap()
        .iter()
        .flat_map(Http::take_tap)
        .collect();
    assert!(!requests.is_empty());
    assert!(requests.iter().all(|req| !req.path.contains(&rig.fx.vault)));
    let create_req = requests
        .iter()
        .find(|req| req.method == "PUT" && req.path == format!("/v1/vaults/{target}"))
        .expect("fresh_binding sent PUT /v1/vaults/{target}");
    assert!(
        create_req
            .headers
            .iter()
            .all(|(name, _)| !name.eq_ignore_ascii_case("kalem-project-claim")),
        "fresh_binding must omit Kalem-Project-Claim so replacement vaults are never blocked"
    );
    assert_eq!(rig.old_objects(), old_objects);
    assert_eq!(std::fs::read(path).unwrap(), old_state);
    assert_eq!(names(), old_names);
    assert_eq!(std::fs::read(segment).unwrap(), b"retained History segment");
}

#[test]
fn c5_step9_2_fresh_binding_refuses_headless_and_clock_exhausted_books() {
    for exhausted in [false, true] {
        let Some(rig) = RecoveryRig::new(false) else {
            return;
        };
        rig.matching_binding();
        if exhausted {
            damage_history(&rig);
            let path = rig.old_path();
            let mut state = store::read_vault(&StdFs, &path).unwrap().unwrap();
            state.lamport = (1 << 53) - 1;
            store::write_vault(&StdFs, &path, state.to_json().as_bytes()).unwrap();
        }
        let handle = rig.start(|_, _| false);
        let project = if exhausted {
            let project = rig.damaged_open(&handle);
            assert!(handle.snapshot().book.unwrap().write_stop.is_some());
            project
        } else {
            let project = rig.open(&handle);
            assert!(wait_for(WAIT, || handle
                .snapshot()
                .book
                .is_some_and(|b| b.keys == SyncKeys::Ok)));
            project
        };
        assert!(matches!(
            rig.fresh_binding(&handle, &project, true),
            SyncEnable::Failed { .. }
        ));
        assert!(rig.saved().is_none());
        assert_eq!(rig.binding().rpid, rig.fx.vault);
        assert_eq!(rig.rows().len(), 1);
        rig.slot.shutdown();
        project.close().unwrap();
    }
}

#[test]
fn c5_step9_3_fresh_binding_replays_the_reserved_vault() {
    for boundary in [
        Boundary::Intent,
        Boundary::Plan,
        Boundary::CreateReply,
        Boundary::SealReply,
        Boundary::State,
        Boundary::Binding,
    ] {
        let Some(rig) = RecoveryRig::new(false) else {
            return;
        };
        rig.matching_binding();
        damage_history(&rig);
        let struck = Arc::new(AtomicBool::new(false));
        let hit = struck.clone();
        let handle = rig.start(move |req, res| {
            if req.method() != Method::Put || res.status() != 201 {
                return false;
            }
            let matches = match boundary {
                Boundary::CreateReply => !req.path().contains("/o/"),
                Boundary::SealReply => req.path().ends_with("/o/k/project"),
                _ => false,
            };
            matches && !hit.swap(true, Ordering::SeqCst)
        });
        let project = rig.damaged_open(&handle);
        let previous = rig.binding();
        let old_path = rig.old_path();
        assert!(wait_for(WAIT, || {
            std::fs::read(&old_path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .is_some_and(|state| state["historyRead"]["damagedBackoff"].is_array())
        }));
        let old_state = std::fs::read(&old_path).unwrap();
        let old_objects = rig.old_objects();
        if matches!(
            boundary,
            Boundary::Intent | Boundary::Plan | Boundary::State | Boundary::Binding
        ) {
            let plan_writes = AtomicU64::new(0);
            let hit = struck.clone();
            let old = rig.old_path();
            rig.fs.crash_at(Box::new(move |path| {
                let name = path.file_name().unwrap().to_string_lossy();
                let matches = match boundary {
                    Boundary::Intent => name.starts_with("recovery-"),
                    Boundary::Plan if name.starts_with("recovery-") => {
                        plan_writes.fetch_add(1, Ordering::SeqCst) == 1
                    }
                    Boundary::State => path != old && name.len() == 31 && name.ends_with(".json"),
                    Boundary::Binding => name == "bindings.json",
                    _ => false,
                };
                if matches {
                    hit.store(true, Ordering::SeqCst);
                }
                matches
            }));
        }
        rig.send_fresh_binding(&handle, &project, true);
        assert!(
            wait_for(WAIT, || struck.load(Ordering::SeqCst)),
            "{boundary:?}"
        );
        rig.slot.shutdown();
        project.close().unwrap();
        let target = rig
            .saved()
            .unwrap()
            .target
            .map(|target| target.rpid().to_owned());
        assert_eq!(target.is_none(), matches!(boundary, Boundary::Intent));
        if target.is_none() {
            assert_eq!(
                rig.rows().len(),
                1,
                "no vault was reserved when intent was saved"
            );
        }
        let old_request = Arc::new(AtomicBool::new(false));
        let recorded = old_request.clone();
        let excluded = rig.fx.vault.clone();
        let fresh = rig.start(move |request, _| {
            if request.path().contains(&excluded) {
                recorded.store(true, Ordering::SeqCst);
            }
            false
        });
        if matches!(boundary, Boundary::Binding) {
            rig.assert_open(&fresh, target.as_deref().unwrap(), true);
        } else {
            let project = rig.open(&fresh);
            assert_eq!(
                rig.fresh_binding(&fresh, &project, true),
                SyncEnable::Reopen,
                "{boundary:?}"
            );
            let reserved = rig.reserved();
            if let Some(target) = &target {
                assert_eq!(&reserved, target);
            }
            rig.assert_reopen(&fresh, project, &reserved, true);
        }
        assert_eq!(rig.binding().rpid, rig.reserved());
        assert!(!old_request.load(Ordering::SeqCst));
        rig.assert_superseded(&previous);
        assert_eq!(rig.old_objects(), old_objects);
        assert_eq!(std::fs::read(rig.old_path()).unwrap(), old_state);
    }
}

#[test]
fn c5_step9_4_second_device_is_asked_to_join_the_replacement() {
    use crate::core::sync_model::SyncAsk;
    use crate::sync::hosted::SigninOut;
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    rig.matching_binding();
    damage_history(&rig);
    let token = match rig.fx.signin_here(Fx::LOGIN, &rig.fx.auth, None) {
        SigninOut::SignedIn(signed, _) => signed.token.expose().to_owned(),
        _ => panic!("second device signs in"),
    };
    let second = rig.second_device(token);
    let a = rig.start(|_, _| false);
    let b = second.start(|_, _| false);
    let project_a = rig.damaged_open(&a);
    let project_b = second.damaged_open(&b);
    let previous = second.binding();
    assert_eq!(rig.fresh_binding(&a, &project_a, true), SyncEnable::Reopen);
    let target = rig.reserved();

    assert_eq!(second.fresh_binding(&b, &project_b, true), SyncEnable::Idle);
    assert!(matches!(
        b.snapshot().ask,
        Some(SyncAsk::JoinExisting { .. })
    ));
    assert_eq!(second.binding(), previous);
    second.answer_join(&b, &project_b);
    assert!(wait_for(WAIT, || b.snapshot().enable == SyncEnable::Reopen));
    assert_eq!(second.binding().rpid, target);
    second.assert_superseded(&previous);
    assert_eq!(rig.reserved(), target);
    rig.slot.shutdown();
    second.slot.shutdown();
    project_a.close().unwrap();
    project_b.close().unwrap();
}

fn ambiguous_create(rig: &RecoveryRig, malformed: bool) -> String {
    use kalem_sync_engine::hosted::{Response, objects::VAULT_EPOCH_HEADER};
    let first = rig.start_with_http(
        |_, _| false,
        move |http| {
            http.map_account_reply(Arc::new(move |req, res| {
                if req.method() != Method::Put || res.status() != 201 || req.path().contains("/o/")
                {
                    return None;
                }
                let headers = if malformed {
                    vec![(VAULT_EPOCH_HEADER.to_owned(), "bad epoch".to_owned())]
                } else {
                    Vec::new()
                };
                Some(Ok(Response::new(201, headers, res.body().to_vec())))
            }));
        },
        |doors| Box::new(doors),
    );
    let open = rig.wrong(&first);
    assert!(matches!(
        rig.finish(&first, rig.enable(&first, &open)),
        SyncEnable::Failed { .. }
    ));
    rig.slot.shutdown();
    open.close().unwrap();
    let reserved = rig.reserved();
    assert!(rig.meta(&reserved).is_none());
    reserved
}

#[test]
fn c4_malformed_create_keeps_the_reserved_vault_until_scoped_proof() {
    use kalem_sync_engine::hosted::Response;

    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let old = rig.rows().pop().unwrap();
    let reserved = ambiguous_create(&rig, true);
    let fresh = rig.start_with_http(
        |_, _| false,
        |http| {
            http.map_account_reply(Arc::new(|req, res| {
                (req.method() == Method::Get && req.path().contains("/objects?"))
                    .then(|| Ok(Response::new(res.status(), Vec::new(), res.body().to_vec())))
            }));
        },
        |doors| Box::new(doors),
    );
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Failed { .. }
    ));
    rig.slot.shutdown();
    open.close().unwrap();
    assert_eq!(rig.reserved(), reserved);
    assert!(
        rig.meta(&reserved).is_none(),
        "no sealing PUT while the vault is unproved"
    );

    let fresh = rig.start(|_, _| false);
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Reopen
    ));
    assert_eq!(rig.reserved(), reserved);
    rig.assert_reopen(&fresh, open, &reserved, true);
    rig.assert_old(&old);
}

#[test]
fn c4_create_without_epoch_never_seals_a_mismatched_vault() {
    let Some(rig) = RecoveryRig::new(false) else {
        return;
    };
    let reserved = ambiguous_create(&rig, false);
    seal(&rig.fx, &rig.key, &reserved, &rig.project_id);
    let attempted_seal = Arc::new(AtomicBool::new(false));
    let noted = attempted_seal.clone();
    let fresh = rig.start(move |req, _| {
        if req.method() == Method::Put && req.path().ends_with("/o/k/project") {
            noted.store(true, Ordering::SeqCst);
        }
        false
    });
    let open = rig.wrong(&fresh);
    assert!(matches!(
        rig.finish(&fresh, rig.enable(&fresh, &open)),
        SyncEnable::Failed {
            error: crate::core::IpcError {
                kind: ErrorKind::Conflict,
                ..
            }
        }
    ));
    rig.slot.shutdown();
    open.close().unwrap();
    assert!(!attempted_seal.load(Ordering::SeqCst));
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    assert_eq!(rig.reserved(), reserved);
}

#[test]
fn wrong_book_recovery_sends_project_claim_and_joins_on_409() {
    use crate::core::sync_model::SyncAsk;
    use crate::sync::hosted::{VaultCreateOut, random_rpid, vault_create_once};
    use kalem_sync_engine::crypto::{derive::project_claim_key, ids::project_claim};

    let Some(rig) = RecoveryRig::new(true) else {
        return;
    };
    let expected_claim = project_claim(&project_claim_key(&rig.key), &rig.project_id);
    let claim_seen: Arc<std::sync::Mutex<Option<Option<String>>>> =
        Arc::new(std::sync::Mutex::new(None));
    let claim_rec = Arc::clone(&claim_seen);

    let winner_rpid = random_rpid().expect("os randomness");
    let winner_for_hook = winner_rpid.clone();
    let winner_created = Arc::new(AtomicBool::new(false));
    let created_flag = Arc::clone(&winner_created);
    let base = rig.fx.fake.base.clone();
    let token = rig.fx.token().to_owned();
    let now = rig.fx.now;
    let key_bytes = *rig.key.expose();
    let pid = rig.project_id.clone();
    let claim_for_winner = expected_claim.clone();
    let armed = Arc::new(AtomicBool::new(false));
    let armed_hook = Arc::clone(&armed);

    let handle = rig.start_with_http(
        |_, _| false,
        move |http| {
            let claim_rec = Arc::clone(&claim_rec);
            let created_flag = Arc::clone(&created_flag);
            let armed_hook = Arc::clone(&armed_hook);
            let winner = winner_for_hook.clone();
            let base = base.clone();
            let token = token.clone();
            let pid = pid.clone();
            let claim_for_winner = claim_for_winner.clone();
            http.map_account_reply(Arc::new(move |req, _res| {
                if armed_hook.load(Ordering::SeqCst)
                    && req.method() == Method::Get
                    && req.path().starts_with("/v1/vaults?")
                    && !created_flag.swap(true, Ordering::SeqCst)
                {
                    let http2 = Http::for_test(&base, timeouts());
                    let gov2 = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
                    assert!(matches!(
                        vault_create_once(
                            &http2,
                            &gov2,
                            now,
                            &token,
                            &winner,
                            Some(&claim_for_winner),
                        )
                        .expect("winner create"),
                        VaultCreateOut::Created(_)
                    ));
                    let ak = kalem_sync_engine::crypto::secret::AccountKey::from_bytes(
                        kalem_sync_engine::crypto::secret::Zeroizing::new(key_bytes),
                    );
                    let meta = ProjectMeta {
                        pk: project_key(),
                        project_id: pid.clone(),
                        title: "Winner copy".into(),
                    };
                    assert!(matches!(
                        write_kproject(
                            &http2,
                            &gov2,
                            now,
                            &winner,
                            &token,
                            &ak,
                            &meta,
                            &Cond::IfNoneMatchAny,
                        )
                        .expect("winner k/project"),
                        KProjectWrite::Created
                    ));
                }
                if req.method() == Method::Put
                    && req.path().starts_with("/v1/vaults/")
                    && !req.path().contains("/o/")
                {
                    *claim_rec.lock().unwrap() = Some(
                        req.headers()
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("kalem-project-claim"))
                            .map(|(_, v)| v.clone()),
                    );
                }
                None
            }));
        },
        |doors| Box::new(doors),
    );
    let open = rig.wrong(&handle);
    armed.store(true, Ordering::SeqCst);
    let id = rig.enable(&handle, &open);
    assert_eq!(rig.finish(&handle, id), SyncEnable::Idle);
    assert_eq!(
        *claim_seen.lock().unwrap(),
        Some(Some(expected_claim)),
        "wrong-book recovery must send Kalem-Project-Claim"
    );
    assert!(
        matches!(
            handle.snapshot().ask,
            Some(SyncAsk::JoinExisting { ref project_id, .. }) if project_id == &rig.project_id
        ),
        "409 project_claimed during wrong-book recovery must ask to join the winner"
    );
    assert!(
        rig.saved().and_then(|r| r.target).is_none(),
        "saved Create target must be cleared after 409 project_claimed"
    );

    handle.answer_join_for_test(open.shared(), SyncChoice::Join, 1);
    assert!(
        wait_for(WAIT, || handle.snapshot().enable == SyncEnable::Reopen),
        "recovery join must bind and request reopen"
    );
    assert_eq!(rig.binding().rpid, winner_rpid);
    rig.assert_reopen(&handle, open, &winner_rpid, false);
}

#[test]
fn wrong_book_recovery_adopts_orphan_claimed_vault_and_handles_adoption_race() {
    use crate::core::sync_model::SyncAsk;
    use crate::sync::hosted::{VaultCreateOut, random_rpid, vault_create_once};
    use kalem_sync_engine::crypto::{derive::project_claim_key, ids::project_claim};

    let Some(rig) = RecoveryRig::new(true) else {
        return;
    };
    let claim = project_claim(&project_claim_key(&rig.key), &rig.project_id);
    let orphan = random_rpid().expect("os randomness");
    assert!(matches!(
        vault_create_once(
            &rig.fx.http,
            &rig.fx.gov,
            rig.fx.now,
            rig.fx.token(),
            &orphan,
            Some(&claim),
        )
        .expect("orphan create"),
        VaultCreateOut::Created(_)
    ));
    let handle = rig.start(|_, _| false);
    let open = rig.wrong(&handle);
    let req_id = rig.enable(&handle, &open);
    for delay in [150u64, 300] {
        assert!(handle.settled(WAIT));
        if handle.snapshot().enable_done > req_id {
            break;
        }
        rig.clock.fetch_add(delay, Ordering::SeqCst);
        handle.refresh();
    }
    assert_eq!(rig.finish(&handle, req_id), SyncEnable::Reopen);
    assert_eq!(rig.binding().rpid, orphan);
    rig.assert_reopen(&handle, open, &orphan, true);

    let Some(rig2) = RecoveryRig::new(true) else {
        return;
    };
    let claim2 = project_claim(&project_claim_key(&rig2.key), &rig2.project_id);
    let orphan2 = random_rpid().expect("os randomness");
    assert!(matches!(
        vault_create_once(
            &rig2.fx.http,
            &rig2.fx.gov,
            rig2.fx.now,
            rig2.fx.token(),
            &orphan2,
            Some(&claim2),
        )
        .expect("orphan2 create"),
        VaultCreateOut::Created(_)
    ));
    let raced = Arc::new(AtomicBool::new(false));
    let raced_hook = Arc::clone(&raced);
    let orphan2_hook = orphan2.clone();
    let base2 = rig2.fx.fake.base.clone();
    let token2 = rig2.fx.token().to_owned();
    let now2 = rig2.fx.now;
    let key2 = *rig2.key.expose();
    let pid2 = rig2.project_id.clone();
    let handle2 = rig2.start_with_http(
        |_, _| false,
        move |http| {
            let raced_hook = Arc::clone(&raced_hook);
            let orphan2_hook = orphan2_hook.clone();
            let base2 = base2.clone();
            let token2 = token2.clone();
            let pid2 = pid2.clone();
            http.map_account_reply(Arc::new(move |req, _res| {
                if req.method() == Method::Get
                    && req.path() == format!("/v1/vaults/{orphan2_hook}/objects?limit=1")
                    && !raced_hook.swap(true, Ordering::SeqCst)
                {
                    let http2 = Http::for_test(&base2, timeouts());
                    let gov2 = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
                    let ak = kalem_sync_engine::crypto::secret::AccountKey::from_bytes(
                        kalem_sync_engine::crypto::secret::Zeroizing::new(key2),
                    );
                    let meta = ProjectMeta {
                        pk: project_key(),
                        project_id: pid2.clone(),
                        title: "Raced winner".into(),
                    };
                    assert!(matches!(
                        write_kproject(
                            &http2,
                            &gov2,
                            now2,
                            &orphan2_hook,
                            &token2,
                            &ak,
                            &meta,
                            &Cond::IfNoneMatchAny,
                        )
                        .expect("raced k/project"),
                        KProjectWrite::Created
                    ));
                }
                None
            }));
        },
        |doors| Box::new(doors),
    );
    let open2 = rig2.wrong(&handle2);
    let req_id2 = rig2.enable(&handle2, &open2);
    for delay in [150u64, 300] {
        assert!(handle2.settled(WAIT));
        if handle2.snapshot().enable_done > req_id2 {
            break;
        }
        rig2.clock.fetch_add(delay, Ordering::SeqCst);
        handle2.refresh();
    }
    assert_eq!(rig2.finish(&handle2, req_id2), SyncEnable::Idle);
    assert!(raced.load(Ordering::SeqCst));
    assert!(
        matches!(
            handle2.snapshot().ask,
            Some(SyncAsk::JoinExisting { ref project_id, .. }) if project_id == &rig2.project_id
        ),
        "losing the adoption k/project race must fall back to JoinExisting"
    );
    rig2.slot.shutdown();
    open2.close().unwrap();
}

#[test]
fn wrong_book_recovery_rejects_409_naming_excluded_vault() {
    use kalem_sync_engine::hosted::Response;

    let Some(rig) = RecoveryRig::new(true) else {
        return;
    };
    let excluded = rig.fx.vault.clone();
    let handle = rig.start_with_http(
        |_, _| false,
        move |http| {
            let excluded = excluded.clone();
            http.map_account_reply(Arc::new(move |req, _res| {
                if req.method() == Method::Put
                    && req.path().starts_with("/v1/vaults/")
                    && !req.path().contains("/o/")
                {
                    let body = format!(r#"{{"error":"project_claimed","vault":"{excluded}"}}"#);
                    return Some(Ok(Response::new(
                        409,
                        vec![("content-type".into(), "application/json".into())],
                        body.into_bytes(),
                    )));
                }
                None
            }));
        },
        |doors| Box::new(doors),
    );
    let open = rig.wrong(&handle);
    let req_id = rig.enable(&handle, &open);
    assert!(matches!(
        rig.finish(&handle, req_id),
        SyncEnable::Failed {
            error: crate::core::IpcError {
                kind: ErrorKind::Conflict,
                ..
            }
        }
    ));
    assert!(handle.snapshot().ask.is_none());
    assert_eq!(rig.binding().rpid, rig.fx.vault);
    rig.slot.shutdown();
    open.close().unwrap();
}
