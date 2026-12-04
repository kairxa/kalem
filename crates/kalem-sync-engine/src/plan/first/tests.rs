use super::*;
use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::ProjectKey;
use crate::local::{LocalEntry, LocalView};
use crate::meta::FileMeta;
use crate::model::{B3, DeviceId, Ident, Stamp, Version};
use std::collections::{BTreeMap, BTreeSet};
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

fn device() -> DeviceId {
    DeviceId::parse("abcdefgh").expect("a device")
}

fn state() -> SyncState {
    SyncState {
        device: device(),
        lamport: 0,
        lease: 64,
        cursor: None,
        entries: BTreeMap::new(),
        pending: BTreeMap::new(),
        applying: BTreeMap::new(),
        strays: BTreeMap::new(),
        parked: BTreeMap::new(),
        pause: None,
        bulk_keep: BTreeSet::new(),
        opaque_hold: BTreeSet::new(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: BTreeMap::new(),
        eol_forms: BTreeMap::new(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    }
}

fn stamp() -> Stamp {
    Stamp {
        counter: 1,
        device: device(),
    }
}

#[test]
fn pairs_share_a_fold_with_two_keys() {
    let vault = vault();
    let local = LocalView {
        files: BTreeMap::from([(
            "manuscript/scene.md".to_owned(),
            LocalEntry {
                size: 10,
                blake3: Some(B3::of(b"ours")),
                ident: IdentOf::Id(Ident::parse("ours0001").expect("an id")),
            },
        )]),
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: false,
        adopted: Vec::new(),
    };
    let content = b"theirs";
    let remote_key = vault.key_of(
        "elsewhere.md",
        &IdentOf::Id(Ident::parse("theirs01").expect("an id")),
    );
    let remote = RemoteView {
        objects: BTreeMap::from([(
            remote_key.clone(),
            super::super::types::RemoteObject::File {
                version: Version::new("2".to_owned()),
                meta: FileMeta {
                    path: "manuscript/SCENE.md".to_owned(),
                    stamp: stamp(),
                    base: None,
                    size: content.len() as u64,
                    blake3: B3::of(content),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse("theirs01"),
                    rule: 1,
                },
                content: content.to_vec(),
            },
        )]),
        complete: true,
    };
    let pairs = same_name_pairs(&state(), &local, &remote, &vault);
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].local_path, "manuscript/scene.md");
    assert_eq!(pairs[0].remote_key, remote_key);
}

#[test]
fn id_line_only_differences_skip_the_copy() {
    let ours = b"---\nid: ours0001\n---\nbody\n";
    let theirs = b"---\nid: theirs01\n---\nbody\n";
    assert!(differs_only_in_id_line(ours, theirs));
    let changed = b"---\nid: theirs01\n---\nother\n";
    assert!(!differs_only_in_id_line(ours, changed));
    assert!(!differs_only_in_id_line(ours, ours));
}

#[test]
fn a_different_book_pauses() {
    assert!(is_different_book(Some("book-a"), Some("book-b")));
    assert!(!is_different_book(Some("book-a"), Some("book-a")));
    assert!(!is_different_book(None, Some("book-b")));
}
