use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use kalem_sync_engine::local::Opaque;
use kalem_sync_engine::plan::opaque_set_keyless;

use super::store::{self, Bound, Lookup, StoreError};
use super::worker::{Handle, Msg};
use crate::core::fs::{ProjectFs, StdFs};
use crate::core::model::OpenBinding;
use crate::core::project::format::{PROJECT_FILE, project_from_yaml};
use crate::core::project::{Project, Shared};
use crate::core::{Error, log};

#[derive(Clone, Debug)]
pub struct BoundOpen {
    pub bound: Bound,
    pub saw_state: bool,
    pub(super) wrong: bool,
    pub(super) recovered: bool,
    pub(super) clean_recovery: bool,
}

pub const FILES_UNREADABLE: &str = "Sync's files can't be read right now; nothing was changed";

// adr:e4-2b-4-binding
pub fn open(worker: &Handle, root: &Path) -> (Option<BoundOpen>, crate::core::Result<Project>) {
    let bound = match worker.lookup(root) {
        Lookup::Unbound => {
            let project = Project::open(root);
            if let (Ok(project), Some(account)) = (&project, worker.current_account()) {
                worker.send(Msg::CleanOpenRecovery {
                    shared: project.shared(),
                    account,
                });
            }
            return (None, project);
        }
        Lookup::Unknown => return (None, open_held(worker, root)),
        Lookup::Bound(bound) => bound,
    };
    let key = store::root_key(root);
    let folder_id = folder_project_id(root);
    let project_id = folder_id.as_deref().unwrap_or(&bound.binding.project_id);
    let (recovery, damaged) = match store::read_recovery(
        worker.store_fs(),
        worker.paths(),
        &bound.account,
        &key,
        project_id,
    ) {
        Ok(record) => (record, false),
        Err(StoreError::Corrupt) => (None, true),
        Err(_) => return (None, Err(Error::Unavailable(FILES_UNREADABLE))),
    };
    let recovered = recovery
        .as_ref()
        .and_then(|r| r.target.as_ref())
        .is_some_and(|target| target.rpid() == bound.binding.rpid);
    let stale = recovery
        .as_ref()
        .is_some_and(|r| !recovered && r.excluded != bound.binding.rpid);
    if damaged
        || folder_id
            .as_deref()
            .is_some_and(|id| id != bound.binding.project_id)
        || recovery.is_some_and(|r| !r.fresh_binding && r.excluded == bound.binding.rpid)
    {
        let open = BoundOpen {
            bound,
            saw_state: false,
            wrong: true,
            recovered: false,
            clean_recovery: damaged || stale,
        };
        let project = Project::open(root);
        if let Ok(project) = &project {
            project.set_open_binding(OpenBinding::Mismatched, &key);
        }
        return (Some(open), project);
    }
    let state = worker
        .paths()
        .vault(&bound.account, &bound.binding.rpid)
        .map_or(Ok(None), |path| store::read_vault(worker.store_fs(), &path));
    if recovered && bound.binding.settled && !matches!(&state, Ok(Some(_))) {
        return (None, Err(Error::Unavailable(FILES_UNREADABLE)));
    }
    let (project, saw_state) = match state {
        Ok(Some(state)) => {
            let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
            (super::open_synced_keyless(fs, root, &state), true)
        }
        Err(StoreError::Unreadable) => {
            log("sync: a bound book's state file does not read; the open is refused");
            return (None, Err(Error::Unavailable(FILES_UNREADABLE)));
        }
        unseeded => {
            if unseeded.is_err() {
                log("sync: a bound book's state file does not parse; it opens unseeded");
            }
            (seeded(root, Opaque::new(), BTreeMap::new()), false)
        }
    };
    if let Ok(project) = &project {
        let shared = project.shared();
        shared.set_opened_bound(true);
        let (opened_id, _) = shared.sync_book();
        project.set_open_binding(
            binding_at_open(folder_id.as_deref(), &opened_id, &bound.binding),
            &key,
        );
        if !bound.binding.off && !bound.binding.settled {
            shared.set_awaits_first_sync(true);
        }
    }
    (
        Some(BoundOpen {
            bound,
            saw_state,
            wrong: false,
            recovered,
            clean_recovery: stale,
        }),
        project,
    )
}

fn binding_at_open(
    folder_id: Option<&str>,
    opened_id: &str,
    binding: &store::Binding,
) -> OpenBinding {
    match folder_id {
        None => OpenBinding::Unknown,
        Some(id) if id != opened_id || id != binding.project_id => OpenBinding::Mismatched,
        Some(_) if binding.off => OpenBinding::Off,
        Some(_) => OpenBinding::MatchingOn,
    }
}

pub(super) fn folder_project_id(root: &Path) -> Option<String> {
    let bytes = std::fs::read(root.join(PROJECT_FILE)).ok()?;
    project_from_yaml(&bytes).ok().map(|file| file.id)
}

fn seeded(
    root: &Path,
    seed: Opaque,
    idents: BTreeMap<String, String>,
) -> crate::core::Result<Project> {
    Project::open_env_seeded(
        Arc::new(StdFs),
        root,
        &|k| std::env::var(k).ok(),
        cfg!(windows),
        seed,
        idents,
    )
}

fn open_held(worker: &Handle, root: &Path) -> crate::core::Result<Project> {
    let Some(states) = store::all_states(worker.store_fs(), worker.paths()) else {
        log(
            "sync: Sync can't read its files to tell whether this book is bound; the open is refused",
        );
        return Err(Error::Unavailable(FILES_UNREADABLE));
    };
    log("sync: Sync can't tell whether this book is bound; it opens held and does not sync");
    let mut seed = Opaque::new();
    let mut idents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for state in states {
        for (path, hashes) in opaque_set_keyless(&state) {
            seed.entry(path).or_default().extend(hashes);
        }
        for (ident, path) in crate::core::project::syncapply::ident_paths(&state) {
            idents.entry(ident).or_default().insert(path);
        }
    }
    let idents = idents
        .into_iter()
        .filter_map(|(ident, paths)| {
            (paths.len() == 1).then(|| (ident, paths.into_iter().next().unwrap_or_default()))
        })
        .collect();
    seeded(root, seed, idents)
}

pub fn drive(worker: &Handle, shared: &Arc<Shared>, open: &BoundOpen) {
    send_open(worker, shared, open, false);
}

pub fn redrive(worker: &Handle, shared: &Arc<Shared>, open: &BoundOpen) {
    send_open(worker, shared, open, true);
}

fn send_open(worker: &Handle, shared: &Arc<Shared>, open: &BoundOpen, revive: bool) {
    let bound = &open.bound;
    if !revive && open.clean_recovery {
        worker.send(Msg::CleanOpenRecovery {
            shared: Arc::clone(shared),
            account: bound.account.clone(),
        });
    }
    if open.wrong {
        if !revive {
            worker.send(Msg::WrongBook {
                shared: Arc::clone(shared),
                rpid: bound.binding.rpid.clone(),
            });
        }
        return;
    }
    if bound.binding.off || (revive && open.recovered) {
        return;
    }
    let (project_id, _) = shared.sync_book();
    if project_id != bound.binding.project_id {
        log("sync: the folder holds another book than the one bound to it; Sync stays off for it");
        return;
    }
    worker.send(Msg::Open {
        shared: Arc::clone(shared),
        account: bound.account.clone(),
        rpid: bound.binding.rpid.clone(),
        key: Some(store::root_key(&shared.sync_root())),
        saw_state: Some(open.saw_state),
        revive,
    });
}
