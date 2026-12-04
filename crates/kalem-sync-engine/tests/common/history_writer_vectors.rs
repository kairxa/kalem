use kalem_sync_engine::{
    crypto::{
        envelope::{Context, open},
        ids::{bid, encode_id, iid, oid},
    },
    hist::{
        ArchiveMarker, ArchiveRow, Coverage, HistoryCut, HistoryKey, HistoryPublication,
        HistoryServiceLimits, HistoryWrite, Manifest, Omission, PreflightStop, PreparedHistory,
        PreparedManifest, prepare_history,
    },
    model::{B3, DeviceId, Ident, Key, Stamp},
    sim::oracle::history::{Checkpoint, decode},
    vault::VaultKeys,
};
use serde_json::{Value, json};

use super::{BLOB, file, key_at, vault};

const TRIAL: HistoryServiceLimits = HistoryServiceLimits {
    trial: true,
    single_put_max: 64 * 1024 * 1024,
};

fn vectors() -> Value {
    file(
        "history-writer",
        include_str!("../vectors/history-writer.json"),
    )
}

fn baseline_cut() -> HistoryCut {
    let stamp = |counter| Stamp {
        counter,
        device: DeviceId::parse("abcdefgh").unwrap(),
    };
    HistoryCut {
        archive: Default::default(),
        witnesses: [([1; 16], stamp(7)), ([2; 16], stamp(8))].into(),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: Default::default(),
            unknown: Default::default(),
        },
    }
}

fn intent<'a>(key: HistoryKey, cut: &'a HistoryCut) -> HistoryWrite<'a> {
    HistoryWrite {
        key,
        time: 1792678440000,
        reason: "snapshot",
        title: Some("Version"),
        parent: None,
        previous: None,
        confirmed: 0,
        publication: HistoryPublication::Continuous,
        floors: &cut.witnesses,
        history_only_blob_sizes: &[],
        pub_id: None,
    }
}

fn max_marker() -> ArchiveMarker {
    ArchiveMarker {
        digest: B3::from_bytes([0xcd; 32]),
        proved_at: 9_007_199_254_740_991,
    }
}

fn inspect(keys: &VaultKeys, prepared: &PreparedManifest, base: Option<&Checkpoint>) -> Checkpoint {
    let wire = prepared.seal(keys).unwrap();
    let marked = prepared
        .seal_with_marker(keys, Some(&max_marker()))
        .unwrap();
    let context = Context::new("hist", BLOB, &prepared.meta().key.wire_key());
    let opened = open(wire.bytes(), keys.content.expose(), &context).unwrap();
    assert_eq!(opened.payload.as_slice(), prepared.payload());
    assert!(wire.bytes().len() <= prepared.size().sealed);
    assert_eq!(marked.bytes().len(), prepared.size().sealed);
    let production = Manifest::open(keys, &prepared.meta().key, wire.bytes()).unwrap();
    assert_eq!(
        production.payload().canonical_json().len(),
        prepared.size().inflated
    );
    decode(wire.bytes(), keys.content.expose(), &context)
        .unwrap()
        .writer_checkpoint(base)
        .unwrap()
}

fn inspect_equivalent(
    keys: &VaultKeys,
    prepared: &PreparedHistory,
    base: Option<&Checkpoint>,
) -> Checkpoint {
    let candidate = inspect(keys, prepared.candidate(), base);
    assert_eq!(candidate, inspect(keys, prepared.equivalent_full(), None));
    candidate
}

#[test]
fn history_writer_vectors_full_and_confirmation_cadence() {
    let keys = vault(BLOB);
    let cut = baseline_cut();
    let mut previous: Option<PreparedHistory> = None;
    let mut oracle: Option<Checkpoint> = None;
    for case in vectors()["cadence"].as_array().unwrap() {
        let mut write = intent(key_at(case["counter"].as_u64().unwrap()), &cut);
        write.previous = previous.as_ref().map(PreparedHistory::cut);
        write.parent = write.previous.map(|base| &base.meta().key);
        write.confirmed = case["confirmed"].as_u64().unwrap();
        let prepared = prepare_history(&keys, &write, &cut, &TRIAL).unwrap();
        let candidate = inspect_equivalent(&keys, &prepared, oracle.as_ref());
        assert_eq!(
            candidate.identity["parent"], case["parent"],
            "{}",
            case["id"]
        );
        assert_eq!(
            prepared.candidate().meta().full,
            case["full"],
            "{}",
            case["id"]
        );
        assert_eq!(candidate.identity["time"], 1792678440000_u64);
        assert_eq!(candidate.identity["reason"], "snapshot");
        assert_eq!(candidate.identity["title"], "Version");
        assert!(candidate.archive.is_empty());
        assert_eq!(
            candidate.witnesses,
            [
                (encode_id(&[1; 16]), (7, "abcdefgh".into())),
                (encode_id(&[2; 16]), (8, "abcdefgh".into())),
            ]
            .into()
        );
        previous = Some(prepared);
        oracle = Some(candidate);
    }
}

fn archive_row(keys: &VaultKeys, path: &str, text: &str, ident: Option<&str>) -> ArchiveRow {
    let blob = bid(&keys.blob, text.as_bytes());
    let live_id = ident.map_or_else(|| oid(&keys.name, path), |id| iid(&keys.ident, id));
    ArchiveRow {
        blob: Key::parse(&format!("b/{blob}")).unwrap(),
        size: text.len() as u64,
        live_key: Key::parse(&format!("f/{live_id}")),
        ident: ident.map(|id| Ident::parse(id).unwrap()),
    }
}

#[test]
fn history_writer_vectors_churn_large_removals_and_omission_overflow() {
    let keys = vault(BLOB);
    let source = vectors();
    let vector = &source["churn"];
    let old_path = vector["oldPath"].as_str().unwrap();
    let new_path = vector["newPath"].as_str().unwrap();
    let old_text = vector["oldBytes"].as_str().unwrap();
    let new_text = vector["newBytes"].as_str().unwrap();
    let ident = vector["ident"].as_str().unwrap();
    let unknown = vector["unknownScope"].as_str().unwrap();
    let bulk_rows = vector["bulkRows"].as_u64().unwrap();
    let omissions = vector["knownOmissions"].as_u64().unwrap();
    let mut cut = baseline_cut();
    cut.archive.insert(
        old_path.into(),
        archive_row(&keys, old_path, old_text, Some(ident)),
    );
    for n in 0..bulk_rows {
        let path = format!("bulk-{n:04}.md");
        cut.archive
            .insert(path.clone(), archive_row(&keys, &path, old_text, None));
    }
    let before = prepare_history(&keys, &intent(key_at(1), &cut), &cut, &TRIAL).unwrap();
    let before_oracle = inspect(&keys, before.candidate(), None);
    assert_eq!(before_oracle.archive.len() as u64, bulk_rows + 1);
    assert_eq!(
        before_oracle.archive[old_path][0],
        bid(&keys.blob, old_text.as_bytes())
    );

    cut.archive.clear();
    cut.archive.insert(
        new_path.into(),
        archive_row(&keys, new_path, new_text, Some(ident)),
    );
    cut.coverage.unknown.insert(unknown.into());
    cut.coverage
        .omitted
        .extend((0..omissions).map(|n| (format!("{unknown}/old-{n:03}.md"), Omission::TooLarge)));
    cut.witnesses.get_mut(&[1; 16]).unwrap().counter += 1;
    let mut next = intent(key_at(3), &cut);
    next.confirmed = 1;
    next.previous = Some(before.cut());
    next.parent = Some(&before.cut().meta().key);
    let after = prepare_history(&keys, &next, &cut, &TRIAL).unwrap();
    let actual = inspect_equivalent(&keys, &after, Some(&before_oracle));
    let candidate = after.candidate();
    assert!(!candidate.meta().full);
    let wire = candidate.seal(&keys).unwrap();
    let delta = Manifest::open(&keys, &next.key, wire.bytes()).unwrap();
    assert_eq!(delta.payload().removed.len() as u64, bulk_rows + 1);
    assert_eq!(delta.payload().observations.len(), 1);
    assert_eq!(actual.identity["parent"], 1);
    assert_eq!(actual.archive.len(), 1);
    assert_eq!(
        actual.archive[new_path],
        json!([
            bid(&keys.blob, new_text.as_bytes()),
            new_text.len(),
            iid(&keys.ident, ident),
            ident
        ])
    );
    let unpublished = vector["unpublishedBytes"].as_str().unwrap();
    assert!(!actual.archive_available(&[bid(&keys.blob, unpublished.as_bytes()).as_str()].into()));
    assert_eq!(actual.coverage["unknown"], json!([unknown]));
    let covered = actual.coverage["omitted"].as_object().unwrap();
    assert_eq!(covered.len() as u64, omissions);
    assert!(covered.values().all(|reason| reason == "too_large"));
    assert_eq!(
        actual.witnesses[&encode_id(&[1; 16])],
        (8, "abcdefgh".into())
    );
    assert_eq!(
        actual.witnesses[&encode_id(&[2; 16])],
        (8, "abcdefgh".into())
    );

    let small = HistoryServiceLimits {
        single_put_max: vector["smallSinglePut"].as_u64().unwrap(),
        ..TRIAL
    };
    let fallback = prepare_history(&keys, &next, &cut, &small).unwrap();
    assert!(fallback.candidate().meta().full);
    let fallback_oracle = inspect(&keys, fallback.candidate(), None);
    assert_eq!(fallback_oracle.archive, actual.archive);
    assert_eq!(fallback_oracle.witnesses, actual.witnesses);
    assert_eq!(fallback_oracle.coverage, actual.coverage);
}

#[test]
fn history_writer_vectors_exact_sealed_ceiling_and_one_over() {
    let keys = vault(BLOB);
    let cut = baseline_cut();
    let mut write = intent(key_at(1), &cut);
    write.title = Some("x");
    let source = vectors();
    let vector = &source["sealedBoundary"];
    let limits = HistoryServiceLimits {
        single_put_max: vector["singlePutMax"].as_u64().unwrap(),
        ..TRIAL
    };
    let accepted = vector["acceptedBytes"].as_u64().unwrap() as usize;
    let rejected = vector["rejectedBytes"].as_u64().unwrap() as usize;
    let marker = max_marker();
    let short = prepare_history(&keys, &write, &cut, &TRIAL).unwrap();
    let short_reserved = short.candidate().size().sealed;
    let title = "x".repeat(1 + accepted - short_reserved - 16);
    write.title = Some(&title);
    let exact = prepare_history(&keys, &write, &cut, &limits).unwrap();
    assert_eq!(exact.candidate().size().sealed, accepted);
    assert_eq!(
        exact
            .candidate()
            .seal_with_marker(&keys, Some(&marker))
            .unwrap()
            .bytes()
            .len(),
        accepted
    );
    let longer = format!("{title}x");
    write.title = Some(&longer);
    let larger = prepare_history(&keys, &write, &cut, &TRIAL).unwrap();
    assert_eq!(
        larger
            .candidate()
            .seal_with_marker(&keys, Some(&marker))
            .unwrap()
            .bytes()
            .len(),
        rejected
    );
    assert_eq!(
        prepare_history(&keys, &write, &cut, &limits).err(),
        Some(PreflightStop::HoldFullSealed)
    );
}

#[test]
fn history_writer_vectors_pub_id_preserves_exact_boundary_and_oracle_decode() {
    let keys = vault(BLOB);
    let cut = baseline_cut();
    let mut write = intent(key_at(1), &cut);
    let pub_id = [0x9e; 16];
    write.pub_id = Some(pub_id);
    write.title = Some("x");
    let source = vectors();
    let vector = &source["sealedBoundary"];
    let limits = HistoryServiceLimits {
        single_put_max: vector["singlePutMax"].as_u64().unwrap(),
        ..TRIAL
    };
    let accepted = vector["acceptedBytes"].as_u64().unwrap() as usize;
    let marker = max_marker();
    let short = prepare_history(&keys, &write, &cut, &TRIAL).unwrap();
    let short_reserved = short.candidate().size().sealed;
    let title = "x".repeat(1 + accepted - short_reserved - 16);
    write.title = Some(&title);
    let exact = prepare_history(&keys, &write, &cut, &limits).unwrap();
    assert_eq!(exact.candidate().size().sealed, accepted);
    let sealed = exact
        .candidate()
        .seal_with_marker(&keys, Some(&marker))
        .unwrap();
    assert_eq!(sealed.bytes().len(), accepted);
    let context = Context::new("hist", BLOB, &exact.candidate().meta().key.wire_key());
    let decoded = decode(sealed.bytes(), keys.content.expose(), &context).unwrap();
    assert_eq!(decoded.pub_id(), Some(pub_id));
    let opened = Manifest::open(&keys, &exact.candidate().meta().key, sealed.bytes()).unwrap();
    assert_eq!(opened.meta().pub_id, Some(pub_id));
}
