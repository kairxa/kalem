use std::path::Path;

use super::auth::{password_too_weak, proves_no_commit};
use super::*;

pub(super) struct Credentials {
    pub(super) account: String,
    pub(super) token: Zeroizing<String>,
    pub(super) login: String,
    key: AccountKey,
}

pub(super) enum CredsRefused {
    Error(IpcError),
    Unavailable,
}

pub(super) fn credentials(start: &Start, feed: &dyn Feed) -> Result<Credentials, CredsRefused> {
    let Some(current) = feed.current_account() else {
        return Err(CredsRefused::Error(sign_in_first()));
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(CredsRefused::Error(sign_in_first())),
        Err(_) => return Err(CredsRefused::Unavailable),
    };
    let login = match start.secrets.get(&keys::login_user(&current)) {
        Ok(Some(login)) => (*login).clone(),
        Ok(None) => return Err(CredsRefused::Error(super::worker::keys_missing())),
        Err(_) => return Err(CredsRefused::Unavailable),
    };
    let key = match account_key_of(start, &current) {
        Ok(Some(key)) => key,
        Ok(None) => return Err(CredsRefused::Error(super::worker::keys_missing())),
        Err(_) => return Err(CredsRefused::Unavailable),
    };
    Ok(Credentials {
        account: current,
        token,
        login,
        key,
    })
}

pub(super) fn password_change(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    current_password: &str,
    new_password: &str,
    sign_out_others: bool,
) -> Result<Reply, IpcError> {
    hold_busy(state)?;
    let creds = match credentials(start, feed) {
        Ok(creds) => creds,
        Err(CredsRefused::Error(error)) => return Err(error),
        Err(CredsRefused::Unavailable) => {
            return Ok(Reply::PasswordChange(SyncPassword::KeysUnavailable));
        }
    };
    if password_too_weak(new_password, &creds.login) {
        return Ok(Reply::PasswordChange(SyncPassword::TooWeak));
    }
    let gov = start.govs.get_or(&creds.account, || (start.fresh_gov)());
    let (found, pin) = match params_checked(state, start, &gov, &creds.login) {
        Ok(found) => found,
        Err(ParamsRefused::Kdf) => return Ok(Reply::PasswordChange(SyncPassword::KdfRefused)),
        Err(ParamsRefused::Login) => {
            return Ok(Reply::PasswordChange(SyncPassword::BadCredentials));
        }
        Err(ParamsRefused::Flow(error)) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    let Some(scope) = login_scope(&creds.login) else {
        return Ok(Reply::PasswordChange(SyncPassword::BadCredentials));
    };
    let (auth_key, _) = derive_checked(
        cancel,
        &scope,
        current_password,
        &found.salt,
        &found.kdf,
        pin.as_ref(),
    )?;
    let server_salt: [u8; SALT_LEN] = match random_array::<SALT_LEN>() {
        Ok(salt) => *salt,
        Err(_) => return Err(no_randomness()),
    };
    let (new_auth_key, new_unlock_key) = derive_checked(
        cancel,
        &scope,
        new_password,
        &server_salt,
        &found.kdf,
        pin.as_ref(),
    )?;
    let wrap_pw = match seal_wrap_pw(&new_unlock_key, &scope, &creds.key) {
        Ok(wrap) => wrap,
        Err(_) => return Err(no_randomness()),
    };
    let out = hosted::password(
        &state.door,
        &gov,
        now_of(start),
        &creds.token,
        &auth_key,
        &server_salt,
        &found.kdf,
        &new_auth_key,
        &wrap_pw,
        sign_out_others,
    );
    feed.refresh();
    match out {
        Ok(PasswordOut::Changed) => {
            note_pin(start, &creds.login, &found.kdf);
            Ok(Reply::PasswordChange(SyncPassword::Changed))
        }
        Ok(PasswordOut::BadCredentials) => Ok(Reply::PasswordChange(SyncPassword::BadCredentials)),
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn recovery_rotate(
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
            return Ok(Reply::RecoveryRotate(SyncRotate::KeysUnavailable));
        }
    };
    match pending_of(start, &creds.account) {
        Ok(false) => {}
        Ok(true) => return Ok(Reply::RecoveryRotate(SyncRotate::KitPending)),
        Err(_) => return Ok(Reply::RecoveryRotate(SyncRotate::KeysUnavailable)),
    }
    let gov = start.govs.get_or(&creds.account, || (start.fresh_gov)());
    let (found, pin) = match params_checked(state, start, &gov, &creds.login) {
        Ok(found) => found,
        Err(ParamsRefused::Kdf) => return Ok(Reply::RecoveryRotate(SyncRotate::KdfRefused)),
        Err(ParamsRefused::Login) => {
            return Ok(Reply::RecoveryRotate(SyncRotate::BadCredentials));
        }
        Err(ParamsRefused::Flow(error)) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    let Some(scope) = login_scope(&creds.login) else {
        return Ok(Reply::RecoveryRotate(SyncRotate::BadCredentials));
    };
    let (auth_key, _) = derive_checked(
        cancel,
        &scope,
        password,
        &found.salt,
        &found.kdf,
        pin.as_ref(),
    )?;
    let recovery = match new_recovery() {
        Ok(recovery) => recovery,
        Err(_) => return Err(no_randomness()),
    };
    let next_auth = recovery_auth(&recovery);
    let wrap_rec = match seal_wrap_rec(&recovery_unseal(&recovery), &scope, &creds.key) {
        Ok(wrap) => wrap,
        Err(_) => return Err(no_randomness()),
    };
    let kit = encode_recovery(&recovery);
    if start
        .secrets
        .set(&keys::recovery_pending_user(&creds.account), &kit)
        .is_err()
    {
        return Err(kit_not_saved());
    }
    let out = hosted::recovery(
        &state.door,
        &gov,
        now_of(start),
        &creds.token,
        &auth_key,
        &next_auth,
        &wrap_rec,
    );
    feed.refresh();
    match out {
        Ok(RecoveryOut::Rotated) => {
            drop_kit_day(start, &creds.account);
            feed.kit_pending(&creds.account, true, None);
            Ok(Reply::RecoveryRotate(SyncRotate::Rotated))
        }
        Ok(RecoveryOut::BadCredentials) => {
            drop_pending(start, &creds.account);
            Ok(Reply::RecoveryRotate(SyncRotate::BadCredentials))
        }
        Err(error) if proves_no_commit(&error) => {
            drop_pending(start, &creds.account);
            Err(flow_error(error))
        }
        Err(_) => {
            drop_kit_day(start, &creds.account);
            feed.kit_pending(&creds.account, true, None);
            Ok(Reply::RecoveryRotate(SyncRotate::Unknown))
        }
    }
}

pub(super) fn kit(state: &State, start: &Start, feed: &dyn Feed) -> Result<Reply, IpcError> {
    if state.keys_hold.is_some() {
        return Ok(Reply::Kit(None));
    }
    let Some(current) = feed.current_account() else {
        return Ok(Reply::Kit(None));
    };
    let pending = match start.secrets.get(&keys::recovery_pending_user(&current)) {
        Ok(pending) => pending,
        Err(_) => return Err(keychain_unreadable()),
    };
    let login = match start.secrets.get(&keys::login_user(&current)) {
        Ok(login) => login,
        Err(_) => return Err(keychain_unreadable()),
    };
    match (pending, login) {
        (Some(key), Some(login)) => Ok(Reply::Kit(Some(SyncKit {
            login: display_login(&login),
            key: (*key).clone(),
            unconfirmed: unconfirmed_of(start, &current),
        }))),
        _ => Ok(Reply::Kit(None)),
    }
}

pub(super) fn kit_done(state: &State, start: &Start, feed: &dyn Feed) -> Result<Reply, IpcError> {
    if state.keys_hold.is_some() {
        return Ok(Reply::KitDone);
    }
    let Some(current) = feed.current_account() else {
        return Ok(Reply::KitDone);
    };
    let day = store::utc_day_string((start.wall)());
    let kept = day.as_deref().is_some_and(|day| {
        start
            .secrets
            .set(&keys::kit_saved_day_user(&current), day)
            .is_ok()
    });
    if !kept {
        return Err(IpcError {
            kind: ErrorKind::Io,
            message: "the confirmed kit's saved day was not saved".into(),
        });
    }
    if start
        .secrets
        .delete(&keys::recovery_unconfirmed_user(&current))
        .is_err()
        || start
            .secrets
            .delete(&keys::recovery_pending_user(&current))
            .is_err()
    {
        return Err(IpcError {
            kind: ErrorKind::Io,
            message: "the confirmed kit was not cleared".into(),
        });
    }
    feed.kit_pending(&current, false, day);
    Ok(Reply::KitDone)
}

pub(super) fn kit_save(
    state: &State,
    start: &Start,
    feed: &dyn Feed,
    path: &str,
) -> Result<Reply, IpcError> {
    if state.keys_hold.is_some() {
        return Err(no_kit_to_save());
    }
    let Some(current) = feed.current_account() else {
        return Err(no_kit_to_save());
    };
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(not_a_plain_file());
    }
    match start.fs.is_link(path) {
        Ok(false) => {}
        Ok(true) => return Err(not_a_plain_file()),
        Err(_) => return Err(kit_not_written()),
    }
    match start.fs.stat(path) {
        Ok(None) => {}
        Ok(Some(entry)) if entry.is_file => {}
        Ok(Some(_)) => return Err(not_a_plain_file()),
        Err(_) => return Err(kit_not_written()),
    }
    let pending = match start.secrets.get(&keys::recovery_pending_user(&current)) {
        Ok(pending) => pending,
        Err(_) => return Err(keychain_unreadable()),
    };
    let login = match start.secrets.get(&keys::login_user(&current)) {
        Ok(login) => login,
        Err(_) => return Err(keychain_unreadable()),
    };
    let (Some(key), Some(login)) = (pending, login) else {
        return Err(no_kit_to_save());
    };
    let text = Zeroizing::new(kit_text(&display_login(&login), &key));
    match start.fs.write_secret(path, text.as_bytes()) {
        Ok(()) => Ok(Reply::KitSave),
        Err(_) => Err(kit_not_written()),
    }
}

fn kit_text(login: &str, key: &str) -> String {
    format!("Your recovery kit\nLogin: {login}\nRecovery key: {key}\n")
}

fn no_kit_to_save() -> IpcError {
    IpcError {
        kind: ErrorKind::Invalid,
        message: "no recovery kit waits to save".into(),
    }
}

fn not_a_plain_file() -> IpcError {
    IpcError {
        kind: ErrorKind::Invalid,
        message: "the kit saves to a plain file only".into(),
    }
}

fn kit_not_written() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "the kit was not written to the chosen file".into(),
    }
}
