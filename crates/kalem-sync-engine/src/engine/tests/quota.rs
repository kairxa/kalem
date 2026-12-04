use super::*;
use crate::model::Millis;

fn date(at: Millis) -> crate::model::WallMillis {
    crate::model::WallMillis::from_unix_ms(at.as_u64())
}

#[test]
fn large_pause_holds_big_uploads_only() {
    let mut h = capped_harness(400, 1_000_000);
    let a = h.add_device(true);
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let body: Vec<u8> = (0..2_200_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 256) as u8
        })
        .collect();
    h.write(a, "manuscript/big.md", body, Origin::Other);
    h.lock(a, "manuscript/big.md");
    let key = crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key");
    let op = RemoteOp::Get { key };
    h.gov.report_remote(
        h.at(),
        &op,
        &Err(crate::remote::Fault::Budget {
            scope: crate::hosted::BudgetScope::Large,
            wait: crate::remote::BudgetWait::For(60_000u64.saturating_sub(h.at().as_u64())),
        }),
        &mut || 20,
    );
    h.settle();
    assert_eq!(h.counts[a].uploads, 0, "the big upload waits");
    assert_eq!(h.counts[a].puts, 0, "its pointer waits too");
    h.advance(61_000);
    h.settle();
    assert_eq!(
        h.remote_files()
            .get("manuscript/big.md")
            .expect("the file")
            .len(),
        2_200_000,
        "the upload lands past the pause"
    );
    let blob = h
        .remote
        .write_log()
        .iter()
        .find(|entry| entry.key.as_str().starts_with("b/"))
        .expect("the blob commit")
        .bytes
        .len();
    assert!(
        blob as u64 > 2_097_152,
        "the premise holds: the seal tops 2 MiB, got {blob}"
    );
}

#[test]
fn near_cap_holds_growing_writes_by_class_first() {
    use crate::gov::Policy;
    use crate::hosted::account::account_from_text;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Kalem);
    h.write(a, "research/blob.bin", vec![7u8; 500], Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "all three files sync");
    let near = account_from_text(&E3_ACCOUNT.replace("\"bytes\":0", "\"bytes\":96000000"))
        .expect("the fixture parses");
    let now = h.at();
    h.gov.note_account(now, &near, Some(date(now)));
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(near));
    let grown = "x".repeat(2000);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &grown),
        Origin::Kalem,
    );
    h.write(a, "research/n.md", scene("s2scene2", &grown), Origin::Kalem);
    h.write(a, "research/blob.bin", vec![9u8; 2500], Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 4, "only class 0 goes near the cap");
    let key_a = h.key_of("manuscript/a.md", Some("s1scene1"));
    assert_eq!(h.put_keys[a].last(), Some(&key_a), "class 0 lands");
    let room = account_from_text(E3_ACCOUNT).expect("the fixture parses");
    let now = h.at();
    h.gov.note_account(now, &room, Some(date(now)));
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(room));
    h.settle();
    assert_eq!(h.counts[a].puts, 6, "the held writes land");
}

#[test]
fn quota_storage_hold_sends_only_shrinking_writes_and_tombstones() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene2", &"y".repeat(3000)),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/c.md",
        scene("s3scene3", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "all three files sync");
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &"x".repeat(2000)),
        Origin::Kalem,
    );
    h.remote.quota_next(1, QuotaKind::Storage);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 4, "the growing PUT takes the 507");
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 4, "the held write waits quietly");
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene2", "tiny"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 5, "the shrinking PUT goes");
    let key_b = h.key_of("manuscript/b.md", Some("s2scene2"));
    assert_eq!(h.put_keys[a].last(), Some(&key_b), "b lands");
    h.delete(a, "manuscript/c.md", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 7, "the tomb and the retry land");
    let key_c = h.key_of("manuscript/c.md", Some("s3scene3"));
    let key_a = h.key_of("manuscript/a.md", Some("s1scene1"));
    assert_eq!(
        h.put_keys[a][h.put_keys[a].len() - 2..].to_vec(),
        vec![key_c, key_a],
        "the tomb goes first, then the released retry"
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md"),
        Some(&scene("s1scene1", &"x".repeat(2000))),
        "the grown bytes land"
    );
}

#[test]
fn held_growing_write_resumes_on_account_or_retry() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    use crate::hosted::account::account_from_text;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let near = account_from_text(&E3_ACCOUNT.replace("\"bytes\":0", "\"bytes\":96000000"))
        .expect("the fixture parses");
    let now = h.at();
    h.gov.note_account(now, &near, Some(date(now)));
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(near));
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &"x".repeat(2000)),
        Origin::Kalem,
    );
    h.remote.quota_next(1, QuotaKind::Storage);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "the growing PUT takes the 507");
    h.hint(a, Hint::Retry);
    h.settle();
    assert_eq!(h.counts[a].puts, 4, "Retry resumes the write");
    h.write(
        a,
        "research/n.md",
        scene("s2scene2", &"x".repeat(2000)),
        Origin::Kalem,
    );
    h.remote.quota_next(1, QuotaKind::Storage);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 5, "class 1 takes its 507");
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 5, "then held again");
    let room = account_from_text(E3_ACCOUNT).expect("the fixture parses");
    let now = h.at();
    h.gov.note_account(now, &room, Some(date(now)));
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(room));
    h.settle();
    assert_eq!(h.counts[a].puts, 6, "the room releases class 1");
    let key_n = h.key_of("research/n.md", Some("s2scene2"));
    assert_eq!(h.put_keys[a].last(), Some(&key_n), "n lands");
}

#[test]
fn quota_objects_holds_creates_but_not_edits_or_tombstones() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/c.md",
        scene("s3scene3", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "both files sync");
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene2", "body"),
        Origin::Kalem,
    );
    h.remote.quota_next(1, QuotaKind::Objects);
    h.advance(11_000);
    h.settle();
    let key_a = h.key_of("manuscript/a.md", Some("s1scene1"));
    let key_b = h.key_of("manuscript/b.md", Some("s2scene2"));
    let sent = |keys: &[crate::model::Key], key: &crate::model::Key| {
        keys.iter().filter(|got| *got == key).count()
    };
    assert_eq!(sent(&h.put_keys[a], &key_b), 1, "the create takes the 507");
    h.advance(61_000);
    h.settle();
    assert_eq!(sent(&h.put_keys[a], &key_b), 1, "the create waits quietly");
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &"x".repeat(2000)),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(
        sent(&h.put_keys[a], &key_a),
        2,
        "the edit lands under the hold"
    );
    assert_eq!(sent(&h.put_keys[a], &key_b), 1, "the create still waits");
    h.delete(a, "manuscript/c.md", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.settle();
    assert_eq!(
        sent(&h.put_keys[a], &key_b),
        2,
        "the create lands past the delete"
    );
    assert_eq!(h.put_keys[a].last(), Some(&key_b), "b lands last");
}

#[test]
fn near_cap_writer_can_always_delete_and_shrink() {
    use crate::gov::Policy;
    use crate::hosted::account::account_from_text;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &"y".repeat(3000)),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/c.md",
        scene("s3scene3", "body"),
        Origin::Kalem,
    );
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "all three files sync");
    let near = account_from_text(&E3_ACCOUNT.replace("\"bytes\":0", "\"bytes\":96000000"))
        .expect("the fixture parses");
    let now = h.at();
    h.gov.note_account(now, &near, Some(date(now)));
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(near));
    h.delete(a, "manuscript/c.md", Origin::Kalem);
    h.delete(a, "research/n.md", Origin::Kalem);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "tiny"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.settle();
    assert_eq!(h.counts[a].puts, 6, "both tombs and the shrink land");
    assert!(
        !h.remote_files().contains_key("manuscript/c.md"),
        "the class-0 delete lands"
    );
    assert!(
        !h.remote_files().contains_key("research/n.md"),
        "the class-1 delete lands"
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md"),
        Some(&scene("s1scene1", "tiny")),
        "the shrink lands"
    );
}

#[test]
fn stored_replies_and_listings_keep_the_sealed_size() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let key_a = h.key_of("manuscript/a.md", Some("s1scene1"));
    let sent = h.put_bodies[a][0].len() as u64;
    assert_eq!(
        h.saved_state(a)
            .entries
            .get(&key_a)
            .expect("an entry")
            .sealed_size,
        Some(sent),
        "the Stored reply keeps the sent size"
    );
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert_eq!(
        h.saved_state(b)
            .entries
            .get(&key_a)
            .expect("an entry")
            .sealed_size,
        Some(sent),
        "the adopt learns the listed size"
    );
    h.devices[b]
        .engine
        .state
        .entries
        .get_mut(&key_a)
        .expect("the entry")
        .sealed_size = None;
    h.remote.expire_cursors();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert_eq!(
        h.saved_state(b)
            .entries
            .get(&key_a)
            .expect("an entry")
            .sealed_size,
        Some(sent),
        "the relist backfills the listed size"
    );
}

#[test]
fn a_change_to_a_held_path_rearms_it() {
    let (mut h, a, base) = held_path_setup();
    h.delete(a, "manuscript/a.md", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.settle();
    assert_eq!(
        h.counts[a].puts - base,
        1,
        "the tombstone goes at its due, not at +10 min"
    );
    assert!(
        !h.remote_files().contains_key("manuscript/a.md"),
        "the delete lands"
    );
    let (mut h, a, base) = held_path_setup();
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "tiny"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.settle();
    assert_eq!(
        h.counts[a].puts - base,
        1,
        "the shrink goes at its due, not at +10 min"
    );
    assert_eq!(
        h.remote_files().get("manuscript/a.md"),
        Some(&scene("s1scene1", "tiny")),
        "the shrink lands"
    );
}

#[test]
fn a_downloaded_entry_knows_its_sealed_size() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene2", &"y".repeat(3000)),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    let key_b = h.key_of("manuscript/b.md", Some("s2scene2"));
    let sent = h
        .saved_state(a)
        .entries
        .get(&key_b)
        .expect("the uploader's entry")
        .sealed_size;
    assert!(sent.is_some(), "the uploader knows the sent size");
    assert_eq!(
        h.saved_state(b)
            .entries
            .get(&key_b)
            .expect("the downloader's entry")
            .sealed_size,
        sent,
        "the download teaches the sealed size"
    );
}

#[test]
fn a_shrinking_edit_to_a_downloaded_file_goes_under_a_storage_hold() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/b.md",
        scene("s2scene2", &"y".repeat(3000)),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).contains_key("manuscript/b.md"),
        "B downloads the file"
    );
    let now = h.at();
    let op = RemoteOp::Changes {
        since: None,
        prefix: crate::remote::Prefix::F,
    };
    h.gov.report_remote(
        now,
        &op,
        &Err(crate::remote::Fault::Quota(QuotaKind::Storage)),
        &mut || 20,
    );
    let base = h.counts[b].puts;
    h.write(
        b,
        "manuscript/b.md",
        scene("s2scene2", "tiny"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.advance(61_000);
    h.settle();
    assert_eq!(
        h.counts[b].puts - base,
        1,
        "the shrinking PUT goes under the hold"
    );
}

#[test]
fn an_unknown_sealed_size_falls_back_to_plaintext() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    use crate::model::{B3, DeviceId, Stamp};
    use crate::plan::{Push, PushReason};
    use crate::remote::Cond;
    use crate::state::Base;
    let mut engine = bare_engine();
    let key = crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key");
    let version = crate::model::Version::new("7".to_owned());
    let stamp = Stamp {
        counter: 8,
        device: DeviceId::parse("devaaaaa").expect("a device"),
    };
    engine.state.entries.insert(
        key.clone(),
        crate::state::Entry {
            path: "manuscript/b.md".to_owned(),
            version: version.clone(),
            stamp: stamp.clone(),
            base: Base::Live {
                blake3: B3::of(b"old"),
                size: 3000,
            },
            ident: None,
            sealed_size: None,
        },
    );
    let mut gov = crate::gov::Governor::with_policy(Policy::Hosted);
    gov.report_remote(
        crate::model::Millis::from_u64(0),
        &RemoteOp::Changes {
            since: None,
            prefix: crate::remote::Prefix::F,
        },
        &Err(crate::remote::Fault::Quota(QuotaKind::Storage)),
        &mut || 20,
    );
    let push_sized = |size: Option<u64>| Push {
        key: key.clone(),
        reason: PushReason::Edit,
        cond: Cond::IfMatch(version.clone()),
        path: "manuscript/b.md".to_owned(),
        blake3: Some(B3::of(b"new")),
        size,
        ident: None,
        base: Some(stamp.clone()),
    };
    assert!(
        !engine.sealed_quota_held(&gov, &push_sized(Some(100)), 9000, false),
        "a plaintext shrink goes"
    );
    assert!(
        engine.sealed_quota_held(&gov, &push_sized(Some(9000)), 100, false),
        "a plaintext growth waits"
    );
    assert!(
        engine.sealed_quota_held(&gov, &push_sized(None), 100, false),
        "an unknown new size waits"
    );
    engine.state.entries.get_mut(&key).expect("the entry").base = Base::Tomb;
    assert!(
        engine.sealed_quota_held(&gov, &push_sized(Some(100)), 100, false),
        "an unknown old size waits"
    );
}

#[test]
fn a_507_on_a_tombstone_holds_it_instead_of_resending() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/d.md",
        scene("s4scene4", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let base = h.counts[a].puts;
    h.delete(a, "manuscript/d.md", Origin::Kalem);
    h.remote.quota_next(60, QuotaKind::Storage);
    h.advance(11_000);
    let t0 = h.at();
    for _ in 0..4 {
        h.drive(a);
    }
    assert_eq!(h.at(), t0, "no clock reading passes");
    assert_eq!(
        h.counts[a].puts - base,
        1,
        "one PUT goes, then the path holds"
    );
    h.hint(a, Hint::Retry);
    h.settle();
    assert_eq!(h.counts[a].puts - base, 2, "Retry sends one more");
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[a].puts - base, 2, "then held again");
}

#[test]
fn a_hold_mid_upload_finishes_the_upload() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut h = capped_harness(400, 100);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    step_until(&mut h, a, |h| h.counts[a].uploads >= 3);
    let now = h.at();
    let op = RemoteOp::Changes {
        since: None,
        prefix: crate::remote::Prefix::F,
    };
    h.gov.report_remote(
        now,
        &op,
        &Err(crate::remote::Fault::Quota(QuotaKind::Storage)),
        &mut || 20,
    );
    h.settle();
    h.advance(61_000);
    h.settle();
    assert!(
        h.remote_files().contains_key("manuscript/a.md"),
        "the upload lands past the hold"
    );
    assert!(h.remote.open_upload_ids().is_empty(), "no upload left open");
    let sealed = h.remote.write_log()[0].bytes.len();
    assert_eq!(
        h.counts[a].uploads,
        sealed.div_ceil(100) + 2,
        "create, parts, complete — no abort, no re-create"
    );
}

#[test]
fn a_507_at_complete_aborts_and_holds() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut probe = capped_harness(400, 100);
    let p = probe.add_device(true);
    probe.write(
        p,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    settle_until(&mut probe, |h| {
        h.remote_files().contains_key("manuscript/a.md")
    });
    let parts = probe.remote.write_log()[0].bytes.len().div_ceil(100);
    let mut h = capped_harness(400, 100);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    step_until(&mut h, a, |h| h.counts[a].uploads > parts);
    h.remote.quota_next(1, QuotaKind::Storage);
    h.settle();
    h.advance(61_000);
    h.settle();
    assert!(
        !h.remote_files().contains_key("manuscript/a.md"),
        "nothing lands under the hold"
    );
    assert!(
        h.remote.open_upload_ids().is_empty(),
        "the abort leaves no open upload"
    );
    assert_eq!(
        h.counts[a].uploads,
        1 + parts + 2,
        "create, parts, complete, abort"
    );
    h.hint(a, Hint::Retry);
    h.settle();
    h.advance(61_000);
    h.settle();
    assert!(
        h.remote_files().contains_key("manuscript/a.md"),
        "the retry lands"
    );
}

#[test]
fn an_open_upload_aborts_before_a_400_park() {
    use crate::model::{B3, DeviceId, Stamp};
    use crate::plan::{Push, PushReason};
    use crate::remote::{Cond, Fault, Reply};
    let key = crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a test key");
    let version = crate::model::Version::new("7".to_owned());
    let stamp = Stamp {
        counter: 8,
        device: DeviceId::parse("devaaaaa").expect("a device"),
    };
    let open_upload = || super::UploadState {
        id: Some("u1".to_owned()),
        parts: 2,
        hash: [0xabu8; 32],
        next: 3,
        mismatches: 0,
        aborting: None,
    };
    let mut engine = bare_engine();
    engine.sending = Some(super::Sending {
        epoch: None,
        observed_change: 0,
        push: Push {
            key: key.clone(),
            reason: PushReason::Edit,
            cond: Cond::IfMatch(version),
            path: "manuscript/a.md".to_owned(),
            blake3: Some(B3::of(b"new")),
            size: Some(10),
            ident: None,
            base: Some(stamp),
        },
        local_path: "manuscript/a.md".to_owned(),
        bytes: Vec::new(),
        read: true,
        sent_path: "manuscript/a.md".to_owned(),
        blob_bid: None,
        blob_done: true,
        sealed: None,
        sealed_is_blob: false,
        stamp: None,
        commit_emitted: false,
        after_412: None,
        upload: Some(open_upload()),
    });
    let now = crate::model::Millis::from_u64(0);
    engine.complete_put(now, super::PutSlot::Push, Err(Fault::HashMismatch));
    assert_eq!(
        engine.hash_retries.get(&key).copied(),
        Some(1),
        "the first mismatch counts"
    );
    assert!(
        engine
            .sending
            .as_ref()
            .is_some_and(|live| live.upload.is_none()),
        "the re-seal drops the upload"
    );
    engine.sending.as_mut().expect("the push waits").upload = Some(open_upload());
    engine.complete_put(now, super::PutSlot::Push, Err(Fault::HashMismatch));
    assert_eq!(
        engine
            .sending
            .as_ref()
            .and_then(|live| live.upload.as_ref())
            .and_then(|upload| upload.aborting),
        Some(super::AbortThen::Park),
        "the second mismatch aborts first"
    );
    engine.complete_put(now, super::PutSlot::Push, Ok(Reply::Aborted));
    let park = engine
        .state
        .parked
        .get(&(key, crate::model::Lane::Writes))
        .expect("the key parks");
    assert_eq!(park.status, 400, "as a hash mismatch");
    assert!(engine.sending.is_none(), "the push drops with the park");
}

#[test]
fn near_cap_holds_release_on_retry_and_delete() {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    use crate::hosted::account::account_from_text;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Kalem);
    h.write(
        a,
        "manuscript/c.md",
        scene("s3scene3", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let near = account_from_text(&E3_ACCOUNT.replace("\"bytes\":0", "\"bytes\":96000000"))
        .expect("the fixture parses");
    let now = h.at();
    h.gov.note_account(now, &near, Some(date(now)));
    h.devices[a]
        .engine
        .event(now, crate::engine::Event::Account(near));
    let base = h.counts[a].puts;
    h.write(
        a,
        "research/n.md",
        scene("s2scene2", &"x".repeat(2000)),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts - base, 0, "class 1 waits near the cap");
    h.hint(a, Hint::Retry);
    h.settle();
    assert_eq!(h.counts[a].puts - base, 1, "Retry releases class 1");
    h.write(
        a,
        "research/n.md",
        scene("s2scene2", &"y".repeat(3000)),
        Origin::Kalem,
    );
    h.remote.quota_next(1, QuotaKind::Storage);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts - base, 2, "the write takes the 507");
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[a].puts - base, 2, "then held again");
    h.delete(a, "manuscript/c.md", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.settle();
    assert_eq!(
        h.counts[a].puts - base,
        4,
        "the tomb and the released retry land"
    );
    assert_eq!(
        h.remote_files().get("research/n.md"),
        Some(&scene("s2scene2", &"y".repeat(3000))),
        "the grown bytes land"
    );
}

#[test]
fn an_abort_goes_past_a_write_stop() {
    use crate::gov::Policy;
    let mut h = capped_harness(400, 100);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        big_body(0, "s1scene1", 500),
        Origin::Kalem,
    );
    step_until(&mut h, a, |h| h.counts[a].uploads >= 2);
    h.remote.mismatch_next_parts(99);
    settle_until(&mut h, |h| h.counts[a].uploads >= 4);
    h.gov.report_remote(
        h.at(),
        &RemoteOp::Changes {
            since: None,
            prefix: crate::remote::Prefix::F,
        },
        &Err(crate::remote::Fault::Stop(
            crate::hosted::StopKind::ReadOnly,
        )),
        &mut || 20,
    );
    h.settle();
    h.advance(61_000);
    h.settle();
    assert_eq!(
        h.counts[a].uploads, 5,
        "create, part, part, part, abort — the abort goes past the stop"
    );
    assert!(
        h.remote.open_upload_ids().is_empty(),
        "no parts strand under the stop"
    );
}
