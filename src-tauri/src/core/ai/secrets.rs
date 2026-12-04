use std::collections::HashMap;
use std::sync::Mutex;

use crate::core::{Error, Result};

pub const SHIPPED_IDENTIFIER: &str = "ink.kalem";

pub fn service_for(identifier: &str, profile: Option<&str>) -> String {
    let base = if identifier == SHIPPED_IDENTIFIER {
        "kalem-ai".to_string()
    } else {
        let tail = identifier
            .rsplit('.')
            .next()
            .filter(|t| !t.is_empty() && *t != "kalem")
            .unwrap_or("other");
        format!("kalem-ai-{tail}")
    };
    match profile {
        Some(p) => format!("{base}-{p}"),
        None => base,
    }
}

pub fn service(profile: Option<&str>) -> String {
    service_for(SHIPPED_IDENTIFIER, profile)
}

pub trait SecretStore: Send + Sync {
    fn service(&self) -> &str;
    fn get(&self, user: &str) -> Result<Option<String>>;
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
    map: Mutex<HashMap<String, String>>,
}

impl MemorySecrets {
    pub fn new(service: &str) -> Self {
        MemorySecrets {
            service: service.to_string(),
            map: Mutex::new(HashMap::new()),
        }
    }

    pub fn all(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = self.lock().clone().into_iter().collect();
        v.sort();
        v
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.map.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl SecretStore for MemorySecrets {
    fn service(&self) -> &str {
        &self.service
    }
    fn get(&self, user: &str) -> Result<Option<String>> {
        Ok(self.lock().get(user).cloned())
    }
    fn set(&self, user: &str, secret: &str) -> Result<()> {
        self.lock().insert(user.to_string(), secret.to_string());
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
    pub fn new(service: &str) -> Self {
        KeyringStore {
            service: service.to_string(),
        }
    }

    fn entry(&self, user: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, user).map_err(|e| keychain_err("open", e))
    }
}

impl SecretStore for KeyringStore {
    fn service(&self) -> &str {
        &self.service
    }
    fn get(&self, user: &str) -> Result<Option<String>> {
        match self.entry(user)?.get_password() {
            Ok(s) => Ok(Some(s)),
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
