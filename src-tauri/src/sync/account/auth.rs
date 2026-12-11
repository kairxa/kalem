use super::*;

pub(super) fn derive_checked(
    cancel: &DoorCancel,
    scope: &str,
    password: &str,
    server_salt: &[u8; SALT_LEN],
    kdf: &KdfParams,
    pinned: Option<&KdfParams>,
) -> Result<(AuthKey, UnlockKey), IpcError> {
    if cancel.is_shut() {
        return Err(closing());
    }
    let derived = master(password, &salt(scope, server_salt), kdf, pinned);
    if cancel.is_shut() {
        return Err(closing());
    }
    match derived {
        Ok(master) => Ok((auth_key(&master), unlock_key(&master))),
        Err(_) => Err(IpcError {
            kind: ErrorKind::Internal,
            message: "the password hash failed".into(),
        }),
    }
}

fn pin_of(start: &Start, login: &str) -> Option<KdfParams> {
    match store::read_pins(start.fs.as_ref(), &start.paths) {
        Ok(pins) => pinned(&pins, login),
        Err(_) => {
            log("sync: the pins file does not read; the sign-in runs unpinned");
            None
        }
    }
}

pub(super) fn note_pin(start: &Start, login: &str, kdf: &KdfParams) {
    let pins = match store::read_pins(start.fs.as_ref(), &start.paths) {
        Ok(pins) => pins,
        Err(_) => {
            log("sync: the pin was not saved; the next sign-in runs unpinned");
            return;
        }
    };
    let next = match pin_accepted(&pins, login, kdf) {
        Ok(next) => next,
        Err(_) => {
            log("sync: the pin was not saved; the next sign-in runs unpinned");
            return;
        }
    };
    if store::write_pins(start.fs.as_ref(), &start.paths, &next).is_err() {
        log("sync: the pin was not saved; the next sign-in runs unpinned");
    }
}

fn fresh_kdf(state: &mut State, start: &Start) -> Result<(KdfParams, MetaView), FlowError> {
    let meta = hosted::meta(&state.door, &state.lobby, now_of(start))?;
    Ok((
        KdfParams {
            m: meta.kdf_floor.m.max(KDF_FLOOR.m),
            t: meta.kdf_floor.t.max(KDF_FLOOR.t),
            p: KDF_FLOOR.p,
        },
        meta,
    ))
}

pub(super) fn fresh_kdf_for_pin(fresh: KdfParams, pin: Option<&KdfParams>) -> KdfParams {
    let Some(pin) = pin else {
        return fresh;
    };
    KdfParams {
        m: fresh.m.max(pin.m).min(KDF_CEILING.m),
        t: fresh.t.max(pin.t).min(KDF_CEILING.t),
        p: KDF_FLOOR.p,
    }
}

pub(super) fn signup_start(state: &mut State, start: &Start) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    recheck_lobby(state, start);
    match hosted::challenge(&state.door, &state.lobby, now_of(start)) {
        Ok(asked) => {
            state.challenge = Some(asked);
            Ok(Reply::SignupStart(SyncChallengeStart {}))
        }
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn challenge_poll(state: &mut State, start: &Start) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    let Some(held) = state.challenge.as_ref().map(|held| held.id.clone()) else {
        return Ok(Reply::ChallengePoll(SyncChallengePoll::Gone));
    };
    match hosted::challenge_poll(&state.door, &state.lobby, now_of(start), &held) {
        Ok(HostedPoll::Passed) => Ok(Reply::ChallengePoll(SyncChallengePoll::Passed)),
        Ok(HostedPoll::Pending) => Ok(Reply::ChallengePoll(SyncChallengePoll::Pending)),
        Ok(HostedPoll::Gone) => {
            state.challenge = None;
            Ok(Reply::ChallengePoll(SyncChallengePoll::Gone))
        }
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn password_too_weak(password: &str, login: &str) -> bool {
    password.trim().is_empty() || !password_is_strong(password, login)
}

pub(super) fn signup_finish(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    login: &SyncLogin,
    password: &str,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    if probe_store(start, feed).is_err() {
        return Ok(Reply::SignupFinish(SyncSignup::KeysUnavailable));
    }
    match guard_adopt(start, feed) {
        Ok(true) => {}
        Ok(false) => return Ok(Reply::SignupFinish(SyncSignup::KitPending)),
        Err(_) => return Ok(Reply::SignupFinish(SyncSignup::KeysUnavailable)),
    }
    let Some(challenge) = state.challenge.as_ref().map(|held| held.id.clone()) else {
        return Ok(Reply::SignupFinish(SyncSignup::NoChallenge));
    };
    let Some(scope) = login_scope(&login.value) else {
        return Ok(Reply::SignupFinish(SyncSignup::LoginInvalid));
    };
    if password_too_weak(password, &login.value) {
        return Ok(Reply::SignupFinish(SyncSignup::TooWeak));
    }
    let (fresh, meta) = match fresh_kdf(state, start) {
        Ok(found) => found,
        Err(error) => return Err(flow_error(error)),
    };
    let pin = pin_of(start, &login.value);
    let kdf = fresh_kdf_for_pin(fresh, pin.as_ref());
    let server_salt: [u8; SALT_LEN] = match random_array::<SALT_LEN>() {
        Ok(salt) => *salt,
        Err(_) => return Err(no_randomness()),
    };
    let (auth_key, unlock_key) =
        derive_checked(cancel, &scope, password, &server_salt, &kdf, pin.as_ref())?;
    let account_key = match new_account_key() {
        Ok(key) => key,
        Err(_) => return Err(no_randomness()),
    };
    let recovery = match new_recovery() {
        Ok(recovery) => recovery,
        Err(_) => return Err(no_randomness()),
    };
    let recovery_auth = recovery_auth(&recovery);
    let wrap_pw = match seal_wrap_pw(&unlock_key, &scope, &account_key) {
        Ok(wrap) => wrap,
        Err(_) => return Err(no_randomness()),
    };
    let wrap_rec = match seal_wrap_rec(&recovery_unseal(&recovery), &scope, &account_key) {
        Ok(wrap) => wrap,
        Err(_) => return Err(no_randomness()),
    };
    let args = Signup {
        challenge: &challenge,
        login: &login.value,
        salt: &server_salt,
        kdf: &kdf,
        auth_key: &auth_key,
        recovery_auth: &recovery_auth,
        wrap_pw: &wrap_pw,
        wrap_rec: &wrap_rec,
        platform: start.platform,
    };
    match hosted::signup(&state.door, &state.lobby, now_of(start), &args) {
        Ok(SignupOut::SignedUp(signed, receipt)) => {
            state.challenge = None;
            note_pin(start, &login.value, &kdf);
            let kit = encode_recovery(&recovery);
            let adopted = adopt(
                state,
                start,
                feed,
                Adopt {
                    account_id: &signed.account_id,
                    device_id: &signed.device_id,
                    token: signed.token.expose(),
                    account_key: &account_key,
                    login: &login.value,
                    kit_text: Some(&kit),
                    view: &signed.account,
                    receipt: &receipt,
                    checkout: start.checkout && meta.checkout,
                    pending: Some(true),
                    prev: prev_for_adopt(start, feed, &signed.account_id),
                },
            );
            match adopted {
                Ok(account) => Ok(Reply::SignupFinish(SyncSignup::SignedUp {
                    account: Box::new(account),
                })),
                Err(failed) => {
                    state.keys_hold = Some(KeysHold {
                        token: signed.token,
                        account_key,
                        recovery: Some(recovery),
                        login: login.value.clone(),
                        kdf,
                        account_id: signed.account_id.clone(),
                        device_id: signed.device_id.clone(),
                        view: signed.account.clone(),
                        receipt,
                        checkout: start.checkout && meta.checkout,
                        orphaned: true,
                        prev: failed.prev,
                        at: now_of(start),
                    });
                    Ok(Reply::SignupFinish(SyncSignup::KeysNotSaved))
                }
            }
        }
        Ok(SignupOut::LoginTaken) => Ok(Reply::SignupFinish(SyncSignup::LoginTaken)),
        Ok(SignupOut::LoginInvalid) => Ok(Reply::SignupFinish(SyncSignup::LoginInvalid)),
        Ok(SignupOut::Closing) => Ok(Reply::SignupFinish(SyncSignup::Closing)),
        Ok(SignupOut::NoChallenge) => {
            state.challenge = None;
            Ok(Reply::SignupFinish(SyncSignup::NoChallenge))
        }
        Ok(SignupOut::KdfTooWeak) => Ok(Reply::SignupFinish(SyncSignup::KdfRefused)),
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn params_checked(
    state: &State,
    start: &Start,
    gov: &SharedGovernor,
    login: &str,
) -> Result<(ServerParams, Option<KdfParams>), ParamsRefused> {
    let pin = pin_of(start, login);
    match hosted::params(&state.door, gov, now_of(start), login, pin.as_ref()) {
        Ok(ParamsOut::Params(found)) => Ok((found, pin)),
        Ok(ParamsOut::KdfRefused(_)) => Err(ParamsRefused::Kdf),
        Ok(ParamsOut::LoginInvalid) => Err(ParamsRefused::Login),
        Err(error) => Err(ParamsRefused::Flow(error)),
    }
}

pub(super) enum ParamsRefused {
    Kdf,
    Login,
    Flow(FlowError),
}

pub(super) fn signin(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    login: &str,
    password: &str,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    if probe_store(start, feed).is_err() {
        return Ok(Reply::Signin(SyncSignin::KeysUnavailable));
    }
    match guard_adopt(start, feed) {
        Ok(true) => {}
        Ok(false) => return Ok(Reply::Signin(SyncSignin::KitPending)),
        Err(_) => return Ok(Reply::Signin(SyncSignin::KeysUnavailable)),
    }
    recheck_lobby(state, start);
    let lobby = state.lobby.clone();
    let (found, pin) = match params_checked(state, start, &lobby, login) {
        Ok(found) => found,
        Err(ParamsRefused::Kdf) => return Ok(Reply::Signin(SyncSignin::KdfRefused)),
        Err(ParamsRefused::Login) => return Ok(Reply::Signin(SyncSignin::BadCredentials)),
        Err(ParamsRefused::Flow(error)) => return Err(flow_error(error)),
    };
    let Some(scope) = login_scope(login) else {
        return Ok(Reply::Signin(SyncSignin::BadCredentials));
    };
    let (auth_key, unlock_key) = derive_checked(
        cancel,
        &scope,
        password,
        &found.salt,
        &found.kdf,
        pin.as_ref(),
    )?;
    match hosted::signin(
        &state.door,
        &state.lobby,
        now_of(start),
        login,
        &auth_key,
        start.platform,
        None,
    ) {
        Ok(SigninOut::SignedIn(signed, receipt)) => {
            let account_key = match open_wrap_pw(&unlock_key, &scope, &signed.wrap_pw) {
                Ok(key) => key,
                Err(_) => {
                    return Err(IpcError {
                        kind: ErrorKind::Internal,
                        message: "the account key does not open".into(),
                    });
                }
            };
            note_pin(start, login, &found.kdf);
            let adopted = adopt(
                state,
                start,
                feed,
                Adopt {
                    account_id: &signed.account_id,
                    device_id: &signed.device_id,
                    token: signed.token.expose(),
                    account_key: &account_key,
                    login,
                    kit_text: None,
                    view: &signed.account,
                    receipt: &receipt,
                    checkout: false,
                    pending: None,
                    prev: prev_for_adopt(start, feed, &signed.account_id),
                },
            );
            match adopted {
                Ok(account) => Ok(Reply::Signin(SyncSignin::SignedIn { account })),
                Err(failed) => {
                    state.keys_hold = Some(KeysHold {
                        token: signed.token,
                        account_key,
                        recovery: None,
                        login: login.to_owned(),
                        kdf: found.kdf,
                        account_id: signed.account_id.clone(),
                        device_id: signed.device_id.clone(),
                        view: signed.account.clone(),
                        receipt,
                        checkout: false,
                        orphaned: false,
                        prev: failed.prev,
                        at: now_of(start),
                    });
                    Ok(Reply::Signin(SyncSignin::KeysNotSaved))
                }
            }
        }
        Ok(SigninOut::BadCredentials) => Ok(Reply::Signin(SyncSignin::BadCredentials)),
        Ok(SigninOut::DeviceLimit(devices)) => {
            let rows = devices
                .iter()
                .map(|row| SyncLimitDevice {
                    id: row.id.clone(),
                    platform: crate::sync::snapshot::FromEngine::from_engine(row.platform),
                    added_day: row.created_day.clone(),
                    seen_day: row.seen_day.clone(),
                })
                .collect();
            state.limit = Some(LimitHold {
                devices,
                auth_key,
                unlock_key,
                login: login.to_owned(),
                scope,
                kdf: found.kdf,
                at: now_of(start),
            });
            Ok(Reply::Signin(SyncSignin::DeviceLimit { devices: rows }))
        }
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn signin_replace(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    id: &str,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    if probe_store(start, feed).is_err() {
        return Ok(Reply::SigninReplace(SyncSignin::KeysUnavailable));
    }
    match guard_adopt(start, feed) {
        Ok(true) => {}
        Ok(false) => return Ok(Reply::SigninReplace(SyncSignin::KitPending)),
        Err(_) => return Ok(Reply::SigninReplace(SyncSignin::KeysUnavailable)),
    }
    let live = match &state.limit {
        Some(held) => !expired(held.at, now_of(start)),
        None => false,
    };
    if !live {
        state.limit = None;
        return Ok(Reply::SigninReplace(SyncSignin::Invalid));
    }
    let held = state.limit.as_ref().expect("the hold stood");
    if !held.devices.iter().any(|row| row.id == id) {
        return Ok(Reply::SigninReplace(SyncSignin::Invalid));
    }
    let login = held.login.clone();
    let out = hosted::signin(
        &state.door,
        &state.lobby.clone(),
        now_of(start),
        &login,
        &state.limit.as_ref().expect("the hold stood").auth_key,
        start.platform,
        Some(id),
    );
    match out {
        Ok(SigninOut::SignedIn(signed, receipt)) => {
            let held = state.limit.take().expect("the hold stood");
            let account_key = match open_wrap_pw(&held.unlock_key, &held.scope, &signed.wrap_pw) {
                Ok(key) => key,
                Err(_) => {
                    return Err(IpcError {
                        kind: ErrorKind::Internal,
                        message: "the account key does not open".into(),
                    });
                }
            };
            note_pin(start, &held.login, &held.kdf);
            let adopted = adopt(
                state,
                start,
                feed,
                Adopt {
                    account_id: &signed.account_id,
                    device_id: &signed.device_id,
                    token: signed.token.expose(),
                    account_key: &account_key,
                    login: &held.login,
                    kit_text: None,
                    view: &signed.account,
                    receipt: &receipt,
                    checkout: false,
                    pending: None,
                    prev: prev_for_adopt(start, feed, &signed.account_id),
                },
            );
            match adopted {
                Ok(account) => Ok(Reply::SigninReplace(SyncSignin::SignedIn { account })),
                Err(failed) => {
                    state.keys_hold = Some(KeysHold {
                        token: signed.token,
                        account_key,
                        recovery: None,
                        login: held.login.clone(),
                        kdf: held.kdf,
                        account_id: signed.account_id.clone(),
                        device_id: signed.device_id.clone(),
                        view: signed.account.clone(),
                        receipt,
                        checkout: false,
                        orphaned: false,
                        prev: failed.prev,
                        at: now_of(start),
                    });
                    Ok(Reply::SigninReplace(SyncSignin::KeysNotSaved))
                }
            }
        }
        Ok(SigninOut::BadCredentials) => {
            state.limit = None;
            Ok(Reply::SigninReplace(SyncSignin::BadCredentials))
        }
        Ok(SigninOut::DeviceLimit(devices)) => {
            let rows = devices
                .iter()
                .map(|row| SyncLimitDevice {
                    id: row.id.clone(),
                    platform: crate::sync::snapshot::FromEngine::from_engine(row.platform),
                    added_day: row.created_day.clone(),
                    seen_day: row.seen_day.clone(),
                })
                .collect();
            if let Some(held) = state.limit.as_mut() {
                held.devices = devices;
                held.at = now_of(start);
            }
            Ok(Reply::SigninReplace(SyncSignin::DeviceLimit {
                devices: rows,
            }))
        }
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn recover_begin(
    state: &mut State,
    start: &Start,
    login: &str,
    recovery_key: &str,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    let recovery_key = Zeroizing::new(recovery_key.replace(['\r', '\n'], ""));
    let recovery = match decode_recovery(&recovery_key) {
        Ok(recovery) => recovery,
        Err(_) => return Ok(Reply::RecoverBegin(SyncRecoverBegin::KeyInvalid)),
    };
    recheck_lobby(state, start);
    let lobby = state.lobby.clone();
    let begun = match hosted::recover_begin(
        &state.door,
        &lobby,
        now_of(start),
        login,
        &recovery_auth(&recovery),
    ) {
        Ok(RecoverBeginOut::Begun(begun)) => begun,
        Ok(RecoverBeginOut::BadCredentials) => {
            return Ok(Reply::RecoverBegin(SyncRecoverBegin::BadCredentials));
        }
        Err(error) => return Err(flow_error(error)),
    };
    let scope = login_scope(login).unwrap_or_default();
    let account_key = match open_wrap_rec(&recovery_unseal(&recovery), &scope, &begun.wrap_rec) {
        Ok(key) => key,
        Err(_) => {
            return Err(IpcError {
                kind: ErrorKind::Internal,
                message: "the account key does not open".into(),
            });
        }
    };
    state.recovering = Some(Recovering {
        login: login.to_owned(),
        account_id: begun.account_id,
        ticket: begun.ticket,
        account_key,
        at: now_of(start),
    });
    Ok(Reply::RecoverBegin(SyncRecoverBegin::Begun))
}

pub(super) fn proves_no_commit(error: &FlowError) -> bool {
    matches!(error, FlowError::Refused { .. } | FlowError::Stopped(_))
}

#[allow(
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 156 lines"
)]
pub(super) fn recover_finish(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    new_password: &str,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    if probe_store(start, feed).is_err() {
        return Ok(Reply::RecoverFinish(SyncRecoverFinish::KeysUnavailable));
    }
    let live = match &state.recovering {
        Some(held) => !expired(held.at, now_of(start)),
        None => false,
    };
    if !live {
        state.recovering = None;
        return Ok(Reply::RecoverFinish(SyncRecoverFinish::NoRecovery));
    }
    match guard_adopt(start, feed) {
        Ok(true) => {}
        Ok(false) => return Ok(Reply::RecoverFinish(SyncRecoverFinish::KitPending)),
        Err(_) => return Ok(Reply::RecoverFinish(SyncRecoverFinish::KeysUnavailable)),
    }
    let login = state
        .recovering
        .as_ref()
        .expect("the recovery stood")
        .login
        .clone();
    let account_id = state
        .recovering
        .as_ref()
        .expect("the recovery stood")
        .account_id
        .clone();
    if password_too_weak(new_password, &login) {
        return Ok(Reply::RecoverFinish(SyncRecoverFinish::TooWeak));
    }
    let Some(scope) = login_scope(&login) else {
        return Err(IpcError {
            kind: ErrorKind::Internal,
            message: "the stored login does not fold".into(),
        });
    };
    let (fresh, meta) = match fresh_kdf(state, start) {
        Ok(found) => found,
        Err(error) => return Err(flow_error(error)),
    };
    let server_salt: [u8; SALT_LEN] = match random_array::<SALT_LEN>() {
        Ok(salt) => *salt,
        Err(_) => return Err(no_randomness()),
    };
    let pin = pin_of(start, &login);
    let kdf = fresh_kdf_for_pin(fresh, pin.as_ref());
    let (auth_key, unlock_key) = derive_checked(
        cancel,
        &scope,
        new_password,
        &server_salt,
        &kdf,
        pin.as_ref(),
    )?;
    let held = state.recovering.as_ref().expect("the recovery stood");
    let wrap_pw = match seal_wrap_pw(&unlock_key, &scope, &held.account_key) {
        Ok(wrap) => wrap,
        Err(_) => return Err(no_randomness()),
    };
    let recovery = match new_recovery() {
        Ok(recovery) => recovery,
        Err(_) => return Err(no_randomness()),
    };
    let next_auth = recovery_auth(&recovery);
    let wrap_rec = match seal_wrap_rec(&recovery_unseal(&recovery), &scope, &held.account_key) {
        Ok(wrap) => wrap,
        Err(_) => return Err(no_randomness()),
    };
    let kit = encode_recovery(&recovery);
    if start
        .secrets
        .set(&keys::recovery_pending_user(&account_id), &kit)
        .is_err()
    {
        return Err(kit_not_saved());
    }
    let held = state.recovering.take().expect("the recovery stood");
    let pair = RecoveryPair {
        recovery_auth: &next_auth,
        wrap_rec: &wrap_rec,
    };
    let args = FinishArgs {
        ticket: &held.ticket,
        salt: &server_salt,
        kdf: &kdf,
        auth_key: &auth_key,
        wrap_pw: &wrap_pw,
        recovery: Some(pair),
        platform: start.platform,
    };
    match hosted::recover_finish(&state.door, &state.lobby.clone(), now_of(start), &args) {
        Ok(RecoverFinishOut::Finished(finished, receipt)) => {
            let _ = start
                .secrets
                .delete(&keys::recovery_unconfirmed_user(&account_id));
            note_pin(start, &login, &kdf);
            let adopted = adopt(
                state,
                start,
                feed,
                Adopt {
                    account_id: &account_id,
                    device_id: &finished.device_id,
                    token: finished.token.expose(),
                    account_key: &held.account_key,
                    login: &login,
                    kit_text: Some(&kit),
                    view: &finished.account,
                    receipt: &receipt,
                    checkout: start.checkout && meta.checkout,
                    pending: Some(true),
                    prev: prev_for_adopt(start, feed, &account_id),
                },
            );
            match adopted {
                Ok(account) => Ok(Reply::RecoverFinish(SyncRecoverFinish::Finished {
                    account: Box::new(account),
                })),
                Err(failed) => {
                    state.keys_hold = Some(KeysHold {
                        token: finished.token,
                        account_key: held.account_key,
                        recovery: Some(recovery),
                        login,
                        kdf,
                        account_id: account_id.clone(),
                        device_id: finished.device_id.clone(),
                        view: finished.account.clone(),
                        receipt,
                        checkout: start.checkout && meta.checkout,
                        orphaned: true,
                        prev: failed.prev,
                        at: now_of(start),
                    });
                    Ok(Reply::RecoverFinish(SyncRecoverFinish::KeysNotSaved))
                }
            }
        }
        Ok(RecoverFinishOut::Ticket) => {
            drop_pending(start, &account_id);
            Ok(Reply::RecoverFinish(SyncRecoverFinish::Ticket))
        }
        Err(error) if proves_no_commit(&error) => {
            drop_pending(start, &account_id);
            Err(flow_error(error))
        }
        Err(_) => {
            let _ = start
                .secrets
                .set(&keys::recovery_unconfirmed_user(&account_id), "unconfirmed");
            drop_kit_day(start, &account_id);
            let pending = confirmed_pending_of(start, &account_id).unwrap_or(false);
            feed.kit_pending(&account_id, pending, None);
            Ok(Reply::RecoverFinish(SyncRecoverFinish::Unknown))
        }
    }
}

pub(super) fn discard_same_account(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    hold: &KeysHold,
    prev: &PrevItems,
) {
    for (user, before) in [
        (keys::token_user(&hold.account_id), &prev.token),
        (keys::account_key_user(&hold.account_id), &prev.key),
        (keys::login_user(&hold.account_id), &prev.login),
        (keys::recovery_pending_user(&hold.account_id), &prev.pending),
    ] {
        if start.secrets.get(&user).unwrap_or(None).as_ref() == before.as_ref() {
            continue;
        }
        match before {
            Some(text) => {
                if start.secrets.set(&user, text).is_err() {
                    let _ = start.secrets.delete(&user);
                }
            }
            None => {
                let _ = start.secrets.delete(&user);
            }
        }
    }
    let back = |user: &str| start.secrets.get(user).unwrap_or(None);
    let usable = back(&keys::token_user(&hold.account_id)).as_ref() == prev.token.as_ref()
        && back(&keys::account_key_user(&hold.account_id)).as_ref() == prev.key.as_ref()
        && back(&keys::login_user(&hold.account_id)).as_ref() == prev.login.as_ref()
        && prev.token.is_some()
        && prev.key.is_some();
    if usable {
        return;
    }
    if let Some(old) = &prev.token
        && old.as_str() != hold.token.expose()
    {
        revoke_stale_token(state, start, &hold.account_id, old);
    }
    if store::clear_current(start.fs.as_ref(), &start.paths).is_err() {
        log("sync: the discard did not clear the current account; it stays until the next sign-in");
    }
    feed.signed_out(&hold.account_id);
    start.govs.remove(&hold.account_id);
    state.checkout = None;
    if state
        .current_device
        .as_ref()
        .is_some_and(|(held, _)| held == &hold.account_id)
    {
        state.current_device = None;
    }
}

pub(super) fn challenge_open(state: &State, start: &Start) -> Result<Reply, IpcError> {
    let Some(held) = &state.challenge else {
        return Err(IpcError {
            kind: ErrorKind::Invalid,
            message: "no challenge is waiting".into(),
        });
    };
    if !check(Link::Challenge, &held.url, &start.pin_host) {
        return Ok(Reply::ChallengeOpen(SyncOpen::Refused));
    }
    #[cfg(kalem_staging)]
    if std::env::var_os("KALEM_STAGING_E2E_CHALLENGE").as_deref() == Some(std::ffi::OsStr::new("1"))
    {
        let opened = state
            .door
            .solve_staging_challenge(&state.lobby, now_of(start), &held.id)
            == Some(204);
        return Ok(Reply::ChallengeOpen(if opened {
            SyncOpen::Opened
        } else {
            SyncOpen::Refused
        }));
    }
    Ok(Reply::ChallengeOpen(open_url(start, &held.url)))
}
