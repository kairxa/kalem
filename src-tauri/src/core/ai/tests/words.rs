use super::kit::*;
use crate::core::ai::model::*;
use crate::core::ai::writes;
use crate::core::critic;
use crate::core::model::{CheckpointReason, SessionMode, VersionKind, WriteResult};
use crate::core::tests::{ManualClock, with_history};

const CSV: &str = ".kalem/stats/desk-7f3a.csv";

fn row_words(root: &std::path::Path) -> i64 {
    let Ok(t) = std::fs::read_to_string(root.join(CSV)) else {
        return 0;
    };
    t.lines()
        .skip(1)
        .filter_map(|l| l.rsplit(',').next()?.parse::<i64>().ok())
        .sum()
}

fn resolve_one(body: &str, accept: bool) -> String {
    let spans = critic::spans(body);
    let i = spans
        .iter()
        .position(|s| s.kind == critic::CriticKind::Substitute)
        .unwrap();
    let (s, f) = (&spans[i], &spans[i + 1]);
    let kept = &body[critic::kept(s, !accept)];
    format!("{}{kept}{}", &body[..s.from], &body[f.to..])
}

fn kit() -> (Kit, ManualClock) {
    let mut k = Kit::new();
    let clock = ManualClock::new("2026-10-26T10:00:00+07:00");
    k.p.set_clock(clock.clock());
    k.p.set_device("desk-7f3a");
    let repos = k.tmp.path().join("appdata/repos");
    with_history(&mut k.p, &repos);
    k.p.history_checkpoint(CheckpointReason::Manual).unwrap();
    (k, clock)
}

#[test]
fn place_accept_and_reject_write_no_words() {
    let (mut k, clock) = kit();
    let items = [AiPlaceItem::Edit {
        old: "Le café était presque vide.".into(),
        new: "Le café était vide, à part une femme qui attendait.".into(),
        why: "w".into(),
    }];
    let d = k.p.doc_read(CAFE).unwrap();
    let placed = writes::place(&k.p, CAFE, &d.hash, &items, "Proposed edits", None).unwrap();
    assert_eq!(placed.items[0].outcome, AiPlaceOutcome::Placed);
    let v = placed.version.unwrap();
    assert_eq!(
        (v.kind, v.origin.as_deref()),
        (VersionKind::Apply, Some("ai"))
    );
    let d = k.p.doc_read(CAFE).unwrap();
    let r = writes::resolve(
        &k.p,
        CAFE,
        &d.hash,
        &resolve_one(&d.body, true),
        true,
        "Accepted AI suggestion",
    )
    .unwrap();
    let v = r.version.unwrap();
    assert_eq!(v.title.as_deref(), Some("Accepted AI suggestion"));
    assert!(
        k.p.doc_read(CAFE)
            .unwrap()
            .body
            .contains("à part une femme")
    );
    clock.advance(120);
    assert_eq!(
        k.p.session_status(SessionMode::AppOpened)
            .unwrap()
            .session
            .words,
        0
    );

    let d = k.p.doc_read(EKI).unwrap();
    let r =
        k.p.doc_write(EKI, &format!("{}Dua kata.\n", d.body), &d.hash)
            .unwrap();
    assert!(matches!(r, WriteResult::Written { .. }));
    let d = k.p.doc_read(EKI).unwrap();
    let items = [AiPlaceItem::Edit {
        old: "The last train left without her.".into(),
        new: "The last train left, and she stayed.".into(),
        why: "w".into(),
    }];
    writes::place(&k.p, EKI, &d.hash, &items, "Proposed edits", None).unwrap();
    let d = k.p.doc_read(EKI).unwrap();
    let r = writes::resolve(&k.p, EKI, &d.hash, &resolve_one(&d.body, false), false, "x").unwrap();
    assert!(r.version.is_none(), "a reject makes no version");
    assert_eq!(
        k.p.doc_read(EKI).unwrap().body,
        "The last train left without her.\nDua kata.\n"
    );
    clock.advance(120);
    let Kit { p, root, tmp, .. } = k;
    let _keep = tmp;
    let s = p.session_status(SessionMode::AppOpened).unwrap();
    assert_eq!(s.session.words, 2, "only the writer's words");
    p.close().unwrap();
    assert_eq!(
        row_words(&root),
        2,
        "the stats rows sum to the writer's words"
    );
}

#[test]
fn restoring_before_a_placement() {
    let (mut k, _clock) = kit();
    let path = k.root.join("manuscript/kedatangan/stasiun.md");
    let before = std::fs::read(&path).unwrap();
    let d = k.p.doc_read(STASIUN).unwrap();
    let placed = writes::place(
        &k.p,
        STASIUN,
        &d.hash,
        &[AiPlaceItem::Note {
            anchor: Some("Hujan mengguyur".into()),
            text: "n".into(),
            at: None,
        }],
        "Continuity notes",
        None,
    )
    .unwrap();
    let v = placed.version.unwrap();
    let list = k.p.history_list(None).unwrap();
    let i = list.iter().position(|x| x.id == v.id).unwrap();
    k.p.history_restore(Some(STASIUN), &list[i + 1].id).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let e = writes::place(&k.p, STASIUN, "0000", &[], "x", None).unwrap_err();
    assert_eq!(crate::core::tests::kind_of(e), "conflict");
}

#[test]
fn unmark_a_chapter() {
    let (k, _clock) = kit();
    for (id, a) in [(STASIUN, "Hujan mengguyur"), (ROOFTOP, "The city hummed")] {
        let d = k.p.doc_read(id).unwrap();
        writes::place(
            &k.p,
            id,
            &d.hash,
            &[AiPlaceItem::Note {
                anchor: Some(a.into()),
                text: "n".into(),
                at: None,
            }],
            "notes",
            None,
        )
        .unwrap();
    }
    let s = k.p.doc_read(STASIUN).unwrap().body;
    assert!(s.contains("{>>@ai: n<<}") && s.contains("{>>Ponsel di 1998? Pager?<<}"));
    let n = k.p.history_list(None).unwrap().len();
    let u = writes::unmark(&k.p, &[KEDATANGAN.into()], "Removed AI notes").unwrap();
    assert_eq!(u.removed, 2);
    assert_eq!(u.changes.len(), 2);
    assert_eq!(k.p.history_list(None).unwrap().len(), n + 1, "one version");
    let s = k.p.doc_read(STASIUN).unwrap().body;
    assert_eq!(
        s,
        "Hujan mengguyur atap peron. {==Mara memeriksa ponselnya lagi.==}{>>Ponsel di 1998? Pager?<<}\n\nDia teringat Kai.[^1]\n\n[^1]: Gema adegan di atap.\n"
    );
    let u = writes::unmark(&k.p, &[KEDATANGAN.into()], "again").unwrap();
    assert_eq!((u.removed, u.version), (0, None));
    assert_eq!(writes::commit(&k.p, "nothing").unwrap(), None);
}
