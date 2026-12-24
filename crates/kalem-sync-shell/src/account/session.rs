use super::*;

pub(super) fn reap_hold(state: &mut State, start: &Start, cancel: &DoorCancel) {
    if state
        .limit
        .as_ref()
        .is_some_and(|held| expired(held.at, now_of(start)))
    {
        state.limit = None;
    }
    if state
        .recovering
        .as_ref()
        .is_some_and(|held| expired(held.at, now_of(start)))
    {
        state.recovering = None;
    }
    let live = match &state.keys_hold {
        Some(hold) => !expired(hold.at, now_of(start)),
        None => return,
    };
    if live {
        return;
    }
    let hold = state.keys_hold.take().expect("the hold stood");
    if cancel.is_shut() {
        return;
    }
    let _ = hosted::signout(
        &state.door,
        &state.lobby,
        now_of(start),
        hold.token.expose(),
    );
}

pub(super) fn hold_busy(state: &State) -> Result<(), IpcError> {
    if state.keys_hold.is_some() {
        return Err(IpcError {
            kind: ErrorKind::Busy,
            message: "Sync holds unsaved keys: retry or discard them first".into(),
        });
    }
    Ok(())
}

pub(super) fn guard_adopt(start: &Start, feed: &dyn Feed) -> Result<bool, KeysUnavailable> {
    guard_adopt_with_kit(start, feed, None)
}

fn guard_adopt_with_kit(
    start: &Start,
    feed: &dyn Feed,
    candidate: Option<(&str, &str)>,
) -> Result<bool, KeysUnavailable> {
    let Some(current) = feed.current_account() else {
        return Ok(true);
    };
    let expected = candidate
        .filter(|(account, _)| *account == current)
        .map(|(_, kit)| kit);
    Ok(!confirmed_pending_other_than(start, &current, expected)?)
}

pub(super) fn now_of(start: &Start) -> Millis {
    (start.clock)()
}

pub(super) fn token_of(
    start: &Start,
    account: &str,
) -> Result<Option<Zeroizing<String>>, KeysUnavailable> {
    start
        .secrets
        .get(&keys::token_user(account))
        .map_err(|_| KeysUnavailable)
}

pub(super) fn pending_of(start: &Start, account: &str) -> Result<bool, KeysUnavailable> {
    Ok(pending_kit_of(start, account)?.is_some())
}

fn pending_kit_of(
    start: &Start,
    account: &str,
) -> Result<Option<Zeroizing<String>>, KeysUnavailable> {
    start
        .secrets
        .get(&keys::recovery_pending_user(account))
        .map_err(|_| KeysUnavailable)
}

pub(super) fn confirmed_pending_of(start: &Start, account: &str) -> Result<bool, KeysUnavailable> {
    confirmed_pending_other_than(start, account, None)
}

fn confirmed_pending_other_than(
    start: &Start,
    account: &str,
    expected: Option<&str>,
) -> Result<bool, KeysUnavailable> {
    let pending = pending_kit_of(start, account)?;
    Ok(pending
        .as_deref()
        .is_some_and(|kit| Some(kit.as_str()) != expected)
        && !unconfirmed_of(start, account))
}

fn prev_items_of(start: &Start, account: &str) -> PrevItems {
    let mut failed = false;
    let mut get = |user: &str| match start.secrets.get(user) {
        Ok(item) => item,
        Err(_) => {
            failed = true;
            None
        }
    };
    let prev = PrevItems {
        token: get(&keys::token_user(account)),
        key: get(&keys::account_key_user(account)),
        login: get(&keys::login_user(account)),
        pending: get(&keys::recovery_pending_user(account)),
    };
    if failed {
        log("sync: the same-account adopt could not read the stored keys");
    }
    prev
}

pub(super) fn prev_for_adopt(
    start: &Start,
    feed: &dyn Feed,
    account_id: &str,
) -> Option<PrevItems> {
    (feed.current_account().as_deref() == Some(account_id))
        .then(|| prev_items_of(start, account_id))
}

pub(super) fn revoke_stale_token(state: &State, start: &Start, account: &str, old: &str) {
    let gov = start.govs.get_or(account, || (start.fresh_gov)());
    let _ = hosted::signout(&state.door, &gov, now_of(start), old);
}

pub(super) fn account_key_of(
    start: &Start,
    account: &str,
) -> Result<Option<AccountKey>, KeysUnavailable> {
    match start.secrets.get(&keys::account_key_user(account)) {
        Ok(Some(text)) => match keys::decode_account_key(&text) {
            Some(bytes) => Ok(Some(AccountKey::from_bytes(bytes))),
            None => {
                log("sync: the account key in the keychain does not read");
                Ok(None)
            }
        },
        Ok(None) => Ok(None),
        Err(_) => Err(KeysUnavailable),
    }
}

pub(super) fn login_scope(login: &str) -> Option<String> {
    fold_login(classify_login(login), &login_text(login))
}

pub(super) fn unconfirmed_of(start: &Start, account: &str) -> bool {
    start
        .secrets
        .get(&keys::recovery_unconfirmed_user(account))
        .is_ok_and(|marker| marker.is_some())
}

pub(super) fn probe_store(start: &Start, feed: &dyn Feed) -> Result<(), KeysUnavailable> {
    if keys::probe_lane(start.secrets.as_ref()) {
        Ok(())
    } else {
        feed.keychain_failed();
        Err(KeysUnavailable)
    }
}

fn publish_account(start: &Start, feed: &dyn Feed, account: &str, gov: &SharedGovernor) {
    let session = gov.session();
    if start
        .govs
        .with_view(account, session, |_, _, view, _| {
            file_delete_on(start, account, view);
        })
        .is_some()
    {
        feed.account_changed(account, session);
    }
}

fn file_delete_on(start: &Start, account: &str, view: &AccountView) {
    if store::note_delete_on(
        start.fs.as_ref(),
        &start.paths,
        account,
        Some(view.delete_on.as_u64()),
    )
    .is_err()
    {
        log("sync: the account's last view was not cached");
    }
}

pub(super) fn note_worker_day(
    start: &Start,
    account: &str,
    session: SessionId,
    seq: u64,
) -> Result<Reply, IpcError> {
    start.govs.with_view(account, session, |stamp, _, view, _| {
        if stamp.sequence() == seq {
            file_delete_on(start, account, view);
        }
    });
    Ok(Reply::Noted)
}

pub(super) fn drop_kit_day(start: &Start, account: &str) {
    let _ = start.secrets.delete(&keys::kit_saved_day_user(account));
}

fn drop_unconfirmed(start: &Start, account: &str) {
    let _ = start.secrets.delete(&keys::recovery_pending_user(account));
    let _ = start
        .secrets
        .delete(&keys::recovery_unconfirmed_user(account));
}

pub(super) fn drop_pending(start: &Start, account: &str) {
    drop_unconfirmed(start, account);
}

pub(super) struct Adopt<'a> {
    pub(super) account_id: &'a str,
    pub(super) device_id: &'a str,
    pub(super) token: &'a str,
    pub(super) account_key: &'a AccountKey,
    pub(super) login: &'a str,
    pub(super) kit_text: Option<&'a str>,
    pub(super) view: &'a AccountView,
    pub(super) receipt: &'a hosted::AuthReceipt,
    pub(super) checkout: bool,
    pub(super) pending: Option<bool>,
    pub(super) prev: Option<PrevItems>,
}

pub(super) fn adopt(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    args: Adopt<'_>,
) -> Result<SyncAccountView, KeysNotSaved> {
    if let Some(current) = feed.current_account()
        && current != args.account_id
    {
        retire_other(state, start, feed, &current);
    }
    if unconfirmed_of(start, args.account_id) {
        drop_unconfirmed(start, args.account_id);
    }
    if start
        .secrets
        .set(&keys::token_user(args.account_id), args.token)
        .is_err()
        || start
            .secrets
            .set(
                &keys::account_key_user(args.account_id),
                &keys::encode_account_key(args.account_key.expose()),
            )
            .is_err()
        || start
            .secrets
            .set(&keys::login_user(args.account_id), args.login)
            .is_err()
    {
        return Err(KeysNotSaved { prev: args.prev });
    }
    if let Some(kit) = args.kit_text
        && start
            .secrets
            .set(&keys::recovery_pending_user(args.account_id), kit)
            .is_err()
    {
        return Err(KeysNotSaved { prev: args.prev });
    }
    if args.kit_text.is_some() {
        drop_kit_day(start, args.account_id);
    }
    if let Some(prev) = &args.prev
        && let Some(old) = &prev.token
        && old.as_str() != args.token
    {
        revoke_stale_token(state, start, args.account_id, old);
    }
    let gov = start.govs.authenticate(
        args.account_id,
        &state.lobby,
        now_of(start),
        args.receipt,
        args.view,
        args.checkout,
    );
    feed.signed_in(args.account_id, args.device_id, gov.clone());
    state.lobby = (start.fresh_gov)();
    state.current_device = Some((args.account_id.to_owned(), args.device_id.to_owned()));
    state.limit = None;
    publish_account(start, feed, args.account_id, &gov);
    if let Some(pending) = args.pending {
        let day = keys::kit_day_of(start.secrets.as_ref(), args.account_id);
        feed.kit_pending(args.account_id, pending, day);
    }
    Ok(start
        .govs
        .with_view(args.account_id, gov.session(), |_, _, view, checkout| {
            snapshot::account_view(view, checkout)
        })
        .expect("the account lane just installed these credentials"))
}

fn retire_other(state: &mut State, start: &Start, feed: &dyn Feed, other: &str) {
    for user in [
        keys::token_user(other),
        keys::account_key_user(other),
        keys::login_user(other),
    ] {
        if start.secrets.delete(&user).is_err() {
            log("sync: the retired account's keys were not all removed");
        }
    }
    if store::clear_current(start.fs.as_ref(), &start.paths).is_err() {
        log("sync: the retire did not clear the current account; the adopt rewrites it");
    }
    feed.signed_out(other);
    start.govs.remove(other);
    state.checkout = None;
    if state
        .current_device
        .as_ref()
        .is_some_and(|(held, _)| held == other)
    {
        state.current_device = None;
    }
}

fn signed_out_account() -> SyncAccount {
    SyncAccount {
        present: false,
        view: None,
        kit_pending: false,
        keys_store: SyncKeysStore::Keychain,
        unavailable: None,
    }
}

pub(super) fn account(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Ok(Reply::Account(signed_out_account()));
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Ok(Reply::Account(signed_out_account())),
        Err(_) => {
            return Ok(Reply::Account(SyncAccount {
                present: true,
                unavailable: Some(SyncUnavailable::KeysUnavailable),
                ..signed_out_account()
            }));
        }
    };
    let pending = match confirmed_pending_of(start, &current) {
        Ok(pending) => pending,
        Err(_) => {
            return Ok(Reply::Account(SyncAccount {
                present: true,
                unavailable: Some(SyncUnavailable::KeysUnavailable),
                ..signed_out_account()
            }));
        }
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let (viewed, _) = match hosted::account_stamped(&state.door, &gov, now_of(start), &token) {
        Ok(pair) => pair,
        Err(error) => {
            feed.refresh();
            if let Some(unavailable) = unavailable_of(&error) {
                return Ok(Reply::Account(SyncAccount {
                    present: true,
                    view: None,
                    kit_pending: pending,
                    keys_store: SyncKeysStore::Keychain,
                    unavailable: Some(unavailable),
                }));
            }
            if matches!(error, FlowError::Cancelled) {
                return Err(closing());
            }
            return Err(super::worker::flow_failure(&error));
        }
    };
    publish_account(start, feed, &current, &gov);
    let (checkout, unavailable) = match checkout_of(state, start, &gov, &current) {
        Ok(checkout) => (checkout, None),
        Err(error) => {
            if let Some(unavailable) = unavailable_of(&error) {
                (start.govs.checkout(&current), Some(unavailable))
            } else {
                feed.refresh();
                if matches!(error, FlowError::Cancelled) {
                    return Err(closing());
                }
                return Err(super::worker::flow_failure(&error));
            }
        }
    };
    let shown = start
        .govs
        .view(&current)
        .map_or(viewed, |(_, winner)| winner);
    feed.account_changed(&current, gov.session());
    feed.refresh();
    Ok(Reply::Account(SyncAccount {
        present: true,
        view: Some(snapshot::account_view(&shown, checkout)),
        kit_pending: pending,
        keys_store: SyncKeysStore::Keychain,
        unavailable,
    }))
}

fn checkout_of(
    state: &mut State,
    start: &Start,
    gov: &SharedGovernor,
    account: &str,
) -> Result<bool, FlowError> {
    if let Some((held, checkout)) = &state.checkout
        && *held == gov.session()
    {
        return Ok(*checkout);
    }
    let meta = hosted::meta(&state.door, gov, now_of(start))?;
    note_lobby_meta(state, start, &meta);
    let checkout = start.checkout && meta.checkout;
    state.checkout = Some((gov.session(), checkout));
    start
        .govs
        .note_checkout_for(account, gov.session(), checkout);
    Ok(checkout)
}

pub(super) fn note_lobby_meta(state: &State, start: &Start, meta: &MetaView) {
    if hosted::meta_clears_426(meta, &start.version) {
        state.lobby.lock().clear_stop(StopKind::ClientTooOld);
    }
}

pub(super) fn recheck_lobby(state: &mut State, start: &Start) {
    if state.lobby.lock().stopped() != Some(StopKind::ClientTooOld) {
        return;
    }
    let now = now_of(start);
    if state
        .lobby_meta_at
        .is_some_and(|at| now.as_u64() < at.as_u64().saturating_add(LOBBY_META_EVERY_MS))
    {
        return;
    }
    state.lobby_meta_at = Some(now);
    let lobby = state.lobby.clone();
    if let Ok(meta) = hosted::meta(&state.door, &lobby, now) {
        note_lobby_meta(state, start, &meta);
    }
}

const LOBBY_META_EVERY_MS: u64 = 3_600_000;

pub(super) fn redeem(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    code: &str,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first()),
        Err(_) => return Ok(Reply::Redeem(SyncRedeem::KeysUnavailable)),
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let out = match hosted::redeem(&state.door, &gov, now_of(start), &token, code) {
        Ok(pair) => pair,
        Err(error) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    match out {
        RedeemOut::Redeemed(view) => {
            publish_account(start, feed, &current, &gov);
            let checkout = checkout_of(state, start, &gov, &current)
                .unwrap_or_else(|_| start.govs.checkout(&current));
            let shown = start
                .govs
                .view(&current)
                .map_or(*view, |(_, winner)| winner);
            feed.account_changed(&current, gov.session());
            Ok(Reply::Redeem(SyncRedeem::Redeemed {
                account: Box::new(snapshot::account_view(&shown, checkout)),
            }))
        }
        RedeemOut::CodeUnknown => {
            feed.refresh();
            Ok(Reply::Redeem(SyncRedeem::CodeUnknown))
        }
        RedeemOut::CodeUsed => {
            feed.refresh();
            Ok(Reply::Redeem(SyncRedeem::CodeUsed))
        }
        RedeemOut::NotApplicable => {
            feed.refresh();
            Ok(Reply::Redeem(SyncRedeem::NotApplicable))
        }
    }
}

pub(super) fn billing(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first()),
        Err(_) => return Ok(Reply::Billing(SyncBilling::KeysUnavailable)),
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let viewed = match hosted::billing(&state.door, &gov, now_of(start), &token) {
        Ok(viewed) => viewed,
        Err(error) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    feed.refresh();
    let rows = viewed
        .subscriptions
        .iter()
        .map(|row| SyncBillingRow {
            status: row.status.clone(),
            until: row.until.as_u64(),
            ended_at: row.ended_at.map(|at| at.as_u64()),
        })
        .collect();
    Ok(Reply::Billing(SyncBilling::Listed { rows }))
}

pub(super) fn publish_assertion(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first()),
        Err(_) => return Err(keychain_unreadable()),
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let assertion = match hosted::publish_assertion(&state.door, &gov, now_of(start), &token) {
        Ok(assertion) => assertion,
        Err(error) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    feed.refresh();
    Ok(Reply::PublishAssertion(assertion))
}

pub(super) fn signout(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Ok(Reply::Signout(SyncSignout::SignedOut {
            revoked: false,
            keys_removed: true,
        }));
    };
    Ok(Reply::Signout(sign_out(
        state, start, feed, cancel, &current,
    )))
}

pub(super) fn sign_out(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    account: &str,
) -> SyncSignout {
    match confirmed_pending_of(start, account) {
        Ok(true) => return SyncSignout::KitPending,
        Ok(false) => {}
        Err(_) => return SyncSignout::KeysUnavailable,
    }
    if let Some(hold) = state.keys_hold.take() {
        let _ = hosted::signout(
            &state.door,
            &state.lobby,
            now_of(start),
            hold.token.expose(),
        );
    }
    state.recovering = None;
    state.limit = None;
    let token = match start.secrets.get(&keys::token_user(account)) {
        Ok(token) => token,
        Err(_) => return SyncSignout::KeysUnavailable,
    };
    let mut keys_removed = true;
    for user in [
        keys::token_user(account),
        keys::account_key_user(account),
        keys::login_user(account),
    ] {
        keys_removed &= start.secrets.delete(&user).is_ok();
    }
    if store::clear_current(start.fs.as_ref(), &start.paths).is_err() {
        log(
            "sync: the sign-out did not clear the current account; it stays until the next sign-in",
        );
    }
    feed.signed_out(account);
    let gov = start.govs.get_or(account, || (start.fresh_gov)());
    let stopped = gov.lock().stopped();
    let revoked = match (token, stopped) {
        (Some(token), stopped)
            if !matches!(
                stopped,
                Some(StopKind::Unauthorized | StopKind::ClientTooOld)
            ) =>
        {
            sign_out_call(state, start, feed, cancel, &gov, &token)
        }
        _ => false,
    };
    start.govs.remove(account);
    state.checkout = None;
    if state
        .current_device
        .as_ref()
        .is_some_and(|(held, _)| held == account)
    {
        state.current_device = None;
    }
    SyncSignout::SignedOut {
        revoked,
        keys_removed,
    }
}

fn sign_out_call(
    state: &State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    gov: &SharedGovernor,
    token: &str,
) -> bool {
    let now = now_of(start);
    match hosted::signout(&state.door, gov, now, token) {
        Ok(()) => {
            feed.refresh();
            true
        }
        Err(FlowError::Refused {
            retry_at: Some(at), ..
        }) if at.as_u64().saturating_sub(now.as_u64()) < 5_000 => {
            let wait = Duration::from_millis(at.as_u64().saturating_sub(now.as_u64()));
            let deadline = Instant::now() + wait;
            while Instant::now() < deadline {
                if cancel.is_shut() {
                    feed.refresh();
                    return false;
                }
                let slice = Duration::from_millis(50)
                    .min(deadline.saturating_duration_since(Instant::now()));
                std::thread::sleep(slice);
            }
            if cancel.is_shut() {
                feed.refresh();
                return false;
            }
            let retried = hosted::signout(&state.door, gov, now_of(start), token).is_ok();
            feed.refresh();
            retried
        }
        Err(_) => {
            feed.refresh();
            false
        }
    }
}

pub(super) fn keys_retry(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    choice: SyncKeysChoice,
) -> Result<Reply, IpcError> {
    let Some(hold) = state.keys_hold.take() else {
        return Ok(Reply::KeysRetry(SyncKeysRetry::Invalid));
    };
    match choice {
        SyncKeysChoice::Discard => {
            let _ = hosted::signout(
                &state.door,
                &state.lobby,
                now_of(start),
                hold.token.expose(),
            );
            let minted = hold.recovery.is_some() && hold.orphaned;
            if let Some(prev) = &hold.prev {
                discard_same_account(state, start, feed, &hold, prev);
            } else {
                for user in [
                    keys::token_user(&hold.account_id),
                    keys::account_key_user(&hold.account_id),
                    keys::login_user(&hold.account_id),
                    keys::recovery_pending_user(&hold.account_id),
                    keys::recovery_unconfirmed_user(&hold.account_id),
                ] {
                    let _ = start.secrets.delete(&user);
                }
            }
            if minted {
                drop_kit_day(start, &hold.account_id);
            }
            let pending = confirmed_pending_of(start, &hold.account_id).unwrap_or(false);
            let day = keys::kit_day_of(start.secrets.as_ref(), &hold.account_id);
            feed.kit_pending(&hold.account_id, pending, day);
            Ok(Reply::KeysRetry(SyncKeysRetry::Discarded {
                orphaned: hold.orphaned,
            }))
        }
        SyncKeysChoice::Retry => {
            let kit = hold.recovery.as_ref().map(encode_recovery);
            let candidate = kit
                .as_ref()
                .map(|kit| (hold.account_id.as_str(), kit.as_str()));
            match guard_adopt_with_kit(start, feed, candidate) {
                Ok(true) => {}
                Ok(false) => {
                    state.keys_hold = Some(hold);
                    return Ok(Reply::KeysRetry(SyncKeysRetry::KitPending));
                }
                Err(_) => {
                    state.keys_hold = Some(hold);
                    return Err(keychain_unreadable());
                }
            }
            let adopted = adopt(
                state,
                start,
                feed,
                Adopt {
                    account_id: &hold.account_id,
                    device_id: &hold.device_id,
                    token: hold.token.expose(),
                    account_key: &hold.account_key,
                    login: &hold.login,
                    kit_text: kit.as_ref().map(|kit| kit.as_str()),
                    view: &hold.view,
                    receipt: &hold.receipt,
                    checkout: hold.checkout,
                    pending: Some(kit.is_some()),
                    prev: hold.prev.clone(),
                },
            );
            match adopted {
                Ok(account) => {
                    note_pin(start, &hold.login, &hold.kdf);
                    Ok(Reply::KeysRetry(SyncKeysRetry::Retried {
                        account: Box::new(account),
                    }))
                }
                Err(_) => {
                    state.keys_hold = Some(hold);
                    Err(IpcError {
                        kind: ErrorKind::Io,
                        message: "the held keys were not saved".into(),
                    })
                }
            }
        }
    }
}
