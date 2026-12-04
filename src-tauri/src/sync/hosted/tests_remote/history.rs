use super::*;
use kalem_sync_engine::hist::HistoryKey;
use kalem_sync_engine::hosted::HistoryReserveResource;
use std::cell::RefCell;
use std::rc::Rc;

fn key(counter: u64) -> HistoryKey {
    HistoryKey::new(DeviceId::parse("abcdefgh").unwrap(), counter).unwrap()
}

fn append() -> RemoteOp {
    let (_, body) = sealed_file(&vault_keys(), "fixture.md", b"sealed fixture");
    RemoteOp::HistoryAppend {
        epoch: ProofEpoch::parse("exact-epoch"),
        key: key(2),
        tip: None,
        parent: None,
        body,
    }
}

#[test]
fn history_blob_class_is_only_on_a_create_only_blob_put() {
    let stub = Stub::start(|_| {
        Answer::json(412, r#"{"error":"precondition_failed","current":null}"#)
            .header("Kalem-Vault-Epoch", "exact-epoch")
    });
    let (mut remote, _) = bind_remote(&stub);
    let (file, body) = sealed_file(&vault_keys(), "fixture.md", b"sealed fixture");
    let blob = Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let epoch = ProofEpoch::parse("exact-epoch");
    let result = remote.exec_proven(&RemoteOp::HistoryBlobCreate {
        epoch: epoch.clone(),
        key: blob.clone(),
        body: body.clone(),
    });
    assert!(matches!(result.result, Ok(Reply::Precondition { .. })));
    let result = remote.exec_proven(&RemoteOp::HistoryBlobCreate {
        epoch: epoch.clone(),
        key: file,
        body: body.clone(),
    });
    assert_eq!(
        result.result.err(),
        Some(Fault::NoResend {
            status: 400,
            max: None
        })
    );
    remote.exec_proven(&RemoteOp::Put {
        epoch,
        key: blob.clone(),
        cond: Cond::IfNoneMatchAny,
        body,
    });
    let seen = stub.seen();
    assert_eq!(seen.len(), 2);
    for request in &seen {
        assert_eq!(request.method, "PUT");
        assert_eq!(
            request.path,
            format!("/v1/vaults/{VAULT}/o/{}", blob.as_str())
        );
        assert_eq!(request.header("if-none-match"), Some("*"));
        assert_eq!(request.header("if-match"), None);
        assert_eq!(request.header("kalem-vault-epoch"), Some("exact-epoch"));
    }
    assert_eq!(seen[0].header("kalem-write-class"), Some("history"));
    assert_eq!(seen[1].header("kalem-write-class"), None);
    assert_eq!(seen[1].header("kalem-history-tip"), None);
    assert_eq!(seen[1].header("kalem-history-parent"), None);
}

#[test]
fn history_append_sends_create_only_and_exact_wire_conditions() {
    let stub = Stub::start(|_| {
        Answer::json(412, r#"{"error":"precondition_failed","current":null}"#)
            .header("Kalem-Vault-Epoch", "exact-epoch")
    });
    let (mut remote, _) = bind_remote(&stub);
    let first = append();
    let result = remote.exec_proven(&first);
    assert!(matches!(result.result, Ok(Reply::Precondition { .. })));
    let RemoteOp::HistoryAppend {
        epoch,
        key: target,
        body,
        ..
    } = first
    else {
        unreachable!();
    };
    let prior = (key(1), Version::new("prior.7".to_owned()));
    let delta = RemoteOp::HistoryAppend {
        epoch: epoch.clone(),
        key: target.clone(),
        tip: Some(prior.clone()),
        parent: Some(prior.clone()),
        body: body.clone(),
    };
    remote.exec_proven(&delta);
    let full = RemoteOp::HistoryAppend {
        epoch,
        key: target.clone(),
        tip: Some(prior),
        parent: None,
        body: body.clone(),
    };
    remote.exec_proven(&full);
    let seen = stub.seen();
    assert_eq!(seen.len(), 3);
    for request in &seen {
        assert_eq!(request.method, "PUT");
        assert_eq!(
            request.path,
            format!("/v1/vaults/{VAULT}/o/{}", target.wire_key())
        );
        assert_eq!(request.header("if-none-match"), Some("*"));
        assert_eq!(request.header("if-match"), None);
        assert_eq!(request.header("kalem-vault-epoch"), Some("exact-epoch"));
        assert_eq!(request.header("kalem-write-class"), None);
        assert_eq!(
            request.header("kalem-hash"),
            Some(hex256(body.sha256()).as_str())
        );
        assert_eq!(request.body, body.bytes());
    }
    assert_eq!(seen[0].header("kalem-history-tip"), Some("*"));
    assert_eq!(seen[0].header("kalem-history-parent"), None);
    let prior = "h/abcdefgh/0000000000001 prior.7";
    assert_eq!(seen[1].header("kalem-history-tip"), Some(prior));
    assert_eq!(seen[1].header("kalem-history-parent"), Some(prior));
    assert_eq!(seen[2].header("kalem-history-tip"), Some(prior));
    assert_eq!(seen[2].header("kalem-history-parent"), None);
}

#[test]
fn history_append_rejects_a_descriptor_for_another_key() {
    let op = append();
    let RemoteOp::HistoryAppend { body, .. } = &op else {
        unreachable!();
    };
    let key = Key::parse_remote(&key(1).wire_key()).unwrap();
    let row = descriptor(&key, "wrong-key-version", body.bytes());
    let created = format!(r#"{{"object":{row}}}"#);
    let stale = format!(r#"{{"error":"precondition_failed","current":{row}}}"#);
    let stub = Stub::start(move |_| {
        Answer::json(201, &created).header("Kalem-Vault-Epoch", "exact-epoch")
    });
    let (mut remote, _) = bind_remote(&stub);
    assert_eq!(
        remote.exec_proven(&op).result.err(),
        Some(Fault::UnusableResponse)
    );
    let stub =
        Stub::start(move |_| Answer::json(412, &stale).header("Kalem-Vault-Epoch", "exact-epoch"));
    let (mut remote, _) = bind_remote(&stub);
    assert!(matches!(
        remote.exec_proven(&op).result,
        Ok(Reply::Precondition {
            current: Current::Unknown
        })
    ));
}

#[test]
fn history_append_without_epoch_stays_off_wire() {
    let stub = Stub::start(|_| panic!("an unfenced append must stay off wire"));
    let (mut remote, _) = bind_remote(&stub);
    let RemoteOp::HistoryAppend { key, body, .. } = append() else {
        unreachable!();
    };
    let op = RemoteOp::HistoryAppend {
        epoch: None,
        key,
        tip: None,
        parent: None,
        body,
    };
    assert_eq!(
        remote.exec_proven(&op).result.err(),
        Some(Fault::MissingWriteEpoch)
    );
    assert!(stub.seen().is_empty());
}

#[test]
fn history_append_preserves_typed_conflicts_and_the_reply_epoch() {
    for (code, fault) in [
        ("stale_tip", Fault::StaleTip),
        ("stale_parent", Fault::StaleParent),
    ] {
        let body = serde_json::json!({"error": code}).to_string();
        let stub = Stub::start(move |_| {
            Answer::json(409, &body).header("Kalem-Vault-Epoch", "reply-epoch")
        });
        let (mut remote, governor) = bind_remote(&stub);
        let op = append();
        let result = remote.exec_proven(&op);
        assert_eq!(result.result.as_ref().err(), Some(&fault));
        assert_eq!(
            result.epoch.as_ref().map(ProofEpoch::as_str),
            Some("reply-epoch")
        );
        let now = Millis::from_u64(NOW);
        let mut governor = governor.lock();
        governor.report_remote(now, &op, &result.result, &mut || 0);
        assert!(governor.admits(now, op.lane()));
    }
}

#[test]
fn history_conflicts_on_other_fenced_writes_keep_paced_refusals() {
    let (file, sealed) = sealed_file(&vault_keys(), "fixture.md", b"sealed fixture");
    let blob = Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let epoch = ProofEpoch::parse("exact-epoch");
    let upload = "test-upload".to_owned();
    let ops = [
        RemoteOp::Put {
            epoch: epoch.clone(),
            key: file,
            cond: Cond::IfNoneMatchAny,
            body: sealed.clone(),
        },
        RemoteOp::Put {
            epoch: epoch.clone(),
            key: blob.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed.clone(),
        },
        RemoteOp::HistoryBlobCreate {
            epoch: epoch.clone(),
            key: blob.clone(),
            body: sealed,
        },
        RemoteOp::UploadCreate {
            epoch: epoch.clone(),
            key: blob,
            cond: Cond::IfNoneMatchAny,
            size: PART_SIZE + 1,
            parts: 2,
            hash: [0; 32],
        },
        RemoteOp::UploadPart {
            epoch: epoch.clone(),
            upload: upload.clone(),
            n: 1,
            body: Body::inline(vec![1]),
            hash: part_hash(&[1]),
        },
        RemoteOp::UploadComplete { epoch, upload },
    ];
    let now = Millis::from_u64(NOW);
    for code in ["stale_tip", "stale_parent"] {
        let body = serde_json::json!({"error": code}).to_string();
        let stub = Stub::start(move |_| Answer::json(409, &body));
        for op in &ops {
            let (mut remote, governor) = bind_remote(&stub);
            let result = remote.exec_proven(op).result;
            assert_eq!(result.as_ref().err(), Some(&Fault::Refused(409)), "{code}");
            let mut governor = governor.lock();
            governor.report_remote(now, op, &result, &mut || 0);
            assert!(!governor.admits(now, op.lane()));
        }
    }
}

#[test]
fn history_reserve_honors_both_deadlines_without_holding_live_lanes() {
    let stub = Stub::start(|_| {
        Answer::json(
            429,
            r#"{"error":"history_reserve","resource":"writes","until":1005000}"#,
        )
        .header("Date", "Thu, 01 Jan 1970 00:16:40 GMT")
        .header("Retry-After", "9")
        .header("Kalem-Vault-Epoch", "exact-epoch")
    });
    let (mut remote, governor) = bind_remote(&stub);
    let op = append();
    let result = remote.exec_proven(&op);
    let now = Millis::from_u64(NOW);
    assert_eq!(
        result.result.as_ref().err(),
        Some(&Fault::HistoryReserve {
            resource: HistoryReserveResource::Writes,
            wait: Some(9_000),
        })
    );
    let mut governor = governor.lock();
    governor.report_remote(now, &op, &result.result, &mut || 0);
    for lane in [
        kalem_sync_engine::model::Lane::Reads,
        kalem_sync_engine::model::Lane::Writes,
    ] {
        assert!(governor.admits(now, lane));
        assert!(governor.wait_until(now, lane).is_none());
    }
    assert!(!governor.quota_holds());
}

fn logged(
    answer: impl Fn() -> Answer + Send + Sync + 'static,
    op: &RemoteOp,
) -> (Result<Reply, Fault>, Vec<String>) {
    let stub = Stub::start(move |_| answer());
    let (mut remote, _) = bind_remote(&stub);
    let lines: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = Rc::clone(&lines);
    let (out, log) = crate::sync::hosted::remote::with_history_log_into(
        op,
        true,
        || remote.exec_proven(op),
        Box::new(move |line| sink.borrow_mut().push(line.to_owned())),
    );
    log.expect("a History request is logged").end(&out.result);
    let lines = lines.borrow().clone();
    (out.result, lines)
}

#[test]
fn a8_c5_the_history_log_tells_what_the_engine_took() {
    let wire = key(2).wire_key();
    let exact = RemoteOp::Get {
        key: Key::parse_remote(&wire).unwrap(),
    };
    let (result, unproven) = logged(|| Answer::json(404, r#"{"error":"not_found"}"#), &exact);
    assert_eq!(result.err(), Some(Fault::UnusableResponse));
    let (result, cut) = logged(
        || {
            Answer::status(200)
                .header("Kalem-Vault-Epoch", "reply-epoch")
                .body(vec![7; 64])
                .truncate_after(6)
        },
        &exact,
    );
    assert_eq!(result.err(), Some(Fault::UnusableResponse));
    let (result, refused) = logged(
        || Answer::json(500, r#"{"error":"internal"}"#).header("Kalem-Vault-Epoch", "reply-epoch"),
        &exact,
    );
    assert_eq!(result.err(), Some(Fault::Refused(500)));
    for (lines, end) in [
        (&unproven, "finished status=404 fault=UnusableResponse in "),
        (
            &cut,
            "finished with the response incomplete (UnusableResponse) in ",
        ),
        (&refused, "finished status=500 fault=Refused(500) in "),
    ] {
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0], "history exact read started");
        assert!(
            lines[1].starts_with(&format!("history exact read {end}")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .all(|line| !line.contains(&wire) && !line.contains("no reply")),
            "{lines:?}"
        );
    }
}
