use super::session::sign_out;
use super::*;

fn canonical_device_id(id: &str) -> Option<String> {
    let lower = id.to_ascii_lowercase();
    decode_id(&lower).map(|_| lower)
}

pub(super) fn devices(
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
        Err(_) => return Ok(Reply::Devices(SyncDevices::KeysUnavailable)),
    };
    let key = match account_key_of(start, &current) {
        Ok(key) => key,
        Err(_) => return Ok(Reply::Devices(SyncDevices::KeysUnavailable)),
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let rows = match hosted::devices(&state.door, &gov, now_of(start), &token) {
        Ok(rows) => rows,
        Err(error) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    feed.refresh();
    if let Some(row) = rows.iter().find(|row| row.current) {
        state.current_device = Some((current.clone(), row.id.clone()));
    }
    let devices = rows
        .iter()
        .map(|row| SyncDevice {
            id: row.id.clone(),
            platform: crate::sync::snapshot::FromEngine::from_engine(row.platform),
            label: open_label(key.as_ref(), &current, row),
            added_day: row.created_day.clone(),
            seen_day: row.seen_day.clone(),
            this: row.current,
        })
        .collect();
    Ok(Reply::Devices(SyncDevices::Listed { devices }))
}

fn open_label(key: Option<&AccountKey>, account: &str, row: &Device) -> Option<String> {
    let sealed = row.label.as_ref()?;
    open_device_label(key?, account, &row.id, sealed).ok()
}

pub(super) fn device_label(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    id: &str,
    label: &str,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let Some(id) = canonical_device_id(id) else {
        return Ok(Reply::DeviceLabel(SyncDeviceLabel::Gone));
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first()),
        Err(_) => return Ok(Reply::DeviceLabel(SyncDeviceLabel::KeysUnavailable)),
    };
    let key = match account_key_of(start, &current) {
        Ok(Some(key)) => key,
        Ok(None) => return Err(super::worker::keys_missing()),
        Err(_) => return Ok(Reply::DeviceLabel(SyncDeviceLabel::KeysUnavailable)),
    };
    let sealed = match seal_device_label(&key, &current, &id, label, start.platform) {
        Ok(sealed) => sealed,
        Err(_) => {
            return Err(IpcError {
                kind: ErrorKind::Internal,
                message: "the system gave no randomness for the label".into(),
            });
        }
    };
    if sealed.len() > 1024 {
        return Ok(Reply::DeviceLabel(SyncDeviceLabel::TooLong));
    }
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let out = match hosted::device_patch(&state.door, &gov, now_of(start), &token, &id, &sealed) {
        Ok(out) => out,
        Err(error) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    feed.refresh();
    Ok(Reply::DeviceLabel(match out {
        PatchOut::Patched => SyncDeviceLabel::Ok,
        PatchOut::Gone => SyncDeviceLabel::Gone,
    }))
}

pub(super) fn device_remove(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
    cancel: &DoorCancel,
    id: &str,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let Some(id) = canonical_device_id(id) else {
        return Ok(Reply::DeviceRemove(SyncDeviceRemove::Removed));
    };
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first()),
        Err(_) => return Ok(Reply::DeviceRemove(SyncDeviceRemove::KeysUnavailable)),
    };
    let held = match &state.current_device {
        Some((held_account, held)) if held_account == &current => Some(held.clone()),
        _ => None,
    };
    let this = match held {
        Some(held) => held == id,
        None => {
            let gov = start.govs.get_or(&current, || (start.fresh_gov)());
            let rows = match hosted::devices(&state.door, &gov, now_of(start), &token) {
                Ok(rows) => rows,
                Err(error) => {
                    feed.refresh();
                    return Err(flow_error(error));
                }
            };
            feed.refresh();
            let found = rows
                .iter()
                .find(|row| row.current)
                .map(|row| row.id.clone());
            if let Some(found) = &found {
                state.current_device = Some((current.clone(), found.clone()));
            }
            found.as_deref() == Some(id.as_str())
        }
    };
    if this {
        return Ok(Reply::DeviceRemove(
            match sign_out(state, start, feed, cancel, &current) {
                SyncSignout::SignedOut { .. } => SyncDeviceRemove::Removed,
                SyncSignout::KitPending => SyncDeviceRemove::KitPending,
                SyncSignout::KeysUnavailable => SyncDeviceRemove::KeysUnavailable,
            },
        ));
    }
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    match hosted::device_delete(&state.door, &gov, now_of(start), &token, &id) {
        Ok(()) => {
            feed.refresh();
            Ok(Reply::DeviceRemove(SyncDeviceRemove::Removed))
        }
        Err(error) => {
            feed.refresh();
            Err(flow_error(error))
        }
    }
}
