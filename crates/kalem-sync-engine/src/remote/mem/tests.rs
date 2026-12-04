use super::*;
use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::ProjectKey;
use crate::meta::{BlobMeta, FileMeta, RULE};
use crate::model::{B3, DeviceId, IdentOf, Stamp};
use crate::vault::{Sealed, VaultKeys, seal_blob, seal_file};
use zeroize::Zeroizing;

fn vault_keys() -> VaultKeys {
    let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
    VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn stamp() -> Stamp {
    Stamp {
        counter: 1,
        device: DeviceId::parse("abcdefgh").expect("a test device"),
    }
}

fn file_key(keys: &VaultKeys, path: &str) -> Key {
    keys.key_of(path, &IdentOf::NoId)
}

fn sealed(keys: &VaultKeys, key: &Key, path: &str, content: &[u8]) -> Sealed {
    let meta = FileMeta {
        path: path.to_owned(),
        stamp: stamp(),
        base: None,
        size: content.len() as u64,
        blake3: B3::of(content),
        deflate: false,
        blob: None,
        ident: None,
        rule: RULE,
    };
    seal_file(keys, key, &meta, content).expect("a sealed test file")
}

fn put(
    remote: &mut MemRemote,
    keys: &VaultKeys,
    key: &Key,
    path: &str,
    cond: Cond,
    content: &[u8],
) -> Result<Reply, Fault> {
    let body = sealed(keys, key, path, content);
    put_sealed(remote, key, cond, body)
}

fn put_sealed(remote: &mut MemRemote, key: &Key, cond: Cond, body: Sealed) -> Result<Reply, Fault> {
    remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond,
        body,
    })
}

fn stored_version(reply: Result<Reply, Fault>) -> Version {
    match reply {
        Ok(Reply::Stored {
            version: Some(version),
            ..
        }) => version,
        other => panic!("a stored version, not {other:?}"),
    }
}

fn create(remote: &mut MemRemote, keys: &VaultKeys, path: &str, content: &[u8]) -> (Key, Version) {
    let key = file_key(keys, path);
    let version = stored_version(put(remote, keys, &key, path, Cond::IfNoneMatchAny, content));
    (key, version)
}

fn get_bytes(remote: &mut MemRemote, key: &Key) -> (Version, Vec<u8>) {
    match remote.exec(&RemoteOp::Get { key: key.clone() }) {
        Ok(Reply::Object { version, body, .. }) => (version, body.bytes().to_vec()),
        other => panic!("an object, not {other:?}"),
    }
}

fn list_all(remote: &mut MemRemote, prefix: Prefix) -> Vec<Listed> {
    let mut out = Vec::new();
    let mut after = None;
    loop {
        match remote.exec(&RemoteOp::List {
            prefix,
            after: after.clone(),
        }) {
            Ok(Reply::Listed { items, next, .. }) => {
                out.extend(items);
                if next.is_none() {
                    return out;
                }
                after = next;
            }
            other => panic!("a listing, not {other:?}"),
        }
    }
}

fn changes_all(remote: &mut MemRemote, since: Option<Cursor>) -> Vec<Change> {
    let mut out = Vec::new();
    let mut since = since;
    loop {
        match remote.exec(&RemoteOp::Changes {
            since,
            prefix: Prefix::F,
        }) {
            Ok(Reply::Changes {
                items,
                cursor,
                more,
            }) => {
                out.extend(items);
                if !more {
                    return out;
                }
                since = Some(cursor);
            }
            other => panic!("a feed page, not {other:?}"),
        }
    }
}

#[test]
fn model_linearises_writes_per_key() {
    let mut model = VaultModel::new();
    let key = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
    let first = model
        .put(
            &key,
            &Cond::IfNoneMatchAny,
            Version::new("1".to_owned()),
            vec![1],
        )
        .expect("the first create lands");
    assert_eq!(first.as_str(), "1");
    match model.put(
        &key,
        &Cond::IfNoneMatchAny,
        Version::new("2".to_owned()),
        vec![2],
    ) {
        Err(Current::Known(Some(current))) => {
            assert_eq!(current.version.as_str(), "1");
            assert_eq!(current.size, 1);
        }
        other => panic!("a 412 with the row, not {other:?}"),
    }
    model
        .put(
            &key,
            &Cond::IfMatch(Version::new("1".to_owned())),
            Version::new("2".to_owned()),
            vec![2, 3],
        )
        .expect("the matching write lands");
    match model.put(
        &key,
        &Cond::IfMatch(Version::new("1".to_owned())),
        Version::new("3".to_owned()),
        vec![4],
    ) {
        Err(Current::Known(Some(current))) => assert_eq!(current.version.as_str(), "2"),
        other => panic!("a 412 with the row, not {other:?}"),
    }
    let missing = Key::parse(&format!("f/{}", "b".repeat(25) + "a")).expect("a key");
    assert_eq!(
        model.put(
            &missing,
            &Cond::IfMatch(Version::new("9".to_owned())),
            Version::new("9".to_owned()),
            vec![9],
        ),
        Err(Current::Known(None))
    );
    let (listed, bytes) = model.get(&key).expect("the object");
    assert_eq!(listed.version.as_str(), "2");
    assert_eq!(listed.size, 2);
    assert_eq!(listed.parts, 1);
    assert_eq!(listed.hash, Some(part_hash(&[2, 3])));
    assert_eq!(bytes, &[2, 3]);
    assert_eq!(model.get(&missing), None);
}

#[test]
fn model_lists_each_key_once_oldest_first() {
    let mut model = VaultModel::new();
    let keys: Vec<Key> = ["a", "b", "c"]
        .iter()
        .map(|stem| Key::parse(&format!("f/{}{}", stem.repeat(25), "a")).expect("a key"))
        .collect();
    let conds = [None, None, None, Some("2"), Some("1"), Some("3")];
    for (i, key) in [1, 0, 2, 0, 1, 2].iter().enumerate() {
        let cond = conds[i].map_or(Cond::IfNoneMatchAny, |version| {
            Cond::IfMatch(Version::new(version.to_owned()))
        });
        model
            .put(
                &keys[*key],
                &cond,
                Version::new((i + 1).to_string()),
                vec![i as u8],
            )
            .expect("each write lands");
    }
    let (items, cursor, more) = model.changes(None, Prefix::F, 100).expect("a feed page");
    assert!(!more);
    assert_eq!(items.len(), 3);
    match &items[..] {
        [Change::Now(a), Change::Now(b), Change::Now(c)] => {
            assert_eq!(a.key, keys[0]);
            assert_eq!(a.version.as_str(), "4");
            assert_eq!(b.key, keys[1]);
            assert_eq!(b.version.as_str(), "5");
            assert_eq!(c.key, keys[2]);
            assert_eq!(c.version.as_str(), "6");
        }
        other => panic!("three newest rows, not {other:?}"),
    }
    let (items, _, more) = model
        .changes(Some(&cursor), Prefix::F, 100)
        .expect("an empty tail");
    assert!(items.is_empty() && !more);
    let blob = Key::parse(&format!("b/{}", "a".repeat(26))).expect("a blob key");
    model
        .put(
            &blob,
            &Cond::IfNoneMatchAny,
            Version::new("7".to_owned()),
            vec![7],
        )
        .expect("a blob lands");
    let (items, _, _) = model
        .changes(None, Prefix::B, 100)
        .expect("a blob feed page");
    assert_eq!(items.len(), 1);
    let (items, _, _) = model
        .changes(None, Prefix::F, 100)
        .expect("a file feed page");
    assert_eq!(items.len(), 3);
}

#[test]
fn model_pages_lists_and_covers_writes_while_paging() {
    let mut model = VaultModel::new();
    let first_id = format!("f/{}", "a".repeat(26));
    let mut keys = vec![Key::parse(&first_id).expect("a key")];
    model
        .put(
            &keys[0],
            &Cond::IfNoneMatchAny,
            Version::new("1".to_owned()),
            vec![0],
        )
        .expect("the write lands");
    let (items, next, cursor) = model.list(Prefix::F, None, 100);
    assert_eq!(items.len(), 1);
    assert_eq!(next, None);
    let cursor = cursor.expect("a first-page cursor");
    let late = Key::parse(&format!("f/{}", "b".repeat(25) + "a")).expect("a key");
    keys.push(late.clone());
    model
        .put(
            &late,
            &Cond::IfNoneMatchAny,
            Version::new("2".to_owned()),
            vec![9],
        )
        .expect("the late write lands");
    let (items, _, more) = model
        .changes(Some(&cursor), Prefix::F, 100)
        .expect("the covered feed");
    assert!(!more);
    assert_eq!(items.len(), 1);
    assert!(matches!(&items[0], Change::Now(row) if row.key == late));
    let (items, next, cursor) = model.list(Prefix::F, None, 1);
    assert_eq!(items.len(), 1);
    assert!(cursor.is_some());
    let after = next.expect("another page follows");
    assert_eq!(after, keys[0]);
    let (items, next, cursor) = model.list(Prefix::F, Some(&after), 1);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].key, late);
    assert_eq!(next, None);
    assert_eq!(cursor, None);
    let (items, _, _) = model.list(Prefix::F, None, 0);
    assert_eq!(items.len(), 1);
    let (items, cursor, more) = model.changes(None, Prefix::F, 0).expect("an empty page");
    assert!(items.is_empty() && more);
    let (items, _, more) = model
        .changes(Some(&cursor), Prefix::F, 0)
        .expect("a second empty page");
    assert!(items.is_empty() && !more);
}

#[test]
fn model_marks_server_deletes_gone_and_expires_cursors() {
    let mut model = VaultModel::new();
    let key = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
    model
        .put(
            &key,
            &Cond::IfNoneMatchAny,
            Version::new("1".to_owned()),
            vec![1],
        )
        .expect("the write lands");
    let (_, _, cursor) = model.list(Prefix::F, None, 100);
    let cursor = cursor.expect("a cursor");
    assert!(model.server_delete(&key));
    assert!(!model.server_delete(&key));
    assert_eq!(model.get(&key), None);
    let (items, _, _) = model
        .changes(Some(&cursor), Prefix::F, 100)
        .expect("the feed");
    assert_eq!(items, vec![Change::Gone(key.clone())]);
    let (items, _, _) = model.list(Prefix::F, None, 100);
    assert!(items.is_empty());
    model.expire_cursors();
    assert_eq!(
        model.changes(Some(&cursor), Prefix::F, 100),
        Err(Fault::CursorExpired)
    );
    let (items, _, _) = model
        .changes(None, Prefix::F, 100)
        .expect("from the beginning still reads");
    assert_eq!(items, vec![Change::Gone(key.clone())]);
    assert_eq!(
        model.changes(Some(&Cursor::new("v9.1.2".to_owned())), Prefix::F, 100),
        Err(Fault::CursorExpired)
    );
    let (_, _, cursor) = model.list(Prefix::F, None, 100);
    let cursor = cursor.expect("a fresh cursor");
    let (items, _, more) = model
        .changes(Some(&cursor), Prefix::F, 100)
        .expect("the feed resumes");
    assert!(items.is_empty() && !more);
}

#[test]
fn model_reads_stale_but_plausible_under_a_lag() {
    let mut model = VaultModel::new();
    let keys: Vec<Key> = ["a", "b", "c"]
        .iter()
        .map(|stem| Key::parse(&format!("f/{}{}", stem.repeat(25), "a")).expect("a key"))
        .collect();
    for (i, key) in keys.iter().enumerate() {
        model
            .put(
                key,
                &Cond::IfNoneMatchAny,
                Version::new((i + 1).to_string()),
                vec![i as u8],
            )
            .expect("each write lands");
    }
    let cap = model.seq();
    model
        .put(
            &keys[0],
            &Cond::IfMatch(Version::new("1".to_owned())),
            Version::new("4".to_owned()),
            vec![30],
        )
        .expect("the write lands");
    assert!(model.server_delete(&keys[1]));
    model
        .put(
            &keys[2],
            &Cond::IfMatch(Version::new("3".to_owned())),
            Version::new("5".to_owned()),
            vec![50],
        )
        .expect("the write lands");
    model
        .put(
            &keys[2],
            &Cond::IfMatch(Version::new("5".to_owned())),
            Version::new("6".to_owned()),
            vec![60],
        )
        .expect("the write lands");
    assert!(model.server_delete(&keys[2]));
    let (items, _, _) = model.list_where(Prefix::F, None, 100, Some(cap), &|_| false);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].version.as_str(), "1");
    assert_eq!(items[1].version.as_str(), "2");
    let mut since = None;
    let mut seen = 0;
    let mut ended = false;
    for _ in 0..10 {
        let (items, cursor, more) = model
            .changes_where(since.as_ref(), Prefix::F, 1, Some(cap), &|_| false)
            .expect("a lagged page");
        seen += items.len();
        if !more {
            ended = true;
            break;
        }
        since = Some(cursor);
    }
    assert!(ended, "the lagged feed pages to its end");
    assert_eq!(seen, 2);
    let (items, _, _) = model
        .changes_where(None, Prefix::F, 100, Some(cap), &|key| key == &keys[1])
        .expect("the lagged feed");
    assert_eq!(items.len(), 1);
    assert!(matches!(&items[0], Change::Now(row) if row.version.as_str() == "1"));
}

#[test]
fn dialects_mint_caps_and_versions() {
    let keys = vault_keys();
    let mut hosted = MemRemote::hosted();
    let mut salty = MemRemote::list_only(7);
    assert_eq!(
        hosted.caps(),
        Caps {
            needs_write_epoch: false,
            changes: true,
            current_on_412: true,
            hash_in_listing: true,
            conditions: Conditions::Honoured,
            single_put_max: 67_108_864,
            part_size: 16_777_216,
        }
    );
    assert_eq!(
        salty.caps(),
        Caps {
            needs_write_epoch: false,
            changes: false,
            current_on_412: false,
            hash_in_listing: false,
            conditions: Conditions::Honoured,
            single_put_max: 67_108_864,
            part_size: 16_777_216,
        }
    );
    let (key, first) = create(&mut hosted, &keys, "a.md", b"one");
    assert_eq!(first.as_str(), "1");
    let version = stored_version(put(
        &mut hosted,
        &keys,
        &key,
        "a.md",
        Cond::IfMatch(first),
        b"two",
    ));
    assert_eq!(version.as_str(), "2");
    let (same_key, etag) = create(&mut salty, &keys, "a.md", b"one");
    assert_eq!(same_key, key);
    assert_eq!(etag.as_str().len(), 32);
    assert!(etag.as_str().bytes().all(|b| b.is_ascii_hexdigit()));
    let other = create(&mut salty, &keys, "b.md", b"one").1;
    assert_ne!(etag, other);
    let mut plain = MemRemote::list_only(8);
    let resalted = create(&mut plain, &keys, "a.md", b"one").1;
    assert_ne!(etag, resalted);
    assert!(list_all(&mut hosted, Prefix::F)[0].hash.is_some());
    assert!(list_all(&mut salty, Prefix::F)[0].hash.is_none());
    match put(
        &mut hosted,
        &keys,
        &key,
        "a.md",
        Cond::IfMatch(Version::new("1".to_owned())),
        b"stale",
    ) {
        Ok(Reply::Precondition {
            current: Current::Known(Some(current)),
        }) => assert_eq!(current.version.as_str(), "2"),
        other => panic!("a hosted 412 with the row, not {other:?}"),
    }
    let etag_now = list_all(&mut salty, Prefix::F)
        .into_iter()
        .find(|row| row.key == key)
        .expect("the row")
        .version;
    match put(
        &mut salty,
        &keys,
        &key,
        "a.md",
        Cond::IfMatch(etag_now),
        b"also stale",
    ) {
        Ok(Reply::Precondition {
            current: Current::Unknown,
        }) => panic!("a matching ETag lands, even on list-only"),
        Ok(Reply::Stored { .. }) => {}
        other => panic!("a stored write, not {other:?}"),
    }
    match put(
        &mut salty,
        &keys,
        &key,
        "a.md",
        Cond::IfMatch(Version::new("wrong".to_owned())),
        b"stale",
    ) {
        Ok(Reply::Precondition {
            current: Current::Unknown,
        }) => {}
        other => panic!("a list-only 412 with no body, not {other:?}"),
    }
    assert_eq!(
        salty.exec(&RemoteOp::Changes {
            since: None,
            prefix: Prefix::F,
        }),
        Err(Fault::Refused(501))
    );
}

#[test]
fn blobs_filter_by_prefix() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    create(&mut remote, &keys, "a.md", b"file");
    let content = b"blob bytes".to_vec();
    let id = crate::crypto::ids::bid(&keys.blob, &content);
    let key = Key::parse(&format!("b/{id}")).expect("a blob key");
    let meta = BlobMeta {
        size: content.len() as u64,
        deflate: false,
    };
    let body = seal_blob(&keys, &key, &meta, &content).expect("a sealed blob");
    match remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        body,
    }) {
        Ok(Reply::Stored {
            version: Some(_), ..
        }) => {}
        other => panic!("a stored blob, not {other:?}"),
    }
    assert_eq!(list_all(&mut remote, Prefix::F).len(), 1);
    let blobs = list_all(&mut remote, Prefix::B);
    assert_eq!(blobs.len(), 1);
    assert_eq!(blobs[0].key, key);
}

#[test]
fn lost_replies_run_and_dropped_requests_do_not() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let key = file_key(&keys, "a.md");
    let body = sealed(&keys, &key, "a.md", b"one");
    let sent = body.bytes().to_vec();
    remote.lose_replies(1);
    assert_eq!(
        put_sealed(&mut remote, &key, Cond::IfNoneMatchAny, body),
        Err(Fault::Lost)
    );
    let (_, bytes) = get_bytes(&mut remote, &key);
    assert_eq!(bytes, sent);
    remote.drop_requests(1);
    assert_eq!(
        put(
            &mut remote,
            &keys,
            &key,
            "a.md",
            Cond::IfMatch(Version::new("1".to_owned())),
            b"two",
        ),
        Err(Fault::Lost)
    );
    let (version, _) = get_bytes(&mut remote, &key);
    assert_eq!(version.as_str(), "1");
    remote.lose_replies(1);
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::Lost)
    );
}

#[test]
fn delayed_writes_land_on_their_later_call() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let key = file_key(&keys, "a.md");
    let body = sealed(&keys, &key, "a.md", b"one");
    let sent = body.bytes().to_vec();
    remote.delay_write(2);
    assert_eq!(
        put_sealed(&mut remote, &key, Cond::IfNoneMatchAny, body),
        Err(Fault::Lost)
    );
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::NotFound)
    );
    let (_, bytes) = get_bytes(&mut remote, &key);
    assert_eq!(bytes, sent);
    let (version, _) = get_bytes(&mut remote, &key);
    remote.delay_write(2);
    assert_eq!(
        put(
            &mut remote,
            &keys,
            &key,
            "a.md",
            Cond::IfMatch(version.clone()),
            b"late",
        ),
        Err(Fault::Lost)
    );
    let body = sealed(&keys, &key, "a.md", b"winner");
    let winner = body.bytes().to_vec();
    stored_version(put_sealed(&mut remote, &key, Cond::IfMatch(version), body));
    let (_, bytes) = get_bytes(&mut remote, &key);
    assert_eq!(bytes, winner);
    assert!(matches!(
        put(
            &mut remote,
            &keys,
            &key,
            "a.md",
            Cond::IfMatch(Version::new("1".to_owned())),
            b"stale",
        ),
        Ok(Reply::Precondition { .. })
    ));
}

#[test]
fn hiding_lying_stale_and_corrupt_reads() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let key = file_key(&keys, "a.md");
    let one = sealed(&keys, &key, "a.md", b"one");
    let one_bytes = one.bytes().to_vec();
    let first = stored_version(put_sealed(&mut remote, &key, Cond::IfNoneMatchAny, one));
    let two = sealed(&keys, &key, "a.md", b"two");
    let two_bytes = two.bytes().to_vec();
    let second = stored_version(put_sealed(
        &mut remote,
        &key,
        Cond::IfMatch(first.clone()),
        two,
    ));
    remote.set_hidden(&key, true);
    assert!(list_all(&mut remote, Prefix::F).is_empty());
    assert!(changes_all(&mut remote, None).is_empty());
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::NotFound)
    );
    remote.set_hidden(&key, false);
    assert_eq!(list_all(&mut remote, Prefix::F).len(), 1);
    remote.set_gone(&key, true);
    assert!(list_all(&mut remote, Prefix::F).is_empty());
    assert_eq!(
        changes_all(&mut remote, None),
        vec![Change::Gone(key.clone())]
    );
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::NotFound)
    );
    remote.set_gone(&key, false);
    remote.set_serve_old(&key, true);
    let (version, bytes) = get_bytes(&mut remote, &key);
    assert_eq!(version, first);
    assert_eq!(bytes, one_bytes);
    remote.set_serve_old(&key, false);
    let (version, _) = get_bytes(&mut remote, &key);
    assert_eq!(version, second);
    let single = file_key(&keys, "b.md");
    let only = sealed(&keys, &single, "b.md", b"only");
    let only_bytes = only.bytes().to_vec();
    stored_version(put_sealed(&mut remote, &single, Cond::IfNoneMatchAny, only));
    remote.set_serve_old(&single, true);
    let (_, bytes) = get_bytes(&mut remote, &single);
    assert_eq!(bytes, only_bytes);
    remote.set_serve_old(&single, false);
    remote.set_corrupt(&key, true);
    let (_, bytes) = get_bytes(&mut remote, &key);
    assert_ne!(bytes, two_bytes);
    remote.set_corrupt(&key, false);
    let (_, bytes) = get_bytes(&mut remote, &key);
    assert_eq!(bytes, two_bytes);
    remote.set_list_lag(true);
    stored_version(put(
        &mut remote,
        &keys,
        &key,
        "a.md",
        Cond::IfMatch(second),
        b"three",
    ));
    let rows = list_all(&mut remote, Prefix::F);
    assert_eq!(rows.len(), 2);
    let row = rows.iter().find(|row| row.key == key).expect("the row");
    assert_eq!(row.version.as_str(), "2");
    remote.set_list_lag(false);
    let rows = list_all(&mut remote, Prefix::F);
    let row = rows.iter().find(|row| row.key == key).expect("the row");
    assert_eq!(row.version.as_str(), "4");
}

#[test]
fn damage_and_newer_bytes_stay_while_transients_heal() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let (key, _) = create(&mut remote, &keys, "a.md", b"one");
    let (other, _) = create(&mut remote, &keys, "b.md", b"two");
    let before = get_bytes(&mut remote, &key).1;
    assert!(remote.corrupt_at_rest(&key));
    let after = get_bytes(&mut remote, &key).1;
    assert_ne!(before, after);
    let mut newer = sealed(&keys, &other, "b.md", b"two").bytes().to_vec();
    newer[4] = 2;
    assert!(remote.serve_newer(&other, newer.clone()));
    assert_eq!(get_bytes(&mut remote, &other).1, newer);
    let missing = file_key(&keys, "missing.md");
    assert!(!remote.corrupt_at_rest(&missing));
    assert!(!remote.serve_newer(&missing, vec![1]));
    remote.lose_replies(1);
    remote.drop_requests(1);
    remote.delay_write(1);
    remote.set_list_lag(true);
    remote.set_hidden(&key, true);
    remote.set_gone(&key, true);
    remote.set_serve_old(&key, true);
    remote.set_corrupt(&key, true);
    remote.busy_next(1, None);
    remote.refuse_next(1, 500);
    remote.set_partitioned(true);
    remote.set_page_len(2);
    remote.set_object_max(Some(100));
    remote.refuse_key(&key, 400, None);
    remote.heal();
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::NoResend {
            status: 400,
            max: None
        })
    );
    remote.clear_key_refusal(&key);
    assert_eq!(get_bytes(&mut remote, &key).1, after);
    assert_eq!(get_bytes(&mut remote, &other).1, newer);
    assert_eq!(list_all(&mut remote, Prefix::F).len(), 2);
}

#[test]
fn busy_refused_partitioned_and_short_pages() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    remote.busy_next(1, Some(30));
    remote.busy_next(1, None);
    remote.refuse_next(1, 404);
    assert_eq!(
        remote.exec(&RemoteOp::Get {
            key: file_key(&keys, "a.md"),
        }),
        Err(Fault::Refused(404))
    );
    assert_eq!(
        remote.exec(&RemoteOp::Get {
            key: file_key(&keys, "a.md"),
        }),
        Err(Fault::Busy {
            retry_after: Some(30)
        })
    );
    assert_eq!(
        remote.exec(&RemoteOp::Get {
            key: file_key(&keys, "a.md"),
        }),
        Err(Fault::Busy { retry_after: None })
    );
    remote.set_partitioned(true);
    assert_eq!(
        remote.exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: None,
        }),
        Err(Fault::Lost)
    );
    remote.set_partitioned(false);
    for name in ["a.md", "b.md", "c.md"] {
        create(&mut remote, &keys, name, b"x");
    }
    remote.set_page_len(2);
    let mut pages = 0;
    let mut after = None;
    loop {
        match remote.exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: after.clone(),
        }) {
            Ok(Reply::Listed { items, next, .. }) => {
                pages += 1;
                assert!(items.len() <= 2);
                if next.is_none() {
                    break;
                }
                after = next;
            }
            other => panic!("a listing, not {other:?}"),
        }
    }
    assert_eq!(pages, 2);
    assert_eq!(changes_all(&mut remote, None).len(), 3);
    remote.set_page_len(0);
    match remote.exec(&RemoteOp::Changes {
        since: None,
        prefix: Prefix::F,
    }) {
        Ok(Reply::Changes { items, more, .. }) => {
            assert!(items.is_empty() && more);
        }
        other => panic!("an empty page, not {other:?}"),
    }
    match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed { items, .. }) => assert_eq!(items.len(), 1),
        other => panic!("a listing, not {other:?}"),
    }
}

#[test]
fn size_caps_and_policy_refusals_park() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let (key, _) = create(&mut remote, &keys, "a.md", b"small");
    remote.set_object_max(Some(40));
    match put(
        &mut remote,
        &keys,
        &key,
        "a.md",
        Cond::IfNoneMatchAny,
        b"small",
    ) {
        Err(Fault::NoResend { status: 413, max }) => assert_eq!(max, Some(40)),
        other => panic!("a 413 with its max, not {other:?}"),
    }
    remote.set_single_put_max(30);
    match put(
        &mut remote,
        &keys,
        &key,
        "a.md",
        Cond::IfNoneMatchAny,
        b"small",
    ) {
        Err(Fault::NoResend { status: 413, max }) => assert_eq!(max, Some(30)),
        other => panic!("a 413 with its max, not {other:?}"),
    }
    assert_eq!(remote.caps().single_put_max, 30);
    remote.set_part_size(100);
    assert_eq!(remote.caps().part_size, 100);
    remote.set_object_max(None);
    remote.set_single_put_max(DEFAULT_SINGLE_PUT_MAX);
    remote.set_part_size(DEFAULT_PART_SIZE);
    remote.refuse_list(400);
    assert_eq!(
        remote.exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: None,
        }),
        Err(Fault::NoResend {
            status: 400,
            max: None
        })
    );
    remote.clear_list_refusal();
    remote.refuse_changes(416);
    assert_eq!(
        remote.exec(&RemoteOp::Changes {
            since: None,
            prefix: Prefix::F,
        }),
        Err(Fault::NoResend {
            status: 416,
            max: None
        })
    );
    remote.clear_changes_refusal();
    remote.refuse_key(&key, 428, None);
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::NoResend {
            status: 428,
            max: None
        })
    );
    assert_eq!(
        put(&mut remote, &keys, &key, "a.md", Cond::IfNoneMatchAny, b"x"),
        Err(Fault::NoResend {
            status: 428,
            max: None
        })
    );
    remote.clear_key_refusal(&key);
    assert!(remote.exec(&RemoteOp::Get { key: key.clone() }).is_ok());
    for status in [400, 411, 416, 428] {
        remote.refuse_key(&key, status, None);
        assert_eq!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Err(Fault::NoResend { status, max: None })
        );
        remote.clear_key_refusal(&key);
    }
}

#[test]
fn expiry_and_server_deletes_show_in_the_feed() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let (key, _) = create(&mut remote, &keys, "a.md", b"one");
    let cursor = match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed {
            cursor: Some(cursor),
            ..
        }) => cursor,
        other => panic!("a first-page cursor, not {other:?}"),
    };
    assert!(remote.server_delete(&key));
    assert_eq!(
        changes_all(&mut remote, Some(cursor.clone())),
        vec![Change::Gone(key.clone())]
    );
    assert_eq!(
        remote.exec(&RemoteOp::Get { key: key.clone() }),
        Err(Fault::NotFound)
    );
    remote.expire_cursors();
    assert_eq!(
        remote.exec(&RemoteOp::Changes {
            since: Some(cursor),
            prefix: Prefix::F,
        }),
        Err(Fault::CursorExpired)
    );
    let cursor = match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed {
            cursor: Some(cursor),
            ..
        }) => cursor,
        other => panic!("a fresh cursor, not {other:?}"),
    };
    assert!(changes_all(&mut remote, Some(cursor)).is_empty());
}

#[test]
fn the_write_log_records_every_commit_in_order() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let a = file_key(&keys, "a.md");
    let one = sealed(&keys, &a, "a.md", b"one");
    let one_bytes = one.bytes().to_vec();
    let first = stored_version(put_sealed(&mut remote, &a, Cond::IfNoneMatchAny, one));
    let (b, _) = create(&mut remote, &keys, "b.md", b"two");
    let three = sealed(&keys, &a, "a.md", b"three");
    let three_bytes = three.bytes().to_vec();
    stored_version(put_sealed(
        &mut remote,
        &a,
        Cond::IfMatch(first.clone()),
        three,
    ));
    let _ = put(
        &mut remote,
        &keys,
        &a,
        "a.md",
        Cond::IfMatch(first),
        b"stale",
    );
    remote.drop_requests(1);
    let _ = put(
        &mut remote,
        &keys,
        &b,
        "b.md",
        Cond::IfNoneMatchAny,
        b"dropped",
    );
    let log = remote.write_log();
    assert_eq!(log.len(), 3);
    assert_eq!(log[0].key, a);
    assert_eq!(log[0].seq, 1);
    assert_eq!(log[0].cond, Cond::IfNoneMatchAny);
    assert_eq!(log[0].bytes, one_bytes);
    assert_eq!(log[1].key, b);
    assert_eq!(log[1].seq, 2);
    assert_eq!(log[2].key, a);
    assert_eq!(log[2].seq, 3);
    assert_eq!(log[2].bytes, three_bytes);
    assert!(matches!(log[2].cond, Cond::IfMatch(_)));
}

#[test]
fn expire_upload_forgets_open_and_remembered_ids() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let key = file_key(&keys, "a.md");
    let body = sealed(&keys, &key, "a.md", b"content");
    let bytes = body.bytes().to_vec();
    let at = bytes.len() / 2;
    let slices = [&bytes[..at], &bytes[at..]];
    let digests: Vec<[u8; 32]> = slices.iter().map(|part| part_hash(part)).collect();
    let hash = multipart_hash(&digests).expect("two parts hash");
    let create = |remote: &mut MemRemote| match remote.exec(&RemoteOp::UploadCreate {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        size: bytes.len() as u64,
        parts: 2,
        hash,
    }) {
        Ok(Reply::UploadCreated { upload, .. }) => upload,
        other => panic!("a created upload, not {other:?}"),
    };
    let upload = create(&mut remote);
    assert!(remote.expire_upload(&upload), "an open id expires");
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: None,
                upload: upload.clone()
            }),
            Err(Fault::UploadExpired)
        ),
        "the expired id answers expired"
    );
    assert!(!remote.expire_upload(&upload), "twice expires once");
    assert!(
        !remote.expire_upload("u-no-such"),
        "an unknown id was never there"
    );
    let upload = create(&mut remote);
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: None,
                upload
            }),
            Err(Fault::NoResend { status: 400, .. })
        ),
        "the re-created upload holds no part"
    );
}

#[test]
fn forced_mismatches_store_nothing_and_heal() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let key = file_key(&keys, "a.md");
    remote.mismatch_next_puts(1);
    assert!(
        matches!(
            put(
                &mut remote,
                &keys,
                &key,
                "a.md",
                Cond::IfNoneMatchAny,
                b"one"
            ),
            Err(Fault::HashMismatch)
        ),
        "the forced PUT mismatches"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Err(Fault::NotFound)
        ),
        "the mismatch stores nothing"
    );
    let version = stored_version(put(
        &mut remote,
        &keys,
        &key,
        "a.md",
        Cond::IfNoneMatchAny,
        b"one",
    ));
    assert_eq!(version.as_str(), "1");
    remote.mismatch_next_parts(2);
    remote.heal();
    let body = sealed(&keys, &key, "a.md", b"two");
    let bytes = body.bytes().to_vec();
    let at = bytes.len() / 2;
    let slices = [&bytes[..at], &bytes[at..]];
    let digests: Vec<[u8; 32]> = slices.iter().map(|part| part_hash(part)).collect();
    let hash = multipart_hash(&digests).expect("two parts hash");
    let upload = match remote.exec(&RemoteOp::UploadCreate {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfMatch(version),
        size: bytes.len() as u64,
        parts: 2,
        hash,
    }) {
        Ok(Reply::UploadCreated { upload, .. }) => upload,
        other => panic!("a created upload, not {other:?}"),
    };
    match remote.exec(&RemoteOp::UploadPart {
        epoch: None,
        upload,
        n: 1,
        body: Body::inline(slices[0].to_vec()),
        hash: part_hash(slices[0]),
    }) {
        Ok(Reply::PartStored { n: 1 }) => {}
        other => panic!("a healed part lands, not {other:?}"),
    }
}

#[test]
fn a_swapped_then_silently_deleted_blob_heals_to_its_true_bytes() {
    let keys = vault_keys();
    let mut remote = MemRemote::hosted();
    let key = file_key(&keys, "big.md");
    let body = sealed(&keys, &key, "big.md", b"a big scene's bytes");
    let truth = body.bytes().to_vec();
    stored_version(put_sealed(&mut remote, &key, Cond::IfNoneMatchAny, body));
    assert!(remote.swap_bytes_silently(&key, b"other bytes".to_vec()));
    assert!(remote.delete_silently(&key, true));
    assert!(remote.true_tuple(&key).is_none());
    remote.heal();
    assert_eq!(remote.true_bytes(&key), Some(truth));
    assert!(!remote.bytes_swapped(&key));
}

#[test]
fn delayed_history_appends_recheck_cas_and_epoch_at_commit_time() {
    use crate::hist::HistoryKey;
    use crate::model::DeviceId;

    let keys = vault_keys();
    let dev = DeviceId::parse("dev23456").unwrap();
    let hkey = |counter: u64| HistoryKey::new(dev.clone(), counter).unwrap();
    let wire = |k: &HistoryKey| Key::parse_remote(&k.wire_key()).unwrap();
    let body_for = |k: &HistoryKey, text: &[u8]| {
        let ctx = crate::crypto::envelope::Context::new("hist", &keys.rpid, &k.wire_key());
        crate::vault::seal_with(keys.content.expose(), &ctx, b"{\"v\":2}", text)
            .expect("sealed hist")
    };

    let mut remote = MemRemote::hosted_with_epoch();
    let epoch = remote.proof_epoch().cloned();
    let k1 = hkey(1);
    let b1 = body_for(&k1, b"first");
    let b1_bytes = b1.bytes().to_vec();
    remote.delay_history_append(2);
    let res = remote.exec_proven(&RemoteOp::HistoryAppend {
        epoch: epoch.clone(),
        key: k1.clone(),
        tip: None,
        parent: None,
        body: b1,
    });
    assert_eq!(res.result, Err(Fault::Lost));
    assert!(remote.take_delayed_history_id().is_some());
    assert_eq!(
        remote.exec_proven(&RemoteOp::Get { key: wire(&k1) }).result,
        Err(Fault::NotFound)
    );
    assert!(remote.take_landed_delayed_history().is_empty());
    let got = remote.exec_proven(&RemoteOp::Get { key: wire(&k1) }).result;
    let Ok(Reply::Object {
        version: v1, body, ..
    }) = got
    else {
        panic!("delayed append should have landed: {got:?}");
    };
    assert_eq!(body.bytes(), b1_bytes.as_slice());
    assert_eq!(remote.take_landed_delayed_history().len(), 1);

    let k2 = hkey(2);
    let k3 = hkey(3);
    remote.delay_history_append(2);
    let delayed = remote.exec_proven(&RemoteOp::HistoryAppend {
        epoch: epoch.clone(),
        key: k2.clone(),
        tip: Some((k1.clone(), v1.clone())),
        parent: None,
        body: body_for(&k2, b"slow-k2"),
    });
    assert_eq!(delayed.result, Err(Fault::Lost));
    let winner = remote.exec_proven(&RemoteOp::HistoryAppend {
        epoch: epoch.clone(),
        key: k3.clone(),
        tip: Some((k1.clone(), v1.clone())),
        parent: None,
        body: body_for(&k3, b"winner-k3"),
    });
    let Ok(Reply::Stored {
        version: Some(v3), ..
    }) = winner.result
    else {
        panic!("winner k3 should commit: {:?}", winner.result);
    };
    assert_eq!(
        remote.exec_proven(&RemoteOp::Get { key: wire(&k2) }).result,
        Err(Fault::NotFound)
    );
    assert!(remote.take_landed_delayed_history().is_empty());

    let k4 = hkey(4);
    remote.delay_history_append(1);
    let res = remote.exec_proven(&RemoteOp::HistoryAppend {
        epoch: epoch.clone(),
        key: k4.clone(),
        tip: Some((k3.clone(), v3.clone())),
        parent: None,
        body: body_for(&k4, b"old-epoch"),
    });
    assert_eq!(res.result, Err(Fault::Lost));
    remote.bump_proof_epoch();
    assert_eq!(
        remote.exec_proven(&RemoteOp::Get { key: wire(&k4) }).result,
        Err(Fault::NotFound)
    );
    assert!(remote.take_landed_delayed_history().is_empty());

    let epoch2 = remote.proof_epoch().cloned();
    let k5 = hkey(5);
    remote.delay_history_append(1);
    let wrong_parent = remote.exec_proven(&RemoteOp::HistoryAppend {
        epoch: epoch2.clone(),
        key: k5.clone(),
        tip: Some((k3.clone(), v3.clone())),
        parent: Some((k1, v1)),
        body: body_for(&k5, b"delta-wrong-parent"),
    });
    assert_eq!(wrong_parent.result, Err(Fault::StaleParent));
    assert!(remote.take_delayed_history_id().is_none());
    let res = remote.exec_proven(&RemoteOp::HistoryAppend {
        epoch: epoch2,
        key: k5.clone(),
        tip: Some((k3.clone(), v3.clone())),
        parent: Some((k3.clone(), v3)),
        body: body_for(&k5, b"delta-tip-deleted"),
    });
    assert_eq!(res.result, Err(Fault::Lost));
    assert!(remote.server_delete(&wire(&k3)));
    assert_eq!(
        remote.exec_proven(&RemoteOp::Get { key: wire(&k5) }).result,
        Err(Fault::NotFound)
    );
    assert!(remote.take_landed_delayed_history().is_empty());
}
