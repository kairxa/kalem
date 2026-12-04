use super::*;
use crate::sim::world::{StagedOrigin, TrueBytes, Truth};

const BID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
const H: [u8; 32] = [7; 32];
const J: [u8; 32] = [9; 32];

fn said(seq: u64, tuple: Option<(&str, [u8; 32])>) -> Stated {
    Stated {
        dev: 0,
        bid: BID.to_owned(),
        tuple: tuple.map(|(version, hash)| (version.to_owned(), hash)),
        session: 1,
        epoch: Some("e".to_owned()),
        seq,
    }
}

fn marker_for(
    epoch: &str,
    bid: &str,
    version: &str,
    hash: [u8; 32],
    proved_at: u64,
) -> ([u8; 32], u64) {
    let named = BTreeSet::from([bid.to_owned()]);
    let tuple = (version.to_owned(), hash);
    let tuples = BTreeMap::from([(bid, &tuple)]);
    let digest = oracle_archive_digest(epoch, &named, &tuples).expect("digest");
    (digest, proved_at)
}

fn bytes(seq: u64, version: &str, hash: [u8; 32]) -> TrueBytes {
    TrueBytes {
        dev: 0,
        bid: BID.to_owned(),
        version: version.to_owned(),
        hash,
        session: 1,
        skew: 0,
        dev_wall: 0,
        wall_skew: 0,
        at: 0,
        seq,
        kind: Truth::Held,
    }
}

fn append(seq: u64) -> AppendSeen {
    AppendSeen {
        dev: 0,
        op: 3,
        session: 1,
        epoch: Some("e".to_owned()),
        at: 0,
        seq,
        skew: 0,
        dev_wall: 0,
        min_wall_skew: 0,
        max_skew: 0,
        staged: Some(StagedOrigin {
            oid: format!("{seq:040x}"),
            staging_seq: seq,
            repair: false,
        }),
        pub_id: Some(u128::from(seq).to_le_bytes()),
        marker: Some(marker_for("e", BID, "1", H, 0)),
        named: BTreeSet::from([BID.to_owned()]),
        broken: None,
    }
}

fn checks(evidence: ProofEvidence) -> Vec<&'static str> {
    let summary = Summary {
        history_proof: Some(evidence),
        ..Default::default()
    };
    check_history_proof(&summary)
        .into_iter()
        .map(|finding| finding.check)
        .collect()
}

#[test]
fn hp_promise_needs_true_bytes_of_the_last_stated_tuple() {
    let honest = ProofEvidence {
        stated: vec![said(1, Some(("1", H)))],
        truth: vec![bytes(2, "1", H)],
        appends: vec![append(3)],
        ..Default::default()
    };
    assert!(checks(honest.clone()).is_empty());
    let mut misstated = honest.clone();
    misstated.stated.push(said(2, Some(("1", J))));
    misstated.appends[0].marker = Some(marker_for("e", BID, "1", J, 0));
    assert_eq!(checks(misstated), ["HP-promise", "HP-dispute"]);
    let mut unstated = honest.clone();
    unstated.stated.clear();
    assert_eq!(checks(unstated), ["HP-promise"]);
    let mut gone = honest.clone();
    gone.stated.push(said(2, None));
    assert_eq!(checks(gone), ["HP-promise"]);
    let mut counted = honest.clone();
    counted.truth.clear();
    counted.echoed.insert((0, BID.to_owned()));
    counted.misversioned.insert((0, BID.to_owned()));
    assert_eq!(checks(counted), ["HP-promise"], "a count excuses nothing");
    for kind in [Truth::Acknowledged, Truth::Echoed] {
        let mut limit = honest.clone();
        limit.truth[0].kind = kind;
        assert!(
            checks(limit).is_empty(),
            "{kind:?} is own bytes at its event"
        );
    }
}

#[test]
fn hp_promise_reads_the_writers_own_events_in_the_appends_session_and_epoch() {
    let honest = ProofEvidence {
        stated: vec![said(1, Some(("1", H)))],
        truth: vec![bytes(2, "1", H)],
        appends: vec![append(3)],
        ..Default::default()
    };
    for kind in [Truth::Held, Truth::Acknowledged, Truth::Echoed] {
        let mut other = honest.clone();
        other.truth[0].kind = kind;
        other.truth[0].dev = 1;
        assert_eq!(checks(other), ["HP-promise"], "{kind:?}: another device's");
        let mut earlier = honest.clone();
        earlier.truth[0].kind = kind;
        earlier.truth[0].session = 0;
        assert_eq!(
            checks(earlier),
            ["HP-promise"],
            "{kind:?}: another session's"
        );
        let mut later = honest.clone();
        later.truth[0].kind = kind;
        later.truth[0].seq = 4;
        assert_eq!(checks(later), ["HP-promise"], "{kind:?}: after the append");
    }
    let mut old_session = honest.clone();
    old_session.stated[0].session = 0;
    assert_eq!(
        checks(old_session),
        ["HP-promise"],
        "a statement of another session"
    );
    let mut old_epoch = honest;
    old_epoch.stated[0].epoch = Some("d".to_owned());
    assert_eq!(
        checks(old_epoch),
        ["HP-promise"],
        "a statement of another epoch"
    );
}

#[test]
fn hp_promise_reports_an_append_it_cannot_materialize() {
    let mut broken = append(1);
    broken.named.clear();
    broken.broken = Some("a delta whose base was never stored");
    let evidence = ProofEvidence {
        appends: vec![broken],
        ..Default::default()
    };
    assert_eq!(checks(evidence), ["HP-promise"]);
}

#[test]
fn hp_dispute_needs_bytes_after_the_later_tuple() {
    let restated = ProofEvidence {
        stated: vec![
            said(1, Some(("1", H))),
            said(3, Some(("1", J))),
            said(4, Some(("1", H))),
        ],
        truth: vec![bytes(2, "1", H)],
        appends: vec![append(6)],
        ..Default::default()
    };
    assert_eq!(checks(restated.clone()), ["HP-dispute"]);
    let mut read = restated.clone();
    read.truth.push(bytes(5, "1", H));
    assert!(checks(read).is_empty());
    let mut wrong = restated.clone();
    wrong.truth.push(bytes(5, "1", J));
    assert_eq!(checks(wrong), ["HP-dispute"]);
    let mut other_session = restated;
    other_session.appends[0].session = 2;
    for said in &mut other_session.stated {
        said.session = 2;
    }
    other_session.stated.truncate(1);
    other_session.stated[0].tuple = Some(("1".to_owned(), H));
    other_session.truth[0].session = 2;
    assert!(checks(other_session).is_empty());
}

#[test]
fn hp_image_request_and_live_report_their_evidence() {
    let evidence = ProofEvidence {
        images: vec![(1, 4)],
        conditional_reads: vec![(2, 5)],
        held: vec![(0, "Conflict")],
        listings: (0..=LISTINGS_MAX)
            .map(|op| crate::sim::world::ListingSeen {
                dev: 0,
                session: 1,
                epoch: None,
                op,
                mismatch_relist: false,
            })
            .collect(),
        ..Default::default()
    };
    assert_eq!(
        checks(evidence),
        ["HP-image", "HP-request", "HP-request", "HP-live"]
    );
}

#[test]
fn hp_promise_ages_own_bytes_at_30_days_plus_the_skew_fall_between_events() {
    let at_age = |age: u64| {
        let mut append = append(3);
        append.at = 1_000 + age;
        append.dev_wall = 1_000 + age;
        append.marker = Some(marker_for("e", BID, "1", H, 1_000));
        let mut truth = bytes(2, "1", H);
        truth.at = 1_000;
        truth.dev_wall = 1_000;
        ProofEvidence {
            stated: vec![said(1, Some(("1", H)))],
            truth: vec![truth],
            appends: vec![append],
            ..Default::default()
        }
    };
    assert!(checks(at_age(PROOF_MAX_AGE_MS - 1)).is_empty());
    assert_eq!(checks(at_age(PROOF_MAX_AGE_MS)), ["HP-promise"]);
    let mut skewed = at_age(PROOF_MAX_AGE_MS + 89_999);
    skewed.appends[0].skew = -90_000;
    assert!(checks(skewed.clone()).is_empty(), "within the fall");
    skewed.appends[0].at += 1;
    assert_eq!(checks(skewed.clone()), ["HP-promise"], "past the fall");
    skewed.appends[0].at -= 1;
    skewed.appends[0].skew = 90_000;
    assert_eq!(checks(skewed), ["HP-promise"], "a rise widens nothing");
    let mut renewed = at_age(PROOF_MAX_AGE_MS);
    let mut newer = bytes(2, "1", H);
    newer.at = 2_000;
    newer.dev_wall = 2_000;
    renewed.truth.push(newer);
    assert!(checks(renewed).is_empty(), "the newest true bytes count");
}

#[test]
fn hp_marker_checks_presence_digest_and_proved_at_bounds() {
    let mut truth = bytes(2, "1", H);
    truth.at = 1_000;
    truth.dev_wall = 1_000;
    let mut app = append(3);
    app.at = 2_000;
    app.dev_wall = 2_000;
    app.marker = Some(marker_for("e", BID, "1", H, 1_000));
    let honest = ProofEvidence {
        stated: vec![said(1, Some(("1", H)))],
        truth: vec![truth],
        appends: vec![app],
        ..Default::default()
    };
    assert!(checks(honest.clone()).is_empty());
    let mut missing = honest.clone();
    missing.appends[0].marker = None;
    assert_eq!(checks(missing), ["HP-marker"]);
    let mut bad_digest = honest.clone();
    bad_digest.appends[0].marker = Some(([0x55; 32], 1_000));
    assert_eq!(checks(bad_digest), ["HP-marker"]);
    let mut forged_younger = honest.clone();
    forged_younger.appends[0].marker = Some(marker_for("e", BID, "1", H, 1_500));
    assert_eq!(checks(forged_younger), ["HP-marker"]);
    let mut future_wall = honest;
    future_wall.truth[0].dev_wall = 5_000;
    future_wall.appends[0].marker = Some(marker_for("e", BID, "1", H, 3_000));
    assert_eq!(checks(future_wall), ["HP-marker"]);
}

#[test]
fn hp_anchor_and_vouched_promise_require_a_matching_marker_and_anchor() {
    let mut truth = bytes(2, "1", H);
    truth.at = 1_000;
    truth.dev_wall = 1_000;
    let mut a1 = append(3);
    a1.at = 1_500;
    a1.dev_wall = 1_500;
    a1.marker = Some(marker_for("e", BID, "1", H, 1_000));

    let mut d1_said = said(5, Some(("1", H)));
    d1_said.dev = 1;
    let mut a2 = append(7);
    a2.dev = 1;
    a2.at = 2_000;
    a2.dev_wall = 2_000;
    a2.marker = Some(marker_for("e", BID, "1", H, 1_000));

    let unanchored = ProofEvidence {
        stated: vec![said(1, Some(("1", H))), d1_said.clone()],
        truth: vec![truth.clone()],
        appends: vec![a1.clone(), a2.clone()],
        anchors: Vec::new(),
        ..Default::default()
    };
    assert_eq!(checks(unanchored.clone()), ["HP-anchor"]);

    let mut anchored = unanchored.clone();
    anchored.anchors.push(AnchorSeen {
        dev: 1,
        session: 1,
        epoch: Some("e".to_owned()),
        seq: 6,
        shown: BTreeSet::from([BID.to_owned()]),
    });
    assert!(checks(anchored.clone()).is_empty());

    let mut omitted_anchor = anchored.clone();
    omitted_anchor.anchors[0].shown.clear();
    assert_eq!(checks(omitted_anchor), ["HP-anchor"]);

    let mut expired = anchored;
    expired.appends[1].at = 1_000 + PROOF_MAX_AGE_MS;
    expired.appends[1].dev_wall = 1_000 + PROOF_MAX_AGE_MS;
    assert_eq!(checks(expired), ["HP-promise"]);
}

#[test]
fn hp_unique_rejects_missing_or_duplicate_pub_id_for_one_device() {
    let mut a1 = append(3);
    a1.pub_id = Some([0x42; 16]);
    let mut a2 = append(4);
    a2.pub_id = Some([0x43; 16]);
    let honest = ProofEvidence {
        stated: vec![said(1, Some(("1", H)))],
        truth: vec![bytes(2, "1", H)],
        appends: vec![a1.clone(), a2.clone()],
        ..Default::default()
    };
    assert!(checks(honest.clone()).is_empty());

    let mut missing = honest.clone();
    missing.appends[1].pub_id = None;
    assert_eq!(checks(missing), ["HP-unique"]);

    let mut duplicate = honest.clone();
    duplicate.appends[1].pub_id = a1.pub_id;
    assert_eq!(checks(duplicate), ["HP-unique"]);

    let mut new_epoch = honest.clone();
    new_epoch.stated.push(Stated {
        epoch: Some("e2".to_owned()),
        ..said(3, Some(("1", H)))
    });
    new_epoch.appends[1].epoch = Some("e2".to_owned());
    new_epoch.appends[1].pub_id = a1.pub_id;
    new_epoch.appends[1].marker = Some(marker_for("e2", BID, "1", H, 0));
    assert_eq!(checks(new_epoch), ["HP-unique"]);

    let mut other_dev = honest.clone();
    other_dev.stated.push(Stated {
        dev: 1,
        ..said(1, Some(("1", H)))
    });
    other_dev.truth.push(TrueBytes {
        dev: 1,
        ..bytes(2, "1", H)
    });
    other_dev.appends[1].dev = 1;
    other_dev.appends[1].pub_id = a1.pub_id;
    other_dev.appends[1].staged = a1.staged.clone();
    assert!(checks(other_dev).is_empty());

    let mut new_pub_id_restage = honest.clone();
    new_pub_id_restage.appends[1].staged = a1.staged.clone();
    assert_eq!(checks(new_pub_id_restage), ["HP-unique"]);

    let mut restaged_oid = honest.clone();
    restaged_oid.appends[1].staged = Some(StagedOrigin {
        oid: a1.staged.as_ref().unwrap().oid.clone(),
        staging_seq: 99,
        repair: false,
    });
    assert_eq!(checks(restaged_oid), ["HP-unique"]);

    let mut tip_repair = honest.clone();
    tip_repair.appends[1].staged = Some(StagedOrigin {
        oid: a1.staged.as_ref().unwrap().oid.clone(),
        staging_seq: 99,
        repair: true,
    });
    assert!(checks(tip_repair.clone()).is_empty());
    let mut double_repair = tip_repair;
    let mut a3 = append(5);
    a3.pub_id = Some([0x44; 16]);
    a3.staged = double_repair.appends[1].staged.clone();
    double_repair.appends.push(a3);
    assert_eq!(checks(double_repair), ["HP-unique"]);

    let mut unattributed = honest;
    unattributed.appends[1].staged = None;
    assert_eq!(checks(unattributed), ["HP-unique"]);
}

#[test]
fn s728_mismatch_relist_excuses_one_provoked_listing_only() {
    let listing = |op: usize, mismatch_relist: bool| crate::sim::world::ListingSeen {
        dev: 0,
        session: 2,
        epoch: Some("e".to_owned()),
        op,
        mismatch_relist,
    };
    let provoked = ProofEvidence {
        listings: vec![listing(17, false), listing(37, true)],
        ..Default::default()
    };
    assert!(checks(provoked).is_empty());

    let unprovoked_second = ProofEvidence {
        listings: vec![listing(17, false), listing(37, true), listing(40, false)],
        ..Default::default()
    };
    assert_eq!(checks(unprovoked_second), ["HP-request"]);
}
