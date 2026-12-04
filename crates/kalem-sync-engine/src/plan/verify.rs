use crate::crypto::ids::{iid, oid};
use crate::meta::{FileMeta, TombMeta};
use crate::model::{Key, Stamp};
use crate::paths::path_ok;
use crate::vault::VaultKeys;

use super::types::Config;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientCheck {
    Pass,
    OutOfScope,
    LineMismatch,
    NullWithId,
    UnsafeName,
    WrongKey,
}

#[must_use]
pub fn check_key(
    key: &Key,
    path: &str,
    ident: Option<&crate::model::Ident>,
    vault: &VaultKeys,
) -> bool {
    let id = match ident {
        Some(found) => iid(&vault.ident, found.as_str()),
        None => oid(&vault.name, path),
    };
    key.id() == id
}

#[must_use]
pub fn check_file(
    key: &Key,
    meta: &FileMeta,
    content: &[u8],
    vault: &VaultKeys,
    config: &Config,
) -> ClientCheck {
    if !path_ok(&meta.path) {
        return ClientCheck::UnsafeName;
    }
    if !check_key(key, &meta.path, meta.ident.as_ref(), vault) {
        return ClientCheck::WrongKey;
    }
    match &meta.ident {
        Some(ident) => {
            if !(config.scope)(&meta.path) {
                return ClientCheck::OutOfScope;
            }
            let line = (config.id_line)(&meta.path, content);
            if line.as_ref() != Some(ident) {
                return ClientCheck::LineMismatch;
            }
        }
        None => {
            if (config.scope)(&meta.path) {
                let line = (config.id_line)(&meta.path, content);
                if line.is_some() {
                    return ClientCheck::NullWithId;
                }
            }
        }
    }
    ClientCheck::Pass
}

#[must_use]
pub fn check_tomb(key: &Key, meta: &TombMeta, vault: &VaultKeys, config: &Config) -> ClientCheck {
    if !path_ok(&meta.path) {
        return ClientCheck::UnsafeName;
    }
    if !check_key(key, &meta.path, meta.ident.as_ref(), vault) {
        return ClientCheck::WrongKey;
    }
    if meta.ident.is_some() && !(config.scope)(&meta.path) {
        return ClientCheck::OutOfScope;
    }
    ClientCheck::Pass
}

#[must_use]
pub fn descends(stamp: &Stamp, base: &Option<Stamp>, from: &Stamp, require_base: bool) -> bool {
    if stamp <= from {
        return false;
    }
    match base {
        None => !require_base,
        Some(found) => found >= from,
    }
}

#[must_use]
pub fn same_stamp(stamp: &Stamp, from: &Stamp) -> bool {
    stamp == from
}

pub(crate) fn below_floor(key: &Key, state: &SyncState, object: &RemoteObject) -> bool {
    let stamp = match object {
        RemoteObject::File { meta, .. } => &meta.stamp,
        RemoteObject::Tomb { meta, .. } => &meta.stamp,
        _ => return false,
    };
    state.history.below_floor(key, stamp)
}

pub(crate) fn floor_unmet(key: &Key, state: &SyncState, remote: &RemoteView) -> bool {
    let Some(floor) = state.history.floor_for(key) else {
        return false;
    };
    match remote.objects.get(key) {
        None => true,
        Some(RemoteObject::File { meta, .. }) => &meta.stamp < floor,
        Some(RemoteObject::Tomb { meta, .. }) => &meta.stamp < floor,
        Some(RemoteObject::Same { version }) => state
            .entries
            .get(key)
            .is_some_and(|entry| &entry.version == version && &entry.stamp < floor),
        Some(
            RemoteObject::NeedsUpdate { .. }
            | RemoteObject::Unopenable { .. }
            | RemoteObject::Unknown { .. },
        ) => false,
    }
}

pub(crate) fn copy_known(key: &Key, state: &SyncState) -> bool {
    let Some(entry) = state.entries.get(key) else {
        return false;
    };
    !state.history.below_floor(key, &entry.stamp)
}

pub(crate) fn known_copy_rollback(key: &Key, state: &SyncState, object: &RemoteObject) -> bool {
    below_floor(key, state, object)
        && copy_known(key, state)
        && state
            .entries
            .get(key)
            .is_some_and(|entry| &entry.version != object.version())
}

pub(crate) fn r1_gate(
    key: &Key,
    state: &SyncState,
    object: &RemoteObject,
    vault: &VaultKeys,
    config: &Config,
    repair_known_copy: bool,
) -> Option<R1Hold> {
    let needs_update = |version: &Version| R1Hold {
        pending: Pending {
            version: version.clone(),
            hold: Some(PendingHold::NeedsUpdate {
                app: config.app_version.clone(),
            }),
        },
        holds: vec![Hold::NeedsUpdate, Hold::Frozen],
        kind: KeyKind::NeedsUpdate,
        notice: "Update Kalem",
    };
    let unopenable = |version: &Version, notice: &'static str| R1Hold {
        pending: Pending {
            version: version.clone(),
            hold: Some(PendingHold::Unopenable),
        },
        holds: vec![Hold::Unopenable],
        kind: KeyKind::Unopenable,
        notice,
    };
    let waiting = |expected: &Version| R1Hold {
        pending: Pending {
            version: expected.clone(),
            hold: None,
        },
        holds: vec![Hold::Frozen],
        kind: KeyKind::Deferred,
        notice: "the remote version is waiting to be read",
    };
    if !repair_known_copy && below_floor(key, state, object) {
        return Some(waiting(object.version()));
    }
    match object {
        RemoteObject::Same { .. } => None,
        RemoteObject::Unknown { expected } => Some(waiting(expected)),
        RemoteObject::NeedsUpdate { version } => Some(needs_update(version)),
        RemoteObject::Unopenable { version } => {
            Some(unopenable(version, "the object cannot be opened"))
        }
        RemoteObject::File { meta, content, .. } => {
            if meta.rule > config.rule {
                return Some(needs_update(object.version()));
            }
            if verify::check_file(key, meta, content, vault, config) != verify::ClientCheck::Pass {
                return Some(unopenable(
                    object.version(),
                    "the object failed the receive check",
                ));
            }
            None
        }
        RemoteObject::Tomb { meta, .. } => {
            if meta.rule > config.rule {
                return Some(needs_update(object.version()));
            }
            if verify::check_tomb(key, meta, vault, config) != verify::ClientCheck::Pass {
                return Some(unopenable(
                    object.version(),
                    "the object failed the receive check",
                ));
            }
            None
        }
    }
}

pub(crate) fn is_doubt(
    key: &Key,
    state: &SyncState,
    remote: &RemoteView,
    require_base: bool,
    case_insensitive: bool,
) -> bool {
    let Some(object) = remote.objects.get(key) else {
        return false;
    };
    if below_floor(key, state, object) {
        return true;
    }
    let Some(entry) = state.entries.get(key) else {
        return false;
    };
    if object.version() == &entry.version {
        return false;
    }
    if matches!(object, RemoteObject::Same { .. }) {
        return false;
    }
    let (stamp, base) = match object {
        RemoteObject::File { meta, .. } => (&meta.stamp, &meta.base),
        RemoteObject::Tomb { meta, .. } => (&meta.stamp, &meta.base),
        RemoteObject::Same { .. }
        | RemoteObject::NeedsUpdate { .. }
        | RemoteObject::Unopenable { .. }
        | RemoteObject::Unknown { .. } => return false,
    };
    let same_bytes = match (object, &entry.base) {
        (RemoteObject::File { meta, .. }, Base::Live { blake3, .. }) => {
            meta.blake3 == *blake3 && super::same_path(&meta.path, &entry.path, case_insensitive)
        }
        (RemoteObject::Tomb { .. }, Base::Tomb) => true,
        _ => false,
    };
    if verify::same_stamp(stamp, &entry.stamp) && same_bytes {
        return false;
    }
    if verify::descends(stamp, base, &entry.stamp, require_base) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use crate::crypto::secret::ProjectKey;
    use crate::model::{B3, DeviceId, Ident, IdentOf};
    use zeroize::Zeroizing;

    fn vault() -> VaultKeys {
        let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
        VaultKeys {
            rpid: "a".repeat(26),
            content: content_key(&pk),
            name: name_key(&pk),
            blob: blob_key(&pk),
            ident: ident_key(&pk),
        }
    }

    fn scope(path: &str) -> bool {
        path.starts_with("manuscript/") || path.starts_with("research/")
    }

    fn line(_path: &str, bytes: &[u8]) -> Option<Ident> {
        let text = std::str::from_utf8(bytes).unwrap_or("");
        for raw in text.lines() {
            let cut = raw.split(" #").next().unwrap_or(raw);
            let cut = cut.trim();
            if let Some(rest) = cut.strip_prefix("id:") {
                let value = rest.trim().trim_matches('"').trim_matches('\'');
                return Ident::parse(value);
            }
        }
        None
    }

    fn config() -> Config {
        Config::new(1, "1.0.0".to_owned(), scope, line, 1_000_000, None)
    }

    fn stamp(counter: u64) -> Stamp {
        Stamp {
            counter,
            device: DeviceId::parse("abcdefgh").expect("a device"),
        }
    }

    fn file(path: &str, ident: Option<&str>, content: &[u8]) -> FileMeta {
        FileMeta {
            path: path.to_owned(),
            stamp: stamp(2),
            base: Some(stamp(1)),
            size: content.len() as u64,
            blake3: B3::of(content),
            deflate: false,
            blob: None,
            ident: ident.and_then(Ident::parse),
            rule: 1,
        }
    }

    #[test]
    fn a_lenient_id_other_than_meta_ident_is_refused() {
        let vault = vault();
        let config = config();
        let content = b"---\nid: other01\n---\nbody\n";
        let meta = file("manuscript/a.md", Some("k7f3q2xd"), content);
        let key = vault.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an id")),
        );
        assert_eq!(
            check_file(&key, &meta, content, &vault, &config),
            ClientCheck::LineMismatch
        );
    }

    #[test]
    fn a_lenient_id_under_an_in_scope_null_ident_is_refused() {
        let vault = vault();
        let config = config();
        let content = b"---\nid: k7f3q2xd\n---\nbody\n";
        let meta = file("manuscript/a.md", None, content);
        let key = vault.key_of(&meta.path, &IdentOf::NoId);
        assert_eq!(
            check_file(&key, &meta, content, &vault, &config),
            ClientCheck::NullWithId
        );
    }

    #[test]
    fn a_string_ident_outside_the_scope_is_refused() {
        let vault = vault();
        let config = config();
        let content = b"---\nid: k7f3q2xd\n---\nbody\n";
        let meta = file("templates/a.md", Some("k7f3q2xd"), content);
        let key = vault.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an id")),
        );
        assert_eq!(
            check_file(&key, &meta, content, &vault, &config),
            ClientCheck::OutOfScope
        );
    }

    #[test]
    fn matching_lines_pass_with_no_call_to_the_parser() {
        let vault = vault();
        let config = config();
        let content = b"---\nid: k7f3q2xd\n---\nbody\n";
        let meta = file("manuscript/a.md", Some("k7f3q2xd"), content);
        let key = vault.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an id")),
        );
        assert_eq!(
            check_file(&key, &meta, content, &vault, &config),
            ClientCheck::Pass
        );
        let plain = b"---\ntitle: t\n---\nbody\n";
        let meta = file("manuscript/b.md", None, plain);
        let key = vault.key_of(&meta.path, &IdentOf::NoId);
        assert_eq!(
            check_file(&key, &meta, plain, &vault, &config),
            ClientCheck::Pass
        );
    }

    #[test]
    fn descent_needs_a_higher_stamp_and_a_covering_base() {
        let from = stamp(5);
        assert!(descends(&stamp(6), &None, &from, false));
        assert!(!descends(&stamp(6), &None, &from, true));
        assert!(descends(&stamp(6), &Some(stamp(5)), &from, false));
        assert!(descends(&stamp(6), &Some(stamp(5)), &from, true));
        assert!(descends(&stamp(6), &Some(stamp(7)), &from, false));
        assert!(descends(&stamp(6), &Some(stamp(7)), &from, true));
        assert!(!descends(&stamp(5), &None, &from, false));
        assert!(!descends(&stamp(4), &None, &from, false));
        assert!(!descends(&stamp(6), &Some(stamp(4)), &from, false));
        assert!(!descends(&stamp(6), &Some(stamp(4)), &from, true));
        assert!(same_stamp(&stamp(5), &from));
        assert!(!same_stamp(&stamp(6), &from));
    }
}
