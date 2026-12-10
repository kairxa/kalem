use std::collections::HashMap;
#[cfg(feature = "publish")]
use std::sync::Arc;
use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::core::{Error, Result};

pub const SHIPPED_IDENTIFIER: &str = "ink.kalem";

#[cfg(feature = "sync")]
pub(crate) const STAGING_IDENTIFIER: &str = "ink.kalem.staging";

#[must_use]
pub fn service_for(
    prefix: &str,
    identifier: &str,
    profile: Option<&str>,
    base_override: Option<&str>,
) -> String {
    let base = if identifier == SHIPPED_IDENTIFIER {
        prefix.to_string()
    } else {
        let tail = identifier
            .rsplit('.')
            .next()
            .filter(|t| !t.is_empty() && *t != "kalem")
            .unwrap_or("other");
        format!("{prefix}-{tail}")
    };
    let with_profile = match profile {
        Some(p) => format!("{base}-{p}"),
        None => base,
    };
    match base_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(url) => {
            let hash = blake3::hash(url.as_bytes()).to_hex();
            format!("{with_profile}-{}", &hash[..8])
        }
        None => with_profile,
    }
}

pub trait SecretStore: Send + Sync {
    #[allow(dead_code)]
    fn service(&self) -> &str;
    fn get(&self, user: &str) -> Result<Option<Zeroizing<String>>>;
    fn set(&self, user: &str, secret: &str) -> Result<()>;
    fn delete(&self, user: &str) -> Result<()>;
}

pub(crate) fn keychain_err(what: &str, e: impl std::fmt::Display) -> Error {
    let hint = if cfg!(target_os = "linux") {
        " (ensure a Secret Service daemon such as GNOME Keyring or KWallet is running)"
    } else {
        ""
    };
    Error::Io {
        path: "keychain".into(),
        source: std::io::Error::other(format!("the system keychain {what} failed: {e}{hint}")),
    }
}

#[allow(dead_code)]
pub struct MemorySecrets {
    service: String,
    map: Mutex<HashMap<String, Zeroizing<String>>>,
}

#[allow(dead_code)]
impl MemorySecrets {
    #[must_use]
    pub fn new(service: &str) -> Self {
        MemorySecrets {
            service: service.to_string(),
            map: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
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

#[cfg_attr(target_os = "android", allow(dead_code))]
pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    #[must_use]
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn new(service: &str) -> Self {
        KeyringStore {
            service: service.to_string(),
        }
    }

    #[cfg_attr(target_os = "android", allow(dead_code))]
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
#[cfg(feature = "publish")]
pub(crate) fn platform_secret_store(service: &str) -> Arc<dyn SecretStore> {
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
    fn service_names_isolate_sync_publish_profiles_and_base_overrides() {
        assert_eq!(
            service_for("kalem-sync", SHIPPED_IDENTIFIER, None, None),
            "kalem-sync"
        );
        assert_eq!(
            service_for("kalem-publish", SHIPPED_IDENTIFIER, None, None),
            "kalem-publish"
        );
        assert_eq!(
            service_for("kalem-publish", SHIPPED_IDENTIFIER, Some("dev"), None),
            "kalem-publish-dev"
        );
        let prod = service_for("kalem-publish", SHIPPED_IDENTIFIER, None, None);
        let fake = service_for(
            "kalem-publish",
            SHIPPED_IDENTIFIER,
            None,
            Some("http://127.0.0.1:8787"),
        );
        assert_ne!(prod, fake);
        assert!(fake.starts_with("kalem-publish-"));
    }
}
