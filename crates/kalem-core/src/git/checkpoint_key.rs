use kalem_sync_engine::crypto::{
    encoding::{from_b64url, to_b64url},
    secret::{Zeroizing, random_array},
};

pub trait CheckpointSecretStore: Send + Sync {
    fn get(&self, user: &str) -> crate::Result<Option<Zeroizing<String>>>;
    fn set(&self, user: &str, secret: &str) -> crate::Result<()>;
}

#[cfg(any(test, feature = "test-hooks"))]
pub struct MemorySecrets {
    map: std::sync::Mutex<std::collections::HashMap<String, Zeroizing<String>>>,
}

#[cfg(any(test, feature = "test-hooks"))]
impl MemorySecrets {
    #[must_use]
    pub fn new(_service: &str) -> Self {
        Self {
            map: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn delete(&self, user: &str) -> crate::Result<()> {
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(user);
        Ok(())
    }

    #[must_use]
    pub fn all(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = self
            .map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|(k, v)| (k.clone(), (**v).clone()))
            .collect();
        v.sort();
        v
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl CheckpointSecretStore for MemorySecrets {
    fn get(&self, user: &str) -> crate::Result<Option<Zeroizing<String>>> {
        Ok(self
            .map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(user)
            .cloned())
    }

    fn set(&self, user: &str, secret: &str) -> crate::Result<()> {
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(user.to_string(), Zeroizing::new(secret.to_string()));
        Ok(())
    }
}

const ROOT_USER: &str = "history-checkpoint-root-v1";

#[derive(Clone, Eq, PartialEq, serde::Serialize)]
pub struct CheckpointBinding {
    pub account: String,
    pub rpid: String,
    pub project_id: String,
    pub repository: String,
    pub interval: u64,
}

#[derive(Clone)]
pub struct CheckpointKey {
    binding: CheckpointBinding,
    secret: Zeroizing<[u8; 32]>,
}

impl CheckpointKey {
    fn derive(root: &[u8; 32], binding: &CheckpointBinding) -> Self {
        let context = serde_json::to_vec(&(
            &binding.account,
            &binding.rpid,
            &binding.project_id,
            binding.interval,
        ))
        .expect("binding fields serialize");
        let mut hasher = blake3::Hasher::new_keyed(root);
        hasher.update(b"kalem history binding key v1\0");
        hasher.update(&context);
        Self {
            binding: binding.clone(),
            secret: Zeroizing::new(*hasher.finalize().as_bytes()),
        }
    }

    pub fn id(&self) -> blake3::Hash {
        self.mac(b"kalem history binding key ID v1\0")
    }

    pub fn binding(&self) -> &CheckpointBinding {
        &self.binding
    }

    pub(super) fn mac(&self, bytes: &[u8]) -> blake3::Hash {
        blake3::keyed_hash(&self.secret, bytes)
    }
}

pub fn prepare_checkpoint_key(
    secrets: &dyn CheckpointSecretStore,
    binding: &CheckpointBinding,
    expected_id: Option<blake3::Hash>,
) -> Option<CheckpointKey> {
    let root = match secrets.get(ROOT_USER).ok()? {
        Some(text) => {
            let bytes = Zeroizing::new(from_b64url(&text)?);
            if bytes.len() != 32 {
                return None;
            }
            let mut root = Zeroizing::new([0u8; 32]);
            root.copy_from_slice(&bytes);
            root
        }
        None if expected_id.is_none() => {
            let root = random_array::<32>().ok()?;
            let text = Zeroizing::new(to_b64url(root.as_slice()));
            secrets.set(ROOT_USER, &text).ok()?;
            root
        }
        None => return None,
    };
    let key = CheckpointKey::derive(&root, binding);
    expected_id.is_none_or(|id| key.id() == id).then_some(key)
}

#[cfg(any(test, feature = "test-hooks"))]
pub(super) fn test_binding() -> CheckpointBinding {
    CheckpointBinding {
        account: "account".into(),
        rpid: "vault".into(),
        project_id: "book".into(),
        repository: "repo".into(),
        interval: 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::l3_tests::{local_store, snapshot};

    #[test]
    fn l3_binding_key_derivation_vector_and_reopen() {
        let store = MemorySecrets::new("profile");
        store.set(ROOT_USER, &to_b64url(&[0x42; 32])).unwrap();
        let binding = test_binding();
        let key = prepare_checkpoint_key(&store, &binding, None).unwrap();
        assert_eq!(
            key.id().to_hex().as_str(),
            "034e45ea0ee9bd31d17027e52f564ee90d76f16f54b3542b81e6b75e52e404eb"
        );
        let reopened = prepare_checkpoint_key(&store, &binding, Some(key.id())).unwrap();
        assert_eq!(reopened.id(), key.id());
        let mut changed = binding.clone();
        changed.interval += 1;
        assert!(prepare_checkpoint_key(&store, &changed, Some(key.id())).is_none());
        store.delete(ROOT_USER).unwrap();
        assert!(prepare_checkpoint_key(&store, &binding, Some(key.id())).is_none());
        assert!(store.all().is_empty());
    }

    struct LockedSecrets;

    impl CheckpointSecretStore for LockedSecrets {
        fn get(&self, _: &str) -> crate::Result<Option<Zeroizing<String>>> {
            Err(crate::Error::Io {
                path: "keychain".into(),
                source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "locked"),
            })
        }

        fn set(&self, _: &str, _: &str) -> crate::Result<()> {
            panic!("a locked keyring must not be overwritten");
        }
    }

    #[test]
    fn l3_binding_key_locked_keyring_leaves_local_commit_available() {
        let key = prepare_checkpoint_key(&LockedSecrets, &test_binding(), None);
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        let id = store.commit(&snapshot()).unwrap().unwrap();
        assert_eq!(store.head(), Some(id));
        assert!(key.is_none());
    }
}
