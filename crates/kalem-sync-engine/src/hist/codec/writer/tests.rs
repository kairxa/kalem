use std::collections::{BTreeMap, BTreeSet};

use zeroize::Zeroizing;

use super::*;
use crate::{
    crypto::{derive, ids::bid, secret::ProjectKey},
    engine::history_write::next_history_key,
    hist::{KNOWN_REASONS, Manifest, Omission},
    model::{DeviceId, Ident, IdentOf, Key},
    strict::INT_MAX,
};

const LIMITS: HistoryServiceLimits = HistoryServiceLimits {
    trial: true,
    single_put_max: 64 * 1024 * 1024,
};

fn vault(scope: &str) -> VaultKeys {
    let pk = ProjectKey::from_bytes(Zeroizing::new([21; 32]));
    VaultKeys {
        rpid: scope.to_owned(),
        content: derive::content_key(&pk),
        name: derive::name_key(&pk),
        ident: derive::ident_key(&pk),
        blob: derive::blob_key(&pk),
    }
}

fn cut() -> HistoryCut {
    HistoryCut {
        archive: BTreeMap::new(),
        witnesses: BTreeMap::new(),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: BTreeMap::new(),
            unknown: BTreeSet::new(),
        },
    }
}

fn write<'a>(
    counter: u64,
    previous: Option<&'a Materialized>,
    floors: &'a BTreeMap<[u8; 16], Stamp>,
) -> HistoryWrite<'a> {
    HistoryWrite {
        key: key(counter),
        time: 10,
        reason: "snapshot",
        title: Some("Draft"),
        parent: previous.map(|cut| &cut.meta().key),
        previous,
        confirmed: 0,
        publication: HistoryPublication::Continuous,
        floors,
        history_only_blob_sizes: &[],
        pub_id: None,
    }
}

fn key(counter: u64) -> HistoryKey {
    HistoryKey::new(DeviceId::parse("abcdefgh").unwrap(), counter).unwrap()
}

fn row(keys: &VaultKeys, path: &str, bytes: &[u8]) -> ArchiveRow {
    let ident = Ident::parse("scene01").unwrap();
    ArchiveRow {
        blob: Key::parse(&format!("b/{}", bid(&keys.blob, bytes))).unwrap(),
        size: bytes.len() as u64,
        live_key: Some(keys.key_of(path, &IdentOf::Id(ident.clone()))),
        ident: Some(ident),
    }
}

fn max_marker() -> ArchiveMarker {
    ArchiveMarker {
        digest: crate::model::B3::from_bytes([0xab; 32]),
        proved_at: INT_MAX,
    }
}

fn opened(keys: &VaultKeys, prepared: &PreparedManifest) -> Manifest {
    let sealed = prepared.seal(keys).unwrap();
    let marked = prepared
        .seal_with_marker(keys, Some(&max_marker()))
        .unwrap();
    assert!(sealed.bytes().len() <= prepared.size().sealed);
    assert_eq!(marked.bytes().len(), prepared.size().sealed);
    let opened = Manifest::open(keys, &prepared.meta().key, sealed.bytes()).unwrap();
    assert_eq!(
        opened.payload().canonical_json().len(),
        prepared.size().inflated
    );
    opened
}

#[test]
fn writer_seals_canonical_history_at_the_exact_vault_and_key() {
    let keys = vault("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let empty = cut();
    let mut first = write(1, None, &empty.witnesses);
    let publish = prepare_history(&keys, &first, &empty, &LIMITS).unwrap();
    let candidate = publish.candidate();
    assert!(candidate.meta().full);
    assert_eq!(candidate.meta().parent, None);
    let sealed = candidate.seal(&keys).unwrap();
    let retry = candidate.seal(&keys).unwrap();
    assert_ne!(sealed.bytes(), retry.bytes());
    assert!(opened(&keys, candidate).meta() == opened_retry(&keys, &first.key, &retry).meta());
    let other = vault("baaaaaaaaaaaaaaaaaaaaaaaaa");
    assert!(candidate.seal(&other).is_err());
    assert!(Manifest::open(&other, &first.key, sealed.bytes()).is_err());
    assert!(Manifest::open(&keys, &key(2), sealed.bytes()).is_err());

    for reason in KNOWN_REASONS {
        first.reason = reason;
        let another = prepare_history(&keys, &first, &empty, &LIMITS).unwrap();
        assert_eq!(opened(&keys, another.candidate()).meta().reason, reason);
        assert_ne!(another.candidate().meta().tx_id, candidate.meta().tx_id);
    }
    first.reason = "future_reason";
    assert!(prepare_history(&keys, &first, &empty, &LIMITS).is_err());
}

fn opened_retry(keys: &VaultKeys, key: &HistoryKey, sealed: &Sealed) -> Manifest {
    Manifest::open(keys, key, sealed.bytes()).unwrap()
}

#[test]
fn writer_delta_and_equivalent_full_have_one_logical_cut_and_complete_witnesses() {
    let keys = vault("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let mut current = cut();
    let old_path = "manuscript/old.md";
    let new_path = "manuscript/new.md";
    current
        .archive
        .insert(old_path.into(), row(&keys, old_path, b"old"));
    let device = key(1).device().clone();
    let witness = |counter| Stamp {
        counter,
        device: device.clone(),
    };
    current
        .witnesses
        .extend([([1; 16], witness(1)), ([2; 16], witness(INT_MAX - 892))]);
    let first = write(1, None, &current.witnesses);
    assert_eq!(
        next_history_key(&device, None, None, None).unwrap(),
        first.key
    );
    let before = prepare_history(&keys, &first, &current, &LIMITS).unwrap();

    current.archive.remove(old_path);
    current
        .archive
        .insert(new_path.into(), row(&keys, new_path, b"new"));
    current
        .coverage
        .omitted
        .insert(old_path.into(), Omission::TooLarge);
    current
        .witnesses
        .extend([([1; 16], witness(2)), ([3; 16], witness(3))]);
    let mut next = write(6, Some(before.cut()), &current.witnesses);
    next.confirmed = 1;
    let prepared = prepare_history(&keys, &next, &current, &LIMITS).unwrap();
    let delta = opened(&keys, prepared.candidate());
    assert!(!delta.meta().full);
    assert_eq!(delta.meta().parent, Some(1));
    assert_eq!(delta.payload().removed, BTreeSet::from([old_path.into()]));
    assert_eq!(
        delta
            .payload()
            .files
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [new_path]
    );
    assert_eq!(
        delta
            .payload()
            .observations
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [[1; 16], [3; 16]]
    );
    assert!(delta.payload().coverage == current.coverage);
    let delta_cut = delta.materialize(Some(before.cut())).unwrap();
    let full_cut = opened(&keys, prepared.equivalent_full())
        .materialize(None)
        .unwrap();
    assert!(delta_cut.head_evidence().matches(&full_cut));
    assert!(delta_cut.head_evidence().matches(prepared.cut()));
    assert!(full_cut.archive() == &current.archive);
    assert_eq!(full_cut.witnesses(), &current.witnesses);
    assert_eq!(full_cut.meta().tx_id, delta_cut.meta().tx_id);
    assert_eq!(full_cut.meta().parent, Some(1));
}

#[test]
fn writer_requires_current_floors_and_a_matching_delta_parent() {
    let keys = vault("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let device = key(1).device().clone();
    let floor = BTreeMap::from([([1; 16], Stamp { counter: 9, device })]);
    let mut current = cut();
    let first = write(1, None, &floor);
    assert_eq!(
        prepare_history(&keys, &first, &current, &LIMITS).err(),
        Some(PreflightStop::HoldWitnessCoverage)
    );
    current.witnesses.clone_from(&floor);
    let before = prepare_history(&keys, &first, &current, &LIMITS).unwrap();
    let mut next = write(9, Some(before.cut()), &floor);
    next.confirmed = 1;
    let other = vault("baaaaaaaaaaaaaaaaaaaaaaaaa");
    assert_eq!(
        prepare_history(&other, &next, &current, &LIMITS).err(),
        Some(PreflightStop::MissingBase)
    );
    next.previous = None;
    assert_eq!(
        prepare_history(&keys, &next, &current, &LIMITS).err(),
        Some(PreflightStop::MissingBase)
    );
    for publication in [
        HistoryPublication::AfterGap,
        HistoryPublication::TipRecovery,
        HistoryPublication::ParentRecovery,
    ] {
        next.publication = publication;
        let recovered = prepare_history(&keys, &next, &current, &LIMITS).unwrap();
        let full = opened(&keys, recovered.candidate());
        assert!(full.meta().full);
        assert_eq!(full.meta().parent, Some(1));
    }
    let empty = BTreeMap::new();
    next.floors = &empty;
    next.previous = Some(before.cut());
    current.witnesses.get_mut(&[1; 16]).unwrap().counter = 8;
    assert_eq!(
        prepare_history(&keys, &next, &current, &LIMITS).err(),
        Some(PreflightStop::HoldWitnessCoverage)
    );
}

#[test]
fn writer_omits_oversized_history_only_blobs_without_removing_witnesses() {
    use crate::{meta::BlobMeta, vault::seal_blob};

    let keys = vault("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let mut current = cut();
    let fits = vec![b'x'; 1024];
    let oversized = vec![b'y'; 1025];
    let live = vec![b'z'; 1025];
    let mut sizes = Vec::new();
    for (path, bytes, history_only) in [
        ("fits.md", &fits, true),
        ("too-large.md", &oversized, true),
        ("same-blob.md", &oversized, false),
        ("live-dependency.md", &live, false),
    ] {
        let entry = row(&keys, path, bytes);
        if history_only {
            let meta = BlobMeta {
                size: entry.size,
                deflate: false,
            };
            let sealed = seal_blob(&keys, &entry.blob, &meta, bytes).unwrap();
            sizes.push((entry.blob.clone(), sealed.bytes().len() as u64));
        }
        current.archive.insert(path.into(), entry);
    }
    let device = key(1).device().clone();
    current.witnesses.insert(
        [1; 16],
        Stamp {
            counter: 10,
            device,
        },
    );
    let initial = write(1, None, &current.witnesses);
    let before = prepare_history(&keys, &initial, &current, &LIMITS).unwrap();

    let cap = sizes[0].1;
    assert_eq!(sizes[1].1, cap + 1);
    let limits = HistoryServiceLimits {
        single_put_max: cap,
        ..LIMITS
    };
    let mut next = write(2, Some(before.cut()), &current.witnesses);
    next.confirmed = 1;
    next.history_only_blob_sizes = &sizes;
    let after = prepare_history(&keys, &next, &current, &limits).unwrap();
    let delta = opened(&keys, after.candidate());
    assert!(!delta.meta().full);
    assert_eq!(
        delta.payload().removed,
        ["same-blob.md".into(), "too-large.md".into()].into()
    );
    let projected = delta.materialize(Some(before.cut())).unwrap();
    assert!(after.cut().head_evidence().matches(&projected));
    assert!(
        after.cut().head_evidence().matches(
            &opened(&keys, after.equivalent_full())
                .materialize(None)
                .unwrap()
        )
    );
    assert_eq!(
        projected
            .archive()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["fits.md", "live-dependency.md"]
    );
    assert_eq!(projected.witnesses(), &current.witnesses);
    assert!(
        projected.coverage().omitted
            == BTreeMap::from([
                ("same-blob.md".into(), Omission::TooLarge),
                ("too-large.md".into(), Omission::TooLarge),
            ])
    );
}

#[test]
fn b6_b7_marker_overhead_fits_reserve_and_malformed_markers_read_leniently() {
    use crate::crypto::envelope::{self, Context};
    use crate::hist::{ARCHIVE_MARKER_META_MAX, ArchiveMarker};
    use crate::model::B3;

    let keys = vault("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let mut current = cut();
    current
        .archive
        .insert("notes/a.md".into(), row(&keys, "notes/a.md", b"hello"));
    let floors = BTreeMap::new();
    let first = write(1, None, &floors);
    let prepared = prepare_history(&keys, &first, &current, &LIMITS).unwrap();
    let max_marker = ArchiveMarker {
        digest: B3::from_bytes([0xff; 32]),
        proved_at: crate::strict::INT_MAX,
    };
    let unmarked = prepared.candidate().seal(&keys).unwrap();
    let marked = prepared
        .candidate()
        .seal_with_marker(&keys, Some(&max_marker))
        .unwrap();
    assert_eq!(
        marked.bytes().len() - unmarked.bytes().len(),
        ARCHIVE_MARKER_META_MAX
    );
    assert_eq!(marked.bytes().len(), prepared.candidate().size().sealed);

    let opened_marked = Manifest::open(&keys, &key(1), marked.bytes()).unwrap();
    assert_eq!(opened_marked.archive_marker(), Some(&max_marker));
    assert_eq!(
        Manifest::open(&keys, &key(1), unmarked.bytes())
            .unwrap()
            .archive_marker(),
        None
    );

    let ctx = Context::new("hist", &keys.rpid, &key(1).wire_key());
    let raw = envelope::open(unmarked.bytes(), keys.content.expose(), &ctx).unwrap();
    let base_meta = String::from_utf8(raw.meta.to_vec()).unwrap();
    let base_prefix = base_meta.strip_suffix('}').unwrap();
    let bad_suffixes = [
        r#","archive_digest":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}"#,
        r#","archive_proved_at":12345}"#,
        r#","archive_digest":"not-base64!","archive_proved_at":12345}"#,
        r#","archive_digest":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","archive_proved_at":-1}"#,
        r#","archive_digest":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","archive_proved_at":9007199254740992}"#,
    ];
    for suffix in bad_suffixes {
        let meta = format!("{base_prefix}{suffix}");
        let body =
            envelope::seal(keys.content.expose(), &ctx, meta.as_bytes(), &raw.payload).unwrap();
        let manifest = Manifest::open(&keys, &key(1), &body).unwrap();
        assert_eq!(
            manifest.archive_marker(),
            None,
            "malformed marker reads as absent: {suffix}"
        );
    }
}

#[test]
fn pub_id_roundtrips_fits_preflight_and_stays_outside_head_evidence() {
    use crate::crypto::envelope::{self, Context};
    use crate::hist::{ARCHIVE_MARKER_META_MAX, ArchiveMarker};
    use crate::model::B3;

    let keys = vault("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let mut current = cut();
    current
        .archive
        .insert("notes/a.md".into(), row(&keys, "notes/a.md", b"hello"));
    let floors = BTreeMap::new();
    let mut first = write(1, None, &floors);
    let pub_id = [0x5a; 16];
    first.pub_id = Some(pub_id);
    let prepared = prepare_history(&keys, &first, &current, &LIMITS).unwrap();
    let max_marker = ArchiveMarker {
        digest: B3::from_bytes([0xff; 32]),
        proved_at: crate::strict::INT_MAX,
    };
    let unmarked = prepared.candidate().seal(&keys).unwrap();
    let marked = prepared
        .candidate()
        .seal_with_marker(&keys, Some(&max_marker))
        .unwrap();
    assert_eq!(
        marked.bytes().len() - unmarked.bytes().len(),
        ARCHIVE_MARKER_META_MAX
    );
    assert_eq!(marked.bytes().len(), prepared.candidate().size().sealed);

    let opened_with = Manifest::open(&keys, &key(1), marked.bytes())
        .unwrap()
        .materialize(None)
        .unwrap();
    assert_eq!(opened_with.meta().pub_id, Some(pub_id));

    let mut stripped = opened_with.meta().clone();
    stripped.pub_id = None;
    let ctx = Context::new("hist", &keys.rpid, &key(1).wire_key());
    let raw = envelope::open(unmarked.bytes(), keys.content.expose(), &ctx).unwrap();
    let rewritten = envelope::seal(
        keys.content.expose(),
        &ctx,
        &stripped.canonical_json(),
        &raw.payload,
    )
    .unwrap();
    let opened_without = Manifest::open(&keys, &key(1), &rewritten)
        .unwrap()
        .materialize(None)
        .unwrap();
    assert_eq!(opened_without.meta().pub_id, None);
    assert!(opened_with.head_evidence().matches(&opened_without));

    let base_meta = String::from_utf8(stripped.canonical_json()).unwrap();
    let base_prefix = base_meta.strip_suffix('}').unwrap();
    for suffix in [
        r#","pub_id":123}"#,
        r#","pub_id":"not-base64!"}"#,
        r#","pub_id":"AAAA"}"#,
    ] {
        let meta = format!("{base_prefix}{suffix}");
        let body =
            envelope::seal(keys.content.expose(), &ctx, meta.as_bytes(), &raw.payload).unwrap();
        let manifest = Manifest::open(&keys, &key(1), &body).unwrap();
        assert_eq!(manifest.meta().pub_id, None, "lenient: {suffix}");
    }
}

#[test]
fn l6_archive_digest_ids_pins_framing_and_base32_sort_order() {
    use crate::crypto::ids::encode_id;
    use crate::hist::archive_digest_ids;

    let id_a = [0x00; 16];
    let id_b = [0xff; 16];
    let enc_a = encode_id(&id_a);
    let enc_b = encode_id(&id_b);
    assert!(enc_b < enc_a, "base32 order differs from raw byte order");
    let bids = BTreeSet::from([id_a, id_b]);
    let digest = archive_digest_ids("epoch-pin-1", &bids, |bid| {
        if bid == enc_a {
            Some(("v-a", [0x11; 32]))
        } else if bid == enc_b {
            Some(("v-b", [0x22; 32]))
        } else {
            None
        }
    })
    .unwrap();
    let mut h = blake3::Hasher::new_derive_key("kalem-sync History archive digest v1");
    for field in [
        b"epoch-pin-1".as_slice(),
        enc_b.as_bytes(),
        b"v-b".as_slice(),
    ] {
        h.update(&(field.len() as u64).to_be_bytes());
        h.update(field);
    }
    h.update(&[0x22; 32]);
    for field in [enc_a.as_bytes(), b"v-a".as_slice()] {
        h.update(&(field.len() as u64).to_be_bytes());
        h.update(field);
    }
    h.update(&[0x11; 32]);
    let expected = *h.finalize().as_bytes();
    assert_eq!(digest.as_bytes(), &expected);
    assert_eq!(
        digest.to_b64url(),
        "NCCRWoVpH9Nu-uUWOlzSAiHGF8kZeF4RBywv5aGu2U4"
    );
}
