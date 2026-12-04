mod faults;
pub use faults::remote_contract_faults;

use zeroize::Zeroizing;

use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::ids::bid;
use crate::crypto::multipart::part_hash;
use crate::crypto::secret::ProjectKey;
use crate::meta::{BlobMeta, FileMeta, RULE};
use crate::model::{B3, Cursor, DeviceId, IdentOf, Key, Stamp, Version};
#[cfg(test)]
use crate::remote::mem::MemRemote;
use crate::remote::{Change, Cond, Current, Fault, Listed, Prefix, RemoteExec, RemoteOp, Reply};
pub use crate::shared::ContractControl;
use crate::vault::{Sealed, VaultKeys, seal_blob, seal_file};

struct Sealer {
    keys: VaultKeys,
}

impl Sealer {
    fn new() -> Self {
        let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
        Self {
            keys: VaultKeys {
                rpid: "a".repeat(26),
                content: content_key(&pk),
                name: name_key(&pk),
                blob: blob_key(&pk),
                ident: ident_key(&pk),
            },
        }
    }

    fn stamp() -> Stamp {
        Stamp {
            counter: 1,
            device: DeviceId::parse("abcdefgh").expect("the suite's device"),
        }
    }

    fn file(&self, path: &str, content: &[u8]) -> (Key, Sealed) {
        let key = self.keys.key_of(path, &IdentOf::NoId);
        let meta = FileMeta {
            path: path.to_owned(),
            stamp: Self::stamp(),
            base: None,
            size: content.len() as u64,
            blake3: B3::of(content),
            deflate: false,
            blob: None,
            ident: None,
            rule: RULE,
        };
        let sealed = seal_file(&self.keys, &key, &meta, content).expect("the suite's seal");
        (key, sealed)
    }

    fn blob(&self, content: &[u8]) -> (Key, Sealed) {
        let key = Key::parse(&format!("b/{}", bid(&self.keys.blob, content)))
            .expect("the suite's blob key");
        let meta = BlobMeta {
            size: content.len() as u64,
            deflate: false,
        };
        let sealed = seal_blob(&self.keys, &key, &meta, content).expect("the suite's seal");
        (key, sealed)
    }
}

fn put_version(remote: &mut dyn RemoteExec, key: &Key, cond: Cond, body: Sealed) -> Version {
    match remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond,
        body,
    }) {
        Ok(Reply::Stored {
            version: Some(version),
            ..
        }) => version,
        other => panic!("the suite's write lands, not {}", describe(&other)),
    }
}

fn list_all(remote: &mut dyn RemoteExec, prefix: Prefix) -> Vec<Listed> {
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
            other => panic!("the suite's listing pages, not {}", describe(&other)),
        }
    }
}

fn describe(outcome: &Result<Reply, Fault>) -> String {
    match outcome {
        Ok(Reply::Listed { .. }) => "a listing".to_owned(),
        Ok(Reply::Changes { .. }) => "a feed page".to_owned(),
        Ok(Reply::Object { .. }) => "an object".to_owned(),
        Ok(Reply::Stored { .. }) => "a stored write".to_owned(),
        Ok(Reply::Precondition { .. }) => "a 412".to_owned(),
        Ok(Reply::UploadCreated { .. }) => "a created upload".to_owned(),
        Ok(Reply::PartStored { .. }) => "a stored part".to_owned(),
        Ok(Reply::Range { .. }) => "a range".to_owned(),
        Ok(Reply::Aborted) => "an aborted upload".to_owned(),
        Err(fault) => format!("{fault:?}"),
    }
}

fn describe_current(current: &Current) -> &'static str {
    match current {
        Current::Known(Some(_)) => "a known row",
        Current::Known(None) => "a known absence",
        Current::Unknown => "an unknown current",
    }
}

fn changes_all(remote: &mut dyn RemoteExec, since: Option<Cursor>) -> Vec<Change> {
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
            other => panic!("the suite's feed pages, not {}", describe(&other)),
        }
    }
}

struct LoseOnce<'a> {
    inner: &'a mut dyn RemoteExec,
    armed: bool,
}

impl RemoteExec for LoseOnce<'_> {
    fn caps(&self) -> crate::remote::Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        if self.armed {
            self.armed = false;
            let _ = self.inner.exec(op);
            return Err(Fault::Lost);
        }
        self.inner.exec(op)
    }
}

fn conditions_win_once(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    let caps = remote.caps();
    let (key, first) = sealer.file("contract/cond.md", b"first");
    let version = put_version(remote, &key, Cond::IfNoneMatchAny, first);
    let (_, second) = sealer.file("contract/cond.md", b"second");
    let (_, third) = sealer.file("contract/cond.md", b"third");
    let cond = Cond::IfMatch(version.clone());
    let one = remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: cond.clone(),
        body: second,
    });
    let two = remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond,
        body: third,
    });
    let wins = [one, two]
        .iter()
        .filter(|reply| matches!(reply, Ok(Reply::Stored { .. })))
        .count();
    assert_eq!(wins, 1, "exactly one write wins");
    let (_, again) = sealer.file("contract/cond.md", b"again");
    match remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        body: again,
    }) {
        Ok(Reply::Precondition { current }) => match (caps.current_on_412, current) {
            (true, Current::Known(Some(_))) | (false, Current::Unknown) => {}
            (true, current) => panic!(
                "a hosted 412 carries the row, not {}",
                describe_current(&current)
            ),
            (false, current) => panic!(
                "a list-only 412 carries no body, not {}",
                describe_current(&current)
            ),
        },
        other => panic!(
            "a create over an object answers 412, not {}",
            describe(&other)
        ),
    }
}

fn lost_reply_detected(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    let caps = remote.caps();
    let (key, body) = sealer.file("contract/lost.md", b"kept");
    let sha = part_hash(body.bytes());
    let mut loser = LoseOnce {
        inner: remote,
        armed: true,
    };
    assert!(
        matches!(
            loser.exec(&RemoteOp::Put {
                epoch: None,
                key: key.clone(),
                cond: Cond::IfNoneMatchAny,
                body,
            }),
            Err(Fault::Lost)
        ),
        "the armed reply is lost"
    );
    let (retry, _) = sealer.file("contract/lost.md", b"kept");
    assert!(retry == key, "the same path seals the same key");
    let inner: &mut dyn RemoteExec = loser.inner;
    match inner.exec(&RemoteOp::Get { key: key.clone() }) {
        Ok(Reply::Object { body, .. }) => {
            assert_eq!(part_hash(body.bytes()), sha, "the lost write landed");
        }
        other => panic!("a GET finds the lost write, not {}", describe(&other)),
    }
    if caps.current_on_412 {
        let (_, resend) = sealer.file("contract/lost.md", b"kept");
        match inner.exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: resend,
        }) {
            Ok(Reply::Precondition {
                current: Current::Known(Some(current)),
            }) => assert_eq!(current.hash, Some(sha), "the 412 names our hash"),
            other => panic!(
                "the resend answers 412 with our hash, not {}",
                describe(&other)
            ),
        }
    }
}

fn order_and_prefix(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    let caps = remote.caps();
    let (a, _) = sealer.file("contract/order-a.md", b"a");
    let (b, _) = sealer.file("contract/order-b.md", b"b");
    for (key, path, content) in [
        (&a, "contract/order-a.md", b"a1"),
        (&b, "contract/order-b.md", b"b1"),
        (&a, "contract/order-a.md", b"a2"),
    ] {
        let current = match remote.exec(&RemoteOp::Get { key: key.clone() }) {
            Ok(Reply::Object { version, .. }) => Cond::IfMatch(version),
            Err(Fault::NotFound) => Cond::IfNoneMatchAny,
            other => panic!("a suite read, not {}", describe(&other)),
        };
        let (_, body) = sealer.file(path, content);
        put_version(remote, key, current, body);
    }
    let (blob_key, blob) = sealer.blob(b"blob");
    put_version(remote, &blob_key, Cond::IfNoneMatchAny, blob);
    let rows = list_all(remote, Prefix::F);
    let mut keys: Vec<&Key> = rows.iter().map(|row| &row.key).collect();
    let sorted = {
        keys.sort();
        keys
    };
    let listed: Vec<&Key> = rows.iter().map(|row| &row.key).collect();
    assert!(listed == sorted, "listings come in key order");
    assert!(
        rows.iter().all(|row| row.key.is_file()),
        "the f/ listing holds no blob"
    );
    assert!(
        !rows.iter().any(|row| row.key == blob_key),
        "the blob filters out of f/"
    );
    let blobs = list_all(remote, Prefix::B);
    assert_eq!(blobs.len(), 1, "the b/ listing holds the blob");
    assert!(blobs[0].key == blob_key, "the b/ listing holds the blob");
    if !caps.changes {
        return;
    }
    let feed = changes_all(remote, None);
    let mut seen = std::collections::BTreeSet::new();
    for change in &feed {
        let key = match change {
            Change::Now(row) => &row.key,
            Change::Gone(key) => key,
        };
        assert!(seen.insert(key), "the feed lists each key once");
    }
}

fn cursor_covers_paging(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    let caps = remote.caps();
    let cursor = match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed {
            cursor: Some(cursor),
            ..
        }) => cursor,
        other => panic!("a first-page cursor, not {}", describe(&other)),
    };
    let (key, body) = sealer.file("contract/paged.md", b"paged");
    put_version(remote, &key, Cond::IfNoneMatchAny, body);
    if caps.changes {
        let feed = changes_all(remote, Some(cursor));
        assert!(
            feed.iter()
                .any(|change| matches!(change, Change::Now(row) if row.key == key)),
            "the cursor covers the write made while paging"
        );
    } else {
        let rows = list_all(remote, Prefix::F);
        assert!(
            rows.iter().any(|row| row.key == key),
            "the next listing shows the write made while paging"
        );
    }
}

pub fn remote_contract(remote: &mut dyn RemoteExec) {
    let sealer = Sealer::new();
    conditions_win_once(remote, &sealer);
    lost_reply_detected(remote, &sealer);
    order_and_prefix(remote, &sealer);
    cursor_covers_paging(remote, &sealer);
    ranges(remote, &sealer);
}

pub fn remote_contract_uploads(remote: &mut dyn RemoteExec) {
    let sealer = Sealer::new();
    uploads(remote, &sealer);
    ranges_multipart(remote, &sealer);
}

fn suite_bytes(seed: u64) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64.wrapping_add(seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    (0..300)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 256) as u8
        })
        .collect()
}

fn suite_multipart_hash(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let digests: Vec<[u8; 32]> = parts
        .iter()
        .map(|part| Sha256::digest(part).into())
        .collect();
    if digests.len() == 1 {
        return digests[0];
    }
    let mut hasher = Sha256::new();
    for digest in &digests {
        hasher.update(digest);
    }
    hasher.finalize().into()
}

fn suite_slices(bytes: &[u8]) -> Vec<&[u8]> {
    let slices: Vec<&[u8]> = bytes.chunks(100).collect();
    assert!(
        slices.len() >= 2,
        "the suite's upload objects slice to 2 parts or more"
    );
    slices
}

fn create_upload(
    remote: &mut dyn RemoteExec,
    key: &Key,
    cond: Cond,
    bytes: &[u8],
) -> (String, Vec<Vec<u8>>) {
    let slices = suite_slices(bytes);
    let parts: Vec<Vec<u8>> = slices.iter().map(|slice| slice.to_vec()).collect();
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    let hash = suite_multipart_hash(&refs);
    match remote.exec(&RemoteOp::UploadCreate {
        epoch: None,
        key: key.clone(),
        cond,
        size: bytes.len() as u64,
        parts: parts.len() as u32,
        hash,
    }) {
        Ok(Reply::UploadCreated { upload, .. }) => (upload, parts),
        other => panic!("the suite's create lands, not {}", describe(&other)),
    }
}

fn put_part(remote: &mut dyn RemoteExec, upload: &str, n: u32, part: &[u8]) {
    use sha2::{Digest, Sha256};
    let hash: [u8; 32] = Sha256::digest(part).into();
    match remote.exec(&RemoteOp::UploadPart {
        epoch: None,
        upload: upload.to_owned(),
        n,
        body: crate::remote::Body::inline(part.to_vec()),
        hash,
    }) {
        Ok(Reply::PartStored { n: ack }) => {
            assert_eq!(ack, n, "the ack names the part sent");
        }
        other => panic!("the suite's part lands, not {}", describe(&other)),
    }
}

fn complete_upload(remote: &mut dyn RemoteExec, upload: &str) -> Version {
    match remote.exec(&RemoteOp::UploadComplete {
        epoch: None,
        upload: upload.to_owned(),
    }) {
        Ok(Reply::Stored {
            version: Some(version),
            ..
        }) => version,
        other => panic!("the suite's complete lands, not {}", describe(&other)),
    }
}

fn ranges(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    use sha2::{Digest, Sha256};
    let (key, sealed) = sealer.file("contract/ranged.md", &suite_bytes(3));
    let bytes = sealed.bytes().to_vec();
    let version = put_version(remote, &key, Cond::IfNoneMatchAny, sealed);
    let size = bytes.len() as u64;
    let hash: [u8; 32] = Sha256::digest(&bytes).into();
    match remote.exec(&RemoteOp::GetRange {
        key: key.clone(),
        start: 100,
        end: 199,
    }) {
        Ok(Reply::Range {
            version: got,
            total,
            parts,
            hash: got_hash,
            body,
        }) => {
            assert!(got == version, "the range serves the version");
            assert_eq!(total, size, "the range serves the total");
            assert_eq!(parts, 1, "a PUT object has one part");
            assert_eq!(got_hash, hash, "the range serves the plain hash");
            assert_eq!(body.bytes(), &bytes[100..200], "the range serves its span");
        }
        other => panic!("a middle span reads, not {}", describe(&other)),
    }
    match remote.exec(&RemoteOp::GetRange {
        key: key.clone(),
        start: 0,
        end: size + 1_000,
    }) {
        Ok(Reply::Range { body, .. }) => {
            assert_eq!(
                body.bytes(),
                bytes.as_slice(),
                "the end past the size clips to it"
            );
        }
        other => panic!("a clipped range reads, not {}", describe(&other)),
    }
    for start in [size, size + 1] {
        assert!(
            matches!(
                remote.exec(&RemoteOp::GetRange {
                    key: key.clone(),
                    start,
                    end: start,
                }),
                Err(Fault::NoResend { status: 416, .. })
            ),
            "a start at or past the size is a 416"
        );
    }
}

#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 234 lines and complexity 36"
)]
fn uploads(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    use sha2::{Digest, Sha256};
    let keyed_412 = remote.caps().current_on_412;
    let (key, sealed) = sealer.file("contract/up-round.md", &suite_bytes(7));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    for (index, part) in parts.iter().enumerate() {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    let version = complete_upload(remote, &upload);
    match remote.exec(&RemoteOp::Get { key: key.clone() }) {
        Ok(Reply::Object {
            version: got,
            parts: got_parts,
            body,
        }) => {
            assert!(got == version, "the GET serves the stored version");
            assert_eq!(
                got_parts,
                parts.len() as u32,
                "the GET serves the part count"
            );
            assert_eq!(
                body.bytes(),
                bytes.as_slice(),
                "the GET serves the whole bytes"
            );
        }
        other => panic!("the uploaded object reads back, not {}", describe(&other)),
    }
    let row = list_all(remote, Prefix::F)
        .into_iter()
        .find(|row| row.key == key)
        .expect("the listing shows the upload");
    assert_eq!(
        row.parts,
        parts.len() as u32,
        "the listing shows the part count"
    );
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    if keyed_412 {
        assert_eq!(
            row.hash,
            Some(suite_multipart_hash(&refs)),
            "the listing shows the multipart hash"
        );
    }
    let (key, sealed) = sealer.file("contract/up-reput.md", &suite_bytes(9));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    put_part(remote, &upload, 1, &parts[0]);
    put_part(remote, &upload, 1, &parts[0]);
    for (index, part) in parts.iter().enumerate().skip(1) {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    complete_upload(remote, &upload);
    let (key, sealed) = sealer.file("contract/up-retry.md", &suite_bytes(11));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    let wrong: [u8; 32] = Sha256::digest(b"wrong bytes").into();
    for n in [0, parts.len() as u32 + 1] {
        assert!(
            matches!(
                remote.exec(&RemoteOp::UploadPart {
                    epoch: None,
                    upload: upload.clone(),
                    n,
                    body: crate::remote::Body::inline(vec![1]),
                    hash: wrong,
                }),
                Err(Fault::NoResend { status: 400, .. })
            ),
            "part {n} of {} is a 400",
            parts.len()
        );
    }
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: None,
                upload: upload.clone(),
                n: 1,
                body: crate::remote::Body::inline(parts[0].clone()),
                hash: wrong,
            }),
            Err(Fault::HashMismatch)
        ),
        "a wrong part hash mismatches"
    );
    for (index, part) in parts.iter().enumerate() {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    complete_upload(remote, &upload);
    let (key, sealed) = sealer.file("contract/up-clash.md", &suite_bytes(13));
    put_version(remote, &key, Cond::IfNoneMatchAny, sealed);
    let (_, sealed) = sealer.file("contract/up-clash.md", &suite_bytes(15));
    let bytes = sealed.bytes().to_vec();
    let slices = suite_slices(&bytes);
    match remote.exec(&RemoteOp::UploadCreate {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        size: bytes.len() as u64,
        parts: slices.len() as u32,
        hash: suite_multipart_hash(&slices),
    }) {
        Ok(Reply::Precondition { current }) => {
            assert_eq!(
                current != Current::Unknown,
                keyed_412,
                "a create 412 carries the row iff the dialect says"
            );
        }
        other => panic!("a clashing create 412s, not {}", describe(&other)),
    }
    let (key, sealed) = sealer.file("contract/up-raced.md", &suite_bytes(17));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    for (index, part) in parts.iter().enumerate() {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    let (_, winner) = sealer.file("contract/up-raced.md", &suite_bytes(19));
    put_version(remote, &key, Cond::IfNoneMatchAny, winner);
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: None,
                upload: upload.clone(),
            }),
            Ok(Reply::Precondition { .. })
        ),
        "a raced complete 412s"
    );
    let (key, sealed) = sealer.file("contract/up-doomed.md", &suite_bytes(21));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    put_part(remote, &upload, 1, &parts[0]);
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadAbort {
                upload: upload.clone(),
            }),
            Ok(Reply::Aborted)
        ),
        "the abort lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: None,
                upload: upload.clone(),
                n: 2,
                body: crate::remote::Body::inline(parts[1].clone()),
                hash: Sha256::digest(&parts[1]).into(),
            }),
            Err(Fault::UploadExpired)
        ),
        "a part after the abort expires"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: None,
                upload: upload.clone(),
            }),
            Err(Fault::UploadExpired)
        ),
        "a complete after the abort expires"
    );
    let (key, sealed) = sealer.file("contract/up-again.md", &suite_bytes(27));
    let bytes = sealed.bytes().to_vec();
    let (older, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    put_part(remote, &older, 1, &parts[0]);
    let (upload, _) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: None,
                upload: older,
                n: 2,
                body: crate::remote::Body::inline(parts[1].clone()),
                hash: {
                    use sha2::{Digest, Sha256};
                    Sha256::digest(&parts[1]).into()
                },
            }),
            Err(Fault::UploadExpired)
        ),
        "the older same-key upload aborts"
    );
    for (index, part) in parts.iter().enumerate() {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    complete_upload(remote, &upload);
    let (key, sealed) = sealer.file("contract/up-twice.md", &suite_bytes(23));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    for (index, part) in parts.iter().enumerate() {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    complete_upload(remote, &upload);
    match remote.exec(&RemoteOp::UploadComplete {
        epoch: None,
        upload: upload.clone(),
    }) {
        Ok(Reply::Precondition { current }) => {
            assert_eq!(
                current != Current::Unknown,
                keyed_412,
                "a repeated complete 412s with the row iff the dialect says"
            );
        }
        other => panic!("a repeated complete 412s, not {}", describe(&other)),
    }
    for out in [
        remote.exec(&RemoteOp::UploadPart {
            epoch: None,
            upload: "up-no-such".to_owned(),
            n: 1,
            body: crate::remote::Body::inline(vec![1]),
            hash: wrong,
        }),
        remote.exec(&RemoteOp::UploadComplete {
            epoch: None,
            upload: "up-no-such".to_owned(),
        }),
        remote.exec(&RemoteOp::UploadAbort {
            upload: "up-no-such".to_owned(),
        }),
    ] {
        assert!(
            matches!(out, Err(Fault::UploadExpired)),
            "an unknown upload expires"
        );
    }
}

fn ranges_multipart(remote: &mut dyn RemoteExec, sealer: &Sealer) {
    let (key, sealed) = sealer.file("contract/up-ranged.md", &suite_bytes(25));
    let bytes = sealed.bytes().to_vec();
    let (upload, parts) = create_upload(remote, &key, Cond::IfNoneMatchAny, &bytes);
    for (index, part) in parts.iter().enumerate() {
        put_part(remote, &upload, index as u32 + 1, part);
    }
    let version = complete_upload(remote, &upload);
    let size = bytes.len() as u64;
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    let hash = suite_multipart_hash(&refs);
    match remote.exec(&RemoteOp::GetRange {
        key: key.clone(),
        start: 0,
        end: 99,
    }) {
        Ok(Reply::Range {
            version: got,
            total,
            parts: got_parts,
            hash: got_hash,
            body,
        }) => {
            assert!(got == version, "the range serves the version");
            assert_eq!(total, size, "the range serves the total");
            assert_eq!(
                got_parts,
                parts.len() as u32,
                "the range serves the part count"
            );
            assert_eq!(got_hash, hash, "the range serves the whole hash");
            assert_eq!(body.bytes(), &bytes[0..100], "the range serves its span");
        }
        other => panic!("the first span reads, not {}", describe(&other)),
    }
    match remote.exec(&RemoteOp::GetRange {
        key: key.clone(),
        start: 0,
        end: size + 1_000,
    }) {
        Ok(Reply::Range { body, .. }) => {
            assert_eq!(
                body.bytes(),
                bytes.as_slice(),
                "the end past the size clips to it"
            );
        }
        other => panic!("a clipped range reads, not {}", describe(&other)),
    }
    for start in [size, size + 1] {
        assert!(
            matches!(
                remote.exec(&RemoteOp::GetRange {
                    key: key.clone(),
                    start,
                    end: start,
                }),
                Err(Fault::NoResend { status: 416, .. })
            ),
            "a start at or past the size is a 416"
        );
    }
}

#[cfg(test)]
mod tests;
