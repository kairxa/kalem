use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use kalem_sync_engine::crypto::encoding::{from_b64url, to_b64url};
use kalem_sync_engine::crypto::secret::Zeroizing;

use crate::core::{Error, Result};

pub const SHIPPED_IDENTIFIER: &str = "ink.kalem";

pub(super) const STAGING_IDENTIFIER: &str = "ink.kalem.staging";

#[must_use]
pub fn service_for(identifier: &str, profile: Option<&str>) -> String {
    let base = if identifier == SHIPPED_IDENTIFIER {
        "kalem-sync".to_string()
    } else {
        let tail = identifier
            .rsplit('.')
            .next()
            .filter(|t| !t.is_empty() && *t != "kalem")
            .unwrap_or("other");
        format!("kalem-sync-{tail}")
    };
    match profile {
        Some(p) => format!("{base}-{p}"),
        None => base,
    }
}

#[must_use]
pub fn service(profile: Option<&str>) -> String {
    service_for(SHIPPED_IDENTIFIER, profile)
}

#[must_use]
pub fn token_user(account_id: &str) -> String {
    format!("{account_id}/token")
}

#[must_use]
pub fn account_key_user(account_id: &str) -> String {
    format!("{account_id}/account-key")
}

#[must_use]
pub fn login_user(account_id: &str) -> String {
    format!("{account_id}/login")
}

#[must_use]
pub fn recovery_pending_user(account_id: &str) -> String {
    format!("{account_id}/recovery-pending")
}

#[must_use]
pub fn recovery_unconfirmed_user(account_id: &str) -> String {
    format!("{account_id}/recovery-pending-unconfirmed")
}

#[must_use]
pub fn kit_saved_day_user(account_id: &str) -> String {
    format!("{account_id}/kit-saved-day")
}

#[must_use]
pub fn probe_lane_user() -> String {
    "probe-lane".to_owned()
}

#[must_use]
pub fn probe_worker_user() -> String {
    "probe-worker".to_owned()
}

#[must_use]
pub fn encode_account_key(bytes: &[u8; 32]) -> Zeroizing<String> {
    Zeroizing::new(to_b64url(bytes))
}

#[must_use]
pub fn decode_account_key(text: &str) -> Option<Zeroizing<[u8; 32]>> {
    let bytes = Zeroizing::new(from_b64url(text)?);
    if bytes.len() != 32 {
        return None;
    }
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&bytes);
    Some(out)
}

#[must_use]
fn probe_as(store: &dyn SecretStore, user: &str) -> bool {
    if store.set(user, "ok").is_err() {
        return false;
    }
    let back = store.get(user);
    let deleted = store.delete(user);
    matches!(back, Ok(Some(got)) if got.as_str() == "ok") && deleted.is_ok()
}

#[must_use]
pub fn probe_lane(store: &dyn SecretStore) -> bool {
    probe_as(store, &probe_lane_user())
}

#[must_use]
pub fn probe_worker(store: &dyn SecretStore) -> bool {
    probe_as(store, &probe_worker_user())
}

#[must_use]
pub fn kit_day_of(store: &dyn SecretStore, account_id: &str) -> Option<String> {
    let day = store.get(&kit_saved_day_user(account_id)).ok()??;
    let bytes = day.as_bytes();
    (bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 4 && *i != 7)
            .all(|(_, b)| b.is_ascii_digit()))
    .then(|| (*day).clone())
}

pub trait SecretStore: Send + Sync {
    fn service(&self) -> &str;
    fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>>;
    fn set(&self, user: &str, secret: &str) -> Result<()>;
    fn delete(&self, user: &str) -> Result<()>;
}

fn keychain_err(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Io {
        path: "keychain".into(),
        source: std::io::Error::other(format!("the system keychain {what} failed: {e}")),
    }
}

pub struct MemorySecrets {
    service: String,
    map: Mutex<HashMap<String, Zeroizing<String>>>,
}

impl MemorySecrets {
    #[must_use]
    pub fn new(service: &str) -> Self {
        MemorySecrets {
            service: service.to_string(),
            map: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn all(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = self
            .lock()
            .iter()
            .map(|(k, v)| (k.clone(), (**v).clone()))
            .collect();
        v.sort();
        v
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Zeroizing<String>>> {
        self.map.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl SecretStore for MemorySecrets {
    fn service(&self) -> &str {
        &self.service
    }
    fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>> {
        Ok(self.lock().get(user).cloned())
    }
    fn set(&self, user: &str, secret: &str) -> Result<()> {
        self.lock()
            .insert(user.to_string(), Zeroizing::new(secret.to_string()));
        Ok(())
    }
    fn delete(&self, user: &str) -> Result<()> {
        self.lock().remove(user);
        Ok(())
    }
}

pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    #[must_use]
    pub fn new(service: &str) -> Self {
        KeyringStore {
            service: service.to_string(),
        }
    }

    fn entry(&self, user: &str) -> Result<keyring::Entry> {
        #[cfg(kalem_staging)]
        let user = &format!("/staging/{user}");
        keyring::Entry::new(&self.service, user).map_err(|e| keychain_err("open", e))
    }
}

impl SecretStore for KeyringStore {
    fn service(&self) -> &str {
        &self.service
    }
    fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>> {
        match self.entry(user)?.get_password() {
            Ok(s) => Ok(Some(Zeroizing::new(s))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keychain_err("read", e)),
        }
    }
    fn set(&self, user: &str, secret: &str) -> Result<()> {
        self.entry(user)?
            .set_password(secret)
            .map_err(|e| keychain_err("write", e))
    }
    fn delete(&self, user: &str) -> Result<()> {
        match self.entry(user)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(keychain_err("delete", e)),
        }
    }
}

#[cfg(target_os = "android")]
pub struct AndroidKeyStore {
    service: String,
}

#[cfg(target_os = "android")]
impl AndroidKeyStore {
    #[must_use]
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
        }
    }

    fn scoped_user<'a>(&self, user: &'a str) -> std::borrow::Cow<'a, str> {
        #[cfg(kalem_staging)]
        {
            std::borrow::Cow::Owned(format!("/staging/{user}"))
        }
        #[cfg(not(kalem_staging))]
        {
            std::borrow::Cow::Borrowed(user)
        }
    }
}

#[cfg(target_os = "android")]
impl SecretStore for AndroidKeyStore {
    fn service(&self) -> &str {
        &self.service
    }

    fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>> {
        let user = self.scoped_user(user);
        crate::mobile::keystore_get(&self.service, &user).map_err(|e| keychain_err("read", e))
    }

    fn set(&self, user: &str, secret: &str) -> Result<()> {
        let user = self.scoped_user(user);
        crate::mobile::keystore_set(&self.service, &user, secret)
            .map_err(|e| keychain_err("write", e))
    }

    fn delete(&self, user: &str) -> Result<()> {
        let user = self.scoped_user(user);
        crate::mobile::keystore_delete(&self.service, &user).map_err(|e| keychain_err("delete", e))
    }
}

#[must_use]
pub fn production_store(service: &str) -> Arc<dyn SecretStore> {
    #[cfg(target_os = "android")]
    {
        Arc::new(AndroidKeyStore::new(service))
    }
    #[cfg(not(target_os = "android"))]
    {
        Arc::new(KeyringStore::new(service))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn services_mirror_the_ai_shape_under_kalem_sync() {
        assert_eq!(service(None), "kalem-sync");
        assert_eq!(service(Some("dev")), "kalem-sync-dev");
        assert_eq!(
            service_for("ink.kalem.updatetest", None),
            "kalem-sync-updatetest"
        );
        assert_eq!(
            service_for("ink.kalem.updatetest", Some("dev")),
            "kalem-sync-updatetest-dev"
        );
        assert_eq!(service_for("ink.kalem", None), "kalem-sync");
        assert_eq!(service_for(STAGING_IDENTIFIER, None), "kalem-sync-staging");
        assert_eq!(service_for("other", None), "kalem-sync-other");
    }

    #[test]
    fn items_name_the_account_and_the_kind() {
        let id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert_eq!(token_user(id), format!("{id}/token"));
        assert_eq!(account_key_user(id), format!("{id}/account-key"));
        assert_eq!(login_user(id), format!("{id}/login"));
        assert_eq!(recovery_pending_user(id), format!("{id}/recovery-pending"));
        assert_eq!(
            recovery_unconfirmed_user(id),
            format!("{id}/recovery-pending-unconfirmed")
        );
        assert_eq!(kit_saved_day_user(id), format!("{id}/kit-saved-day"));
        assert_eq!(probe_lane_user(), "probe-lane");
        assert_eq!(probe_worker_user(), "probe-worker");
        assert_ne!(token_user(id), token_user("bbbbbbbbbbbbbbbbbbbbbbbbbb"));
    }

    #[test]
    fn account_keys_round_trip_as_base64url() {
        let bytes = [0x5au8; 32];
        let text = encode_account_key(&bytes);
        assert_eq!(decode_account_key(&text).as_deref(), Some(&bytes));
        assert!(!text.contains('='));
        assert!(
            text.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }

    #[test]
    fn misshapen_account_keys_refuse() {
        assert_eq!(decode_account_key(""), None);
        assert_eq!(decode_account_key("!!!"), None);
        assert_eq!(
            decode_account_key(&encode_account_key(&[1u8; 32])[..40]),
            None
        );
        assert_eq!(
            decode_account_key("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
            None
        );
        assert_eq!(
            decode_account_key("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAB"),
            None
        );
        assert_eq!(
            decode_account_key("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").as_deref(),
            Some(&[0u8; 32])
        );
    }

    #[test]
    fn stored_account_keys_rebuild_the_engine_secret() {
        use kalem_sync_engine::crypto::secret::AccountKey;
        let bytes = [0x5au8; 32];
        let text: Zeroizing<String> = encode_account_key(&bytes);
        assert!(!format!("{text:?}").contains(text.as_str()));
        let decoded: Zeroizing<[u8; 32]> =
            decode_account_key(&text).expect("the stored spelling decodes");
        assert!(!format!("{decoded:?}").contains("90"));
        let key = AccountKey::from_bytes(decoded);
        assert_eq!(key.expose(), &bytes);
    }

    #[test]
    fn secret_store_reads_wrap_and_redact_tokens() {
        let store = MemorySecrets::new(&service(Some("dev")));
        let user = token_user("aaaaaaaaaaaaaaaaaaaaaaaaaa");
        let secret = "ks1_store_secret_token_do_not_expose";
        store.set(&user, secret).expect("writes");
        let read: Zeroizing<String> = store.get(&user).expect("reads").expect("present");
        assert_eq!(read.as_str(), secret);
        assert!(!format!("{read:?}").contains(secret));
    }

    #[test]
    fn the_memory_store_round_trips() {
        let store = MemorySecrets::new(&service(Some("dev")));
        assert_eq!(store.service(), "kalem-sync-dev");
        let user = token_user("aaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert_eq!(store.get(&user).expect("reads"), None);
        store.set(&user, "ks1_secret").expect("writes");
        assert_eq!(
            store
                .get(&user)
                .expect("reads")
                .as_deref()
                .map(String::as_str),
            Some("ks1_secret")
        );
        assert_eq!(store.all(), [(user.clone(), "ks1_secret".to_owned())]);
        store.delete(&user).expect("deletes");
        assert_eq!(store.get(&user).expect("reads"), None);
        store.delete(&user).expect("deletes");
    }

    #[test]
    fn keychain_failures_carry_no_secret() {
        let err = keychain_err("write", "dbus gone");
        let text = format!("{err}");
        assert!(text.contains("keychain"), "{text}");
        assert!(text.contains("write"), "{text}");
    }

    struct FailStore {
        fail_set: bool,
        fail_get: bool,
        fail_delete: bool,
        wrong_read: bool,
    }

    impl SecretStore for FailStore {
        fn service(&self) -> &str {
            "kalem-sync-probe-test"
        }
        fn get(&self, _user: &str) -> Result<Option<Zeroizing<String>>> {
            if self.fail_get {
                return Err(keychain_err("read", "the test fails the read"));
            }
            Ok(Some(Zeroizing::new(
                if self.wrong_read { "nope" } else { "ok" }.to_owned(),
            )))
        }
        fn set(&self, _user: &str, _secret: &str) -> Result<()> {
            if self.fail_set {
                return Err(keychain_err("write", "the test fails the write"));
            }
            Ok(())
        }
        fn delete(&self, _user: &str) -> Result<()> {
            if self.fail_delete {
                return Err(keychain_err("delete", "the test fails the delete"));
            }
            Ok(())
        }
    }

    #[test]
    fn the_probe_needs_all_three_legs_and_the_read_back() {
        let memory = MemorySecrets::new("kalem-sync-probe-test");
        assert!(probe_lane(&memory), "a working store passes the lane");
        assert!(probe_worker(&memory), "a working store passes the worker");
        assert!(
            memory.all().is_empty(),
            "the throwaway item is gone afterwards"
        );
        for (name, store) in [
            (
                "write",
                FailStore {
                    fail_set: true,
                    fail_get: false,
                    fail_delete: false,
                    wrong_read: false,
                },
            ),
            (
                "read",
                FailStore {
                    fail_set: false,
                    fail_get: true,
                    fail_delete: false,
                    wrong_read: false,
                },
            ),
            (
                "delete",
                FailStore {
                    fail_set: false,
                    fail_get: false,
                    fail_delete: true,
                    wrong_read: false,
                },
            ),
            (
                "mismatch",
                FailStore {
                    fail_set: false,
                    fail_get: false,
                    fail_delete: false,
                    wrong_read: true,
                },
            ),
        ] {
            assert!(!probe_lane(&store), "a failed {name} fails the lane probe");
            assert!(
                !probe_worker(&store),
                "a failed {name} fails the worker probe"
            );
        }
    }

    #[test]
    fn concurrent_probes_never_share_an_item() {
        use std::sync::Arc;
        struct Recording {
            inner: MemorySecrets,
            sets: Mutex<Vec<String>>,
        }
        impl SecretStore for Recording {
            fn service(&self) -> &str {
                self.inner.service()
            }
            fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>> {
                self.inner.get(user)
            }
            fn set(&self, user: &str, secret: &str) -> Result<()> {
                self.sets.lock().unwrap().push(user.to_owned());
                self.inner.set(user, secret)
            }
            fn delete(&self, user: &str) -> Result<()> {
                self.inner.delete(user)
            }
        }
        let store = Arc::new(Recording {
            inner: MemorySecrets::new("kalem-sync-probe-test"),
            sets: Mutex::new(Vec::new()),
        });
        let first = {
            let store = Arc::clone(&store);
            std::thread::spawn(move || probe_lane(store.as_ref()))
        };
        let second = probe_worker(store.as_ref());
        assert!(first.join().unwrap(), "the lane's probe passes");
        assert!(second, "the worker's probe passes");
        let mut sets = store.sets.lock().unwrap().clone();
        sets.sort();
        assert_eq!(
            sets,
            vec!["probe-lane".to_owned(), "probe-worker".to_owned()],
            "each caller writes its own fixed item"
        );
        assert!(store.inner.all().is_empty(), "no throwaway item sticks");
    }

    #[test]
    fn repeated_probes_leave_at_most_one_item_per_caller() {
        struct RefuseDelete(MemorySecrets);
        impl SecretStore for RefuseDelete {
            fn service(&self) -> &str {
                self.0.service()
            }
            fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>> {
                self.0.get(user)
            }
            fn set(&self, user: &str, secret: &str) -> Result<()> {
                self.0.set(user, secret)
            }
            fn delete(&self, _user: &str) -> Result<()> {
                Err(keychain_err("delete", "the test fails the delete"))
            }
        }
        let store = RefuseDelete(MemorySecrets::new("kalem-sync-probe-test"));
        for _ in 0..3 {
            assert!(!probe_lane(&store), "the refused delete fails the probe");
            assert!(!probe_worker(&store), "the refused delete fails the probe");
        }
        let left: Vec<String> = store.0.all().into_iter().map(|(user, _)| user).collect();
        assert_eq!(
            left,
            vec!["probe-lane".to_owned(), "probe-worker".to_owned()],
            "one leftover per caller, not one per probe"
        );
    }

    #[test]
    fn the_saved_day_reads_leniently() {
        let id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let memory = MemorySecrets::new("kalem-sync-probe-test");
        assert_eq!(kit_day_of(&memory, id), None, "no saved kit");
        memory.set(&kit_saved_day_user(id), "2027-01-04").unwrap();
        assert_eq!(
            kit_day_of(&memory, id).as_deref(),
            Some("2027-01-04"),
            "the shape reads"
        );
        for bad in [
            "",
            "2027-01-04!",
            "2027-1-4",
            "04-01-2027",
            "2027/01/04",
            "not a day",
        ] {
            memory.set(&kit_saved_day_user(id), bad).unwrap();
            assert_eq!(kit_day_of(&memory, id), None, "misshapen: {bad:?}");
        }
        let failing = FailStore {
            fail_set: false,
            fail_get: true,
            fail_delete: false,
            wrong_read: false,
        };
        assert_eq!(kit_day_of(&failing, id), None, "a failed read");
        assert_eq!(kit_day_of(&memory, "bbbbbbbbbbbbbbbbbbbbbbbbbb"), None);
    }
}
