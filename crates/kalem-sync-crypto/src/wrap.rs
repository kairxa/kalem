// adr:e4-2c-1-account-thread
use zeroize::Zeroizing;

use super::Platform;
use super::encoding::{from_b64url, to_b64url};
use super::envelope::{self, Context, OpenError, OpenReason, SealError};
use super::secret::{AccountKey, RecoveryR, RecoveryUnseal, UnlockKey, random_array};
use crate::strict;

fn build_wrap(account: &AccountKey) -> Zeroizing<Vec<u8>> {
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("kind".to_owned(), serde_json::Value::from("wrap"));
    map.insert(
        "ak".to_owned(),
        serde_json::Value::from(to_b64url(account.expose())),
    );
    Zeroizing::new(serde_json::to_vec(&serde_json::Value::Object(map)).unwrap_or_default())
}

fn build_device(label: &str, platform: Platform) -> Zeroizing<Vec<u8>> {
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("kind".to_owned(), serde_json::Value::from("device"));
    map.insert("label".to_owned(), serde_json::Value::from(label));
    map.insert(
        "platform".to_owned(),
        serde_json::Value::from(platform.as_str()),
    );
    Zeroizing::new(serde_json::to_vec(&serde_json::Value::Object(map)).unwrap_or_default())
}

fn meta_shape() -> OpenError {
    OpenError {
        reason: OpenReason::MetaJson,
        chunk: None,
        newer: false,
    }
}

pub fn seal_wrap_pw(
    unlock: &UnlockKey,
    folded_login: &str,
    account: &AccountKey,
) -> Result<Vec<u8>, SealError> {
    let ctx = Context::new("wrap-pw", folded_login, "");
    let meta = build_wrap(account);
    envelope::seal(unlock.expose(), &ctx, &meta, &[])
}

pub fn open_wrap_pw(
    unlock: &UnlockKey,
    folded_login: &str,
    object: &[u8],
) -> Result<AccountKey, OpenError> {
    let ctx = Context::new("wrap-pw", folded_login, "");
    let opened = envelope::open(object, unlock.expose(), &ctx)?;
    if !opened.payload.is_empty() {
        return Err(meta_shape());
    }
    let map = strict::object(&opened.meta).ok_or_else(meta_shape)?;
    if strict::raw(&map, "v") != Some("1") {
        return Err(meta_shape());
    }
    if strict::string(&map, "kind").as_deref() != Some("wrap") {
        return Err(meta_shape());
    }
    let ak = strict::string(&map, "ak").ok_or_else(meta_shape)?;
    let bytes = from_b64url(&ak).ok_or_else(meta_shape)?;
    if bytes.len() != 32 {
        return Err(meta_shape());
    }
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&bytes);
    Ok(AccountKey::from_bytes(out))
}

pub fn seal_wrap_rec(
    unseal: &RecoveryUnseal,
    folded_login: &str,
    account: &AccountKey,
) -> Result<Vec<u8>, SealError> {
    let ctx = Context::new("wrap-rec", folded_login, "");
    let meta = build_wrap(account);
    envelope::seal(unseal.expose(), &ctx, &meta, &[])
}

pub fn open_wrap_rec(
    unseal: &RecoveryUnseal,
    folded_login: &str,
    object: &[u8],
) -> Result<AccountKey, OpenError> {
    let ctx = Context::new("wrap-rec", folded_login, "");
    let opened = envelope::open(object, unseal.expose(), &ctx)?;
    if !opened.payload.is_empty() {
        return Err(meta_shape());
    }
    let map = strict::object(&opened.meta).ok_or_else(meta_shape)?;
    if strict::raw(&map, "v") != Some("1") {
        return Err(meta_shape());
    }
    if strict::string(&map, "kind").as_deref() != Some("wrap") {
        return Err(meta_shape());
    }
    let ak = strict::string(&map, "ak").ok_or_else(meta_shape)?;
    let bytes = from_b64url(&ak).ok_or_else(meta_shape)?;
    if bytes.len() != 32 {
        return Err(meta_shape());
    }
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&bytes);
    Ok(AccountKey::from_bytes(out))
}

pub fn seal_device_label(
    account: &AccountKey,
    account_id: &str,
    device_id: &str,
    label: &str,
    platform: Platform,
) -> Result<Vec<u8>, SealError> {
    let ctx = Context::new("device", account_id, device_id);
    let meta = build_device(label, platform);
    envelope::seal(account.expose(), &ctx, &meta, &[])
}

pub fn open_device_label(
    account: &AccountKey,
    account_id: &str,
    device_id: &str,
    object: &[u8],
) -> Result<String, OpenError> {
    let ctx = Context::new("device", account_id, device_id);
    let opened = envelope::open(object, account.expose(), &ctx)?;
    if !opened.payload.is_empty() {
        return Err(meta_shape());
    }
    let map = strict::object(&opened.meta).ok_or_else(meta_shape)?;
    if strict::raw(&map, "v") != Some("1") {
        return Err(meta_shape());
    }
    if strict::string(&map, "kind").as_deref() != Some("device") {
        return Err(meta_shape());
    }
    let label = strict::string(&map, "label").ok_or_else(meta_shape)?;
    match strict::string(&map, "platform").as_deref() {
        Some("windows" | "macos" | "linux" | "android" | "ios" | "web") => {}
        _ => return Err(meta_shape()),
    }
    Ok(label)
}

pub fn new_account_key() -> Result<AccountKey, SealError> {
    Ok(AccountKey::from_bytes(
        random_array().map_err(|_| SealError::Random)?,
    ))
}

pub fn new_recovery() -> Result<RecoveryR, SealError> {
    Ok(RecoveryR::from_bytes(
        random_array().map_err(|_| SealError::Random)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::derive::{recovery_unseal, unlock_key};
    use crate::secret::MasterKey;

    fn unlock() -> UnlockKey {
        let master = MasterKey::from_bytes(Zeroizing::new([0x11u8; 32]));
        unlock_key(&master)
    }

    fn unseal() -> RecoveryUnseal {
        let r = RecoveryR::from_bytes(Zeroizing::new([0x22u8; 16]));
        recovery_unseal(&r)
    }

    fn account() -> AccountKey {
        AccountKey::from_bytes(Zeroizing::new([0x33u8; 32]))
    }

    #[test]
    fn a_wrap_round_trips_and_binds_its_login() {
        let sealed = seal_wrap_pw(&unlock(), "pena biru", &account()).expect("seals");
        let back = open_wrap_pw(&unlock(), "pena biru", &sealed).expect("opens");
        assert_eq!(back.expose(), account().expose());
        let wrong_login = open_wrap_pw(&unlock(), "tinta merah", &sealed).map(|_| ());
        assert_eq!(
            wrong_login.map_err(|e| e.reason),
            Err(OpenReason::Tag),
            "wrong login"
        );
        let wrong_key = open_wrap_pw(
            &unlock_key(&MasterKey::from_bytes(Zeroizing::new([0x44u8; 32]))),
            "pena biru",
            &sealed,
        )
        .map(|_| ());
        assert_eq!(
            wrong_key.map_err(|e| e.reason),
            Err(OpenReason::Tag),
            "wrong key"
        );
        let wrong_purpose = open_wrap_rec(&unseal(), "pena biru", &sealed).map(|_| ());
        assert_eq!(
            wrong_purpose.map_err(|e| e.reason),
            Err(OpenReason::Tag),
            "wrong purpose"
        );
        let rec = seal_wrap_rec(&unseal(), "pena biru", &account()).expect("seals rec");
        let back = open_wrap_rec(&unseal(), "pena biru", &rec).expect("opens rec");
        assert_eq!(back.expose(), account().expose());
        let cross = open_wrap_pw(&unlock(), "pena biru", &rec).map(|_| ());
        assert_eq!(
            cross.map_err(|e| e.reason),
            Err(OpenReason::Tag),
            "rec under pw"
        );
    }

    #[test]
    fn a_device_label_binds_the_account_and_the_device() {
        let sealed = seal_device_label(
            &account(),
            "bct55vxyn45emorvvobsl6m2vq",
            "6fn5po74pbomi45jan66d6tzti",
            "Laptop Kerja",
            Platform::Linux,
        )
        .expect("seals");
        let back = open_device_label(
            &account(),
            "bct55vxyn45emorvvobsl6m2vq",
            "6fn5po74pbomi45jan66d6tzti",
            &sealed,
        )
        .expect("opens");
        assert_eq!(back, "Laptop Kerja");
        let wrong_account = open_device_label(
            &account(),
            "tv4aougzzdqmqsiodau2xblufu",
            "6fn5po74pbomi45jan66d6tzti",
            &sealed,
        )
        .map(|_| ());
        assert_eq!(
            wrong_account.map_err(|e| e.reason),
            Err(OpenReason::Tag),
            "wrong account"
        );
        let wrong_device = open_device_label(
            &account(),
            "bct55vxyn45emorvvobsl6m2vq",
            "aaaaaaaaaaaaaaaaaaaaaaaaaa",
            &sealed,
        )
        .map(|_| ());
        assert_eq!(
            wrong_device.map_err(|e| e.reason),
            Err(OpenReason::Tag),
            "wrong device"
        );
    }

    #[test]
    fn fresh_keys_are_distinct() {
        let first = new_account_key().expect("account key");
        let second = new_account_key().expect("account key");
        assert_ne!(first.expose(), second.expose());
        let first = new_recovery().expect("recovery");
        let second = new_recovery().expect("recovery");
        assert_ne!(first.expose(), second.expose());
    }
}
