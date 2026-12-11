use kalem_sync_engine::crypto::multipart::{multipart_hash, part_hash};
use kalem_sync_engine::hosted::objects::PART_SIZE;
use kalem_sync_engine::remote::{Cond, Current, Fault, Prefix, RemoteExec, RemoteOp, Reply};

use super::{Fx, sealed_file};

fn two_part_object(fx: &Fx, path: &str) -> (kalem_sync_engine::model::Key, Vec<u8>, Vec<Vec<u8>>) {
    let content = vec![0x51u8; PART_SIZE as usize + 1];
    let (key, sealed) = sealed_file(&fx.keys, path, &content);
    let bytes = sealed.bytes().to_vec();
    assert!(
        bytes.len() > PART_SIZE as usize,
        "the sealed body overshoots one part"
    );
    let slices = vec![
        bytes[..PART_SIZE as usize].to_vec(),
        bytes[PART_SIZE as usize..].to_vec(),
    ];
    (key, bytes, slices)
}

fn create_hash(slices: &[Vec<u8>]) -> [u8; 32] {
    let digests: Vec<[u8; 32]> = slices.iter().map(|part| part_hash(part)).collect();
    multipart_hash(&digests).expect("two parts hash")
}

#[test]
fn hosted_upload_full_round_trip() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 200_000_000 } },
    })) else {
        return;
    };
    let (key, bytes, slices) = two_part_object(&fx, "up/round.md");
    let mut remote = fx.bind();
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, part_size } => {
            assert_eq!(part_size, PART_SIZE, "the part size crosses raw");
            upload
        }
        _ => panic!("a create parses"),
    };
    for (index, part) in slices.iter().enumerate() {
        let n = index as u32 + 1;
        match remote
            .exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n,
                body: kalem_sync_engine::remote::Body::inline(part.clone()),
                hash: part_hash(part),
            })
            .expect("the part lands")
        {
            Reply::PartStored { n: ack } => assert_eq!(ack, n, "the ack names the part sent"),
            _ => panic!("a part ack parses"),
        }
    }
    let version = match remote
        .exec(&RemoteOp::UploadComplete {
            epoch: Some(fx.epoch.clone()),
            upload,
        })
        .expect("the complete lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a complete parses as a PUT"),
    };
    match remote
        .exec(&RemoteOp::Get { key: key.clone() })
        .expect("the GET lands")
    {
        Reply::Object {
            version: got,
            parts,
            body,
        } => {
            assert!(got == version, "the GET serves the stored version");
            assert_eq!(parts, 2, "the GET serves the part count");
            assert_eq!(
                body.bytes(),
                bytes.as_slice(),
                "the GET serves the whole bytes"
            );
        }
        _ => panic!("an object parses"),
    }
    let (key2, bytes2, slices2) = two_part_object(&fx, "up/reput.md");
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key2.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes2.len() as u64,
            parts: 2,
            hash: create_hash(&slices2),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    for (n, part) in [(1, &slices2[0]), (1, &slices2[0]), (2, &slices2[1])] {
        assert!(
            matches!(
                remote.exec(&RemoteOp::UploadPart {
                    epoch: Some(fx.epoch.clone()),
                    upload: upload.clone(),
                    n,
                    body: kalem_sync_engine::remote::Body::inline(part.clone()),
                    hash: part_hash(part),
                }),
                Ok(Reply::PartStored { .. })
            ),
            "the re-PUT lands"
        );
    }
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Ok(Reply::Stored { .. })
        ),
        "the complete verifies over the re-PUT"
    );
}

#[test]
fn hosted_upload_part_size_and_hash() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 200_000_000 } },
    })) else {
        return;
    };
    let (key, bytes, slices) = two_part_object(&fx, "up/parts.md");
    let mut remote = fx.bind();
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    let short = slices[0][..100].to_vec();
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(short.clone()),
                hash: part_hash(&short),
            }),
            Err(Fault::NoResend { status: 400, .. })
        ),
        "a short part is invalid"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(slices[0].clone()),
                hash: [0xabu8; 32],
            }),
            Err(Fault::HashMismatch)
        ),
        "a wrong part hash mismatches"
    );
    for (index, part) in slices.iter().enumerate() {
        let n = index as u32 + 1;
        assert!(
            matches!(
                remote.exec(&RemoteOp::UploadPart {
                    epoch: Some(fx.epoch.clone()),
                    upload: upload.clone(),
                    n,
                    body: kalem_sync_engine::remote::Body::inline(part.clone()),
                    hash: part_hash(part),
                }),
                Ok(Reply::PartStored { .. })
            ),
            "the retry lands"
        );
    }
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Ok(Reply::Stored { .. })
        ),
        "the upload completes over the retries"
    );
}

#[test]
fn hosted_upload_complete_changed_cond() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 200_000_000 } },
    })) else {
        return;
    };
    let (key, bytes, slices) = two_part_object(&fx, "up/raced.md");
    let mut remote = fx.bind();
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    for (index, part) in slices.iter().enumerate() {
        let n = index as u32 + 1;
        assert!(
            matches!(
                remote.exec(&RemoteOp::UploadPart {
                    epoch: Some(fx.epoch.clone()),
                    upload: upload.clone(),
                    n,
                    body: kalem_sync_engine::remote::Body::inline(part.clone()),
                    hash: part_hash(part),
                }),
                Ok(Reply::PartStored { .. })
            ),
            "the part lands"
        );
    }
    let (_, winner) = sealed_file(&fx.keys, "up/raced.md", b"winner");
    let won = match remote
        .exec(&RemoteOp::Put {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: winner,
        })
        .expect("the winner lands")
    {
        Reply::Stored {
            version: Some(version),
            ..
        } => version,
        _ => panic!("a store parses"),
    };
    match remote
        .exec(&RemoteOp::UploadComplete {
            epoch: Some(fx.epoch.clone()),
            upload,
        })
        .expect("a 412 is an answer")
    {
        Reply::Precondition { current } => match current {
            Current::Known(Some(row)) => {
                assert!(row.version == won, "the 412 carries the winner");
            }
            _ => panic!("a hosted 412 carries the row"),
        },
        _ => panic!("a raced complete 412s"),
    }
    let (key, bytes, slices) = two_part_object(&fx, "up/repeat.md");
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    for (index, part) in slices.iter().enumerate() {
        let n = index as u32 + 1;
        assert!(
            matches!(
                remote.exec(&RemoteOp::UploadPart {
                    epoch: Some(fx.epoch.clone()),
                    upload: upload.clone(),
                    n,
                    body: kalem_sync_engine::remote::Body::inline(part.clone()),
                    hash: part_hash(part),
                }),
                Ok(Reply::PartStored { .. })
            ),
            "the part lands"
        );
    }
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone()
            }),
            Ok(Reply::Stored { .. })
        ),
        "the first complete lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Ok(Reply::Precondition { .. })
        ),
        "the repeated complete 412s"
    );
}

#[test]
fn hosted_upload_abort() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 200_000_000 } },
    })) else {
        return;
    };
    let (key, bytes, slices) = two_part_object(&fx, "up/doomed.md");
    let mut remote = fx.bind();
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(slices[0].clone()),
                hash: part_hash(&slices[0]),
            }),
            Ok(Reply::PartStored { .. })
        ),
        "the part lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadAbort {
                upload: upload.clone()
            }),
            Ok(Reply::Aborted)
        ),
        "the abort lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 2,
                body: kalem_sync_engine::remote::Body::inline(slices[1].clone()),
                hash: part_hash(&slices[1]),
            }),
            Err(Fault::UploadExpired)
        ),
        "a part after the abort expires"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Err(Fault::UploadExpired)
        ),
        "a complete after the abort expires"
    );
}

#[test]
fn hosted_upload_expiry_recreates_once() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 200_000_000 } },
    })) else {
        return;
    };
    let (key, bytes, slices) = two_part_object(&fx, "up/stale.md");
    let mut remote = fx.bind();
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    fx.fake.advance(25 * 60 * 60 * 1000);
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(slices[0].clone()),
                hash: part_hash(&slices[0]),
            }),
            Err(Fault::UploadExpired)
        ),
        "a part past 24 h expires"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Err(Fault::UploadExpired)
        ),
        "a complete past 24 h expires"
    );
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the re-create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    for (index, part) in slices.iter().enumerate() {
        let n = index as u32 + 1;
        assert!(
            matches!(
                remote.exec(&RemoteOp::UploadPart {
                    epoch: Some(fx.epoch.clone()),
                    upload: upload.clone(),
                    n,
                    body: kalem_sync_engine::remote::Body::inline(part.clone()),
                    hash: part_hash(part),
                }),
                Ok(Reply::PartStored { .. })
            ),
            "the part lands"
        );
    }
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Ok(Reply::Stored { .. })
        ),
        "the re-created upload completes"
    );
    match remote
        .exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: None,
        })
        .expect("the listing lands")
    {
        Reply::Listed { items, .. } => {
            let row = items
                .iter()
                .find(|row| row.key == key)
                .expect("the upload lists");
            assert_eq!(row.parts, 2, "the listing shows the part count");
        }
        _ => panic!("a listing parses"),
    }
}

#[test]
fn hosted_upload_refused_part_voids_slot() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "limits": { "trial": { "fileMax": 200_000_000 } },
    })) else {
        return;
    };
    let (key, bytes, slices) = two_part_object(&fx, "up/void.md");
    let mut remote = fx.bind();
    let upload = match remote
        .exec(&RemoteOp::UploadCreate {
            epoch: Some(fx.epoch.clone()),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts: 2,
            hash: create_hash(&slices),
        })
        .expect("the create lands")
    {
        Reply::UploadCreated { upload, .. } => upload,
        _ => panic!("a create parses"),
    };
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(slices[0].clone()),
                hash: part_hash(&slices[0]),
            }),
            Ok(Reply::PartStored { .. })
        ),
        "the first part lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(slices[0].clone()),
                hash: [0xabu8; 32],
            }),
            Err(Fault::HashMismatch)
        ),
        "the refused re-send mismatches"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 2,
                body: kalem_sync_engine::remote::Body::inline(slices[1].clone()),
                hash: part_hash(&slices[1]),
            }),
            Ok(Reply::PartStored { .. })
        ),
        "the second part lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone()
            }),
            Err(Fault::NoResend { status: 400, .. })
        ),
        "the complete 400s on the voided slot"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadPart {
                epoch: Some(fx.epoch.clone()),
                upload: upload.clone(),
                n: 1,
                body: kalem_sync_engine::remote::Body::inline(slices[0].clone()),
                hash: part_hash(&slices[0]),
            }),
            Ok(Reply::PartStored { .. })
        ),
        "the re-sent part lands"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::UploadComplete {
                epoch: Some(fx.epoch.clone()),
                upload
            }),
            Ok(Reply::Stored { .. })
        ),
        "the complete verifies over the re-sent part"
    );
    match remote.exec(&RemoteOp::Get { key }).expect("the GET lands") {
        Reply::Object { body, parts, .. } => {
            assert_eq!(parts, 2, "the GET serves the part count");
            assert_eq!(
                body.bytes(),
                bytes.as_slice(),
                "the GET serves the whole bytes"
            );
        }
        _ => panic!("an object parses"),
    }
}
