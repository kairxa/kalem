use super::*;

pub(super) fn account_delete(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    password: &str,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    let creds = match credentials(start, feed) {
        Ok(creds) => creds,
        Err(CredsRefused::Error(error)) => return Err(error),
        Err(CredsRefused::Unavailable) => {
            return Ok(Reply::AccountDelete(SyncAccountDelete::KeysUnavailable));
        }
    };
    let gov = start.govs.get_or(&creds.account, || (start.fresh_gov)());
    let (found, pin) = match params_checked(state, start, &gov, &creds.login) {
        Ok(found) => found,
        Err(ParamsRefused::Kdf) => return Ok(Reply::AccountDelete(SyncAccountDelete::KdfRefused)),
        Err(ParamsRefused::Login) => {
            return Ok(Reply::AccountDelete(SyncAccountDelete::BadCredentials));
        }
        Err(ParamsRefused::Flow(error)) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    let Some(scope) = login_scope(&creds.login) else {
        return Ok(Reply::AccountDelete(SyncAccountDelete::BadCredentials));
    };
    let (auth_key, _) = derive_checked(
        cancel,
        &scope,
        password,
        &found.salt,
        &found.kdf,
        pin.as_ref(),
    )?;
    let out = hosted::account_delete(&state.door, &gov, now_of(start), &creds.token, &auth_key);
    feed.refresh();
    match out {
        Ok(AccountDeleteOut::BadCredentials) => {
            Ok(Reply::AccountDelete(SyncAccountDelete::BadCredentials))
        }
        Ok(AccountDeleteOut::Deleted) => {
            for user in [
                keys::token_user(&creds.account),
                keys::account_key_user(&creds.account),
                keys::login_user(&creds.account),
                keys::recovery_pending_user(&creds.account),
                keys::recovery_unconfirmed_user(&creds.account),
                keys::kit_saved_day_user(&creds.account),
            ] {
                if start.secrets.delete(&user).is_err() {
                    log("sync: the deleted account's keys were not all removed");
                }
            }
            match store::read_pins(start.fs.as_ref(), &start.paths) {
                Ok(pins) => {
                    let next = unpin(&pins, &creds.login);
                    if store::write_pins(start.fs.as_ref(), &start.paths, &next).is_err() {
                        log("sync: the deleted account's pin was not removed");
                    }
                }
                Err(_) => log("sync: the deleted account's pin was not removed"),
            }
            if store::clear_current(start.fs.as_ref(), &start.paths).is_err() {
                log("sync: the delete did not clear the current account");
            }
            state.recovering = None;
            state.limit = None;
            feed.account_gone(&creds.account);
            start.govs.remove(&creds.account);
            state.checkout = None;
            if state
                .current_device
                .as_ref()
                .is_some_and(|(held, _)| held == &creds.account)
            {
                state.current_device = None;
            }
            Ok(Reply::AccountDelete(SyncAccountDelete::Deleted))
        }
        Err(error) => Err(flow_error(error)),
    }
}

#[derive(Default)]
pub(super) struct BooksScan {
    scope: Option<(String, worker::DiscoveryScope)>,
    scan: hosted::KProjectScan,
    listed: Vec<SyncBook>,
}

impl BooksScan {
    pub(super) fn current(&self, start: &Start, feed: &dyn Feed) -> bool {
        self.scope.as_ref().is_none_or(|(account, scope)| {
            feed.current_account().as_ref() == Some(account)
                && start.govs.discovery_scope(account) == Some(*scope)
        })
    }

    fn session_current(&self, start: &Start, feed: &dyn Feed) -> bool {
        self.scope.as_ref().is_none_or(|(account, scope)| {
            feed.current_account().as_ref() == Some(account)
                && start.govs.is_current(account, scope.session())
        })
    }

    pub(super) fn clear_cache(&self, start: &Start, invalidate: bool) {
        if let Some((account, scope)) = self.scope.as_ref() {
            start
                .govs
                .clear_project_metadata(account, *scope, invalidate);
        }
    }
}

fn stale_discovery() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "Sync book discovery was interrupted; try again".into(),
    }
}

fn books_failure(error: FlowError) -> worker::JobFail {
    error
        .pace_deadline()
        .map_or_else(|| flow_error(error).into(), worker::JobFail::Paced)
}

pub(super) fn books(
    state: &State,
    start: &Start,
    feed: &dyn Feed,
    walk: &mut BooksScan,
) -> Result<Reply, worker::JobFail> {
    if !walk.current(start, feed) {
        return Err(if walk.session_current(start, feed) {
            stale_discovery()
        } else {
            sign_in_first()
        }
        .into());
    }
    let current = feed.current_account().ok_or_else(sign_in_first)?;
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let scope = start
        .govs
        .discovery_scope_for(&current, &gov)
        .ok_or_else(sign_in_first)?;
    if walk.scope.as_ref().is_some_and(|(_, held)| *held != scope) {
        return Err(if walk.session_current(start, feed) {
            stale_discovery()
        } else {
            sign_in_first()
        }
        .into());
    }
    walk.scope.get_or_insert_with(|| (current.clone(), scope));
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first().into()),
        Err(_) => {
            walk.clear_cache(start, true);
            return Ok(Reply::Books(SyncBooks::KeysUnavailable));
        }
    };
    let key = match account_key_of(start, &current) {
        Ok(Some(key)) => key,
        Ok(None) => return Err(worker::keys_missing().into()),
        Err(_) => {
            walk.clear_cache(start, true);
            return Ok(Reply::Books(SyncBooks::KeysUnavailable));
        }
    };
    let now = now_of(start);
    let reader = hosted::ProjectReader {
        http: &state.door,
        gov: &gov,
        now,
        token: &token,
        key: &key,
        cache: Some((&start.govs, &current, scope)),
    };
    if let Some(rows) = walk.scan.list(&reader).map_err(books_failure)? {
        feed.vault_usage(
            &current,
            rows,
            crate::sync::snapshot::Reading {
                now: now_of(start),
                wall: (start.wall)(),
            },
        );
    }
    let here = bindings_here(start, &current);
    let partial = loop {
        let (rpid, lookup) = match walk.scan.next(&reader, None) {
            Ok(Some(row)) => row,
            Ok(None) => break false,
            Err(
                FlowError::Network
                | FlowError::Timeout
                | FlowError::Transient
                | FlowError::Failed { .. },
            ) => {
                walk.clear_cache(start, false);
                break true;
            }
            Err(error) => return Err(books_failure(error)),
        };
        let (title, project_id, unreadable) = match lookup {
            hosted::ProjectLookup::Found(meta) => (Some(meta.title), Some(meta.project_id), None),
            hosted::ProjectLookup::Missing => continue,
            hosted::ProjectLookup::Unreadable(error) => {
                let kind = if error == FlowError::UpdateKalem {
                    SyncBookUnreadable::UpdateKalem
                } else {
                    SyncBookUnreadable::Damaged
                };
                (None, None, Some(kind))
            }
        };
        let (here, on) = here.get(&rpid).cloned().unwrap_or((None, false));
        walk.listed.push(SyncBook {
            handle: feed.book_handle(&current, &rpid),
            title,
            project_id,
            unreadable,
            here,
            on,
        });
    };
    if !walk.current(start, feed) {
        return Err(if walk.session_current(start, feed) {
            stale_discovery()
        } else {
            sign_in_first()
        }
        .into());
    }
    Ok(Reply::Books(SyncBooks::Listed {
        books: std::mem::take(&mut walk.listed),
        partial,
    }))
}

fn bindings_here(start: &Start, account: &str) -> BTreeMap<String, (Option<String>, bool)> {
    let mut here = BTreeMap::new();
    let file = start
        .paths
        .bindings(account)
        .map(|path| store::Bindings::read(start.fs.as_ref(), &path));
    let Some(Ok(file)) = file else {
        return here;
    };
    for (root, binding) in &file.bindings {
        here.entry(binding.rpid.clone())
            .or_insert_with(|| (Some(root.clone()), !binding.off));
    }
    here
}

pub(super) fn book_remove(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    handle: &SyncBookHandle,
    password: &str,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let Some((account, rpid)) = feed.book(handle) else {
        return Ok(Reply::BookRemove(SyncBookRemove::Unknown));
    };
    if account != current {
        return Ok(Reply::BookRemove(SyncBookRemove::Unknown));
    }
    let creds = match credentials(start, feed) {
        Ok(creds) => creds,
        Err(CredsRefused::Error(error)) => return Err(error),
        Err(CredsRefused::Unavailable) => {
            return Ok(Reply::BookRemove(SyncBookRemove::KeysUnavailable));
        }
    };
    let gov = start.govs.get_or(&creds.account, || (start.fresh_gov)());
    let (found, pin) = match params_checked(state, start, &gov, &creds.login) {
        Ok(found) => found,
        Err(ParamsRefused::Kdf) => return Ok(Reply::BookRemove(SyncBookRemove::KdfRefused)),
        Err(ParamsRefused::Login) => {
            return Ok(Reply::BookRemove(SyncBookRemove::BadCredentials));
        }
        Err(ParamsRefused::Flow(error)) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    let Some(scope) = login_scope(&creds.login) else {
        return Ok(Reply::BookRemove(SyncBookRemove::BadCredentials));
    };
    let (auth_key, _) = derive_checked(
        cancel,
        &scope,
        password,
        &found.salt,
        &found.kdf,
        pin.as_ref(),
    )?;
    let out = hosted::vault_delete(
        &state.door,
        &gov,
        now_of(start),
        &creds.token,
        &rpid,
        &auth_key,
    );
    feed.refresh();
    match out {
        Ok(VaultDeleteOut::PurgeOn(purge)) => {
            feed.vault_gone(&creds.account, &rpid);
            Ok(Reply::BookRemove(SyncBookRemove::Removed {
                purge_on: purge.as_u64(),
            }))
        }
        Ok(VaultDeleteOut::Gone) => {
            feed.vault_gone(&creds.account, &rpid);
            Ok(Reply::BookRemove(SyncBookRemove::Gone))
        }
        Ok(VaultDeleteOut::BadCredentials) => Ok(Reply::BookRemove(SyncBookRemove::BadCredentials)),
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn sizes(
    start: &Start,
    feed: &dyn Feed,
    root: Option<&Path>,
    git_dir: Option<&Path>,
) -> Result<Reply, IpcError> {
    let bound = bound_of(start, feed, root);
    let book = book_size_of(start, bound.as_ref())?;
    let store = if bound.is_some() {
        git_dir.and_then(|dir| dir_bytes(start.fs.as_ref(), dir))
    } else {
        None
    };
    Ok(Reply::Sizes(SyncSizes {
        book,
        history: store,
    }))
}

fn bound_of(start: &Start, feed: &dyn Feed, root: Option<&Path>) -> Option<store::Bound> {
    let root = root?;
    let key = store::root_key(root);
    let current = feed.current_account();
    match store::lookup_key(start.fs.as_ref(), &start.paths, &key, current.as_deref()) {
        store::Lookup::Bound(bound) => Some(bound),
        store::Lookup::Unbound | store::Lookup::Unknown => None,
    }
}

fn book_size_of(start: &Start, bound: Option<&store::Bound>) -> Result<Option<u64>, IpcError> {
    let Some(bound) = bound else {
        return Ok(None);
    };
    let Some(path) = start.paths.vault(&bound.account, &bound.binding.rpid) else {
        return Ok(None);
    };
    match store::read_vault(start.fs.as_ref(), &path) {
        Ok(Some(state)) => Ok(Some(book_bytes_of(&state))),
        Ok(None) | Err(store::StoreError::Corrupt) => Ok(None),
        Err(_) => Err(IpcError {
            kind: ErrorKind::Io,
            message: "Sync's files can't be read right now".into(),
        }),
    }
}

fn book_bytes_of(state: &SyncState) -> u64 {
    state
        .entries
        .values()
        .fold(0, |sum, entry| match entry.base {
            Base::Live { size, .. } => sum.saturating_add(size),
            Base::Tomb => sum,
        })
}

fn dir_bytes(fs: &dyn ProjectFs, dir: &Path) -> Option<u64> {
    let mut sum = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    let mut first = true;
    while let Some(next) = stack.pop() {
        match fs.list(&next) {
            Ok(entries) => {
                first = false;
                for entry in entries {
                    if entry.is_file {
                        sum = sum.saturating_add(entry.size);
                    } else if entry.is_dir {
                        stack.push(next.join(&entry.name));
                    }
                }
            }
            Err(error) if first && error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => {
                first = false;
            }
        }
    }
    Some(sum)
}
