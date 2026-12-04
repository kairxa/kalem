use super::*;
use crate::local::{ApplyOp as Op, Expect as E, TombProof};
use crate::model::Origin::{Kalem, Other};

fn config() -> MemLocalConfig {
    MemLocalConfig {
        seed: 7,
        case_insensitive: false,
        history: true,
        project_id: Some("book1".to_owned()),
    }
}

fn proof_key() -> Key {
    Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key")
}

fn at(ms: u64) -> Millis {
    Millis::from_u64(ms)
}

fn doc(id: Option<&str>, body: &str) -> Vec<u8> {
    match id {
        Some(id) => format!("---\nid: {id}\n---\n{body}").into_bytes(),
        None => format!("---\ntitle: x\n---\n{body}").into_bytes(),
    }
}

fn scan(local: &mut MemLocal, scope: Scope, opaque: Opaque) -> LocalView {
    match local.exec(&LocalOp::Scan { scope, opaque }) {
        Ok(LocalReply::Scanned(view)) => view,
        other => panic!("a scan, not {other:?}"),
    }
}

fn scan_all(local: &mut MemLocal) -> LocalView {
    scan(local, Scope::All, Opaque::new())
}

fn ident_of(view: &LocalView, path: &str) -> IdentOf {
    view.files
        .get(path)
        .unwrap_or_else(|| panic!("{path} is reported"))
        .ident
        .clone()
}

#[test]
fn the_scope_mirrors_reconciles_walks() {
    for path in [
        "manuscript/scene.md",
        "manuscript/deep/nest/scene.md",
        "manuscript/_folder.yaml",
        "manuscript/ch1/_folder.yaml",
        "trash/scene.md",
        "codex/characters/ana.md",
        "codex/places/deep/city.md",
        "codex/items/sword.md",
        "codex/lore/myth.md",
        "codex/custom/beasts/dragon.md",
        "codex/custom/a-b-2/deep/entry.md",
        "research/note.md",
        "research/note.markdown",
        "research/deep/note.MD",
        "research/~draft.md",
        "research/~/nested.md",
    ] {
        assert!(in_scope(path), "{path}");
    }
    for path in [
        "",
        "manuscript",
        "manuscript/scene.txt",
        "manuscript/scene",
        "manuscript/.hidden.md",
        "manuscript/.hidden/scene.md",
        "manuscript/~scene.md",
        "manuscript/~tmp/scene.md",
        "manuscript/a.sync-conflict-20260101-010101.md",
        "manuscript/x (Kai's conflicted copy 2026).md",
        "manuscript/_folder.yaml/evil.md",
        "trash/_folder.yaml",
        "trash/scene.pdf",
        "codex/scene.md",
        "codex/characters",
        "codex/monsters/ghost.md",
        "codex/custom/scene.md",
        "codex/custom/Beasts/dragon.md",
        "codex/custom/-bad/dragon.md",
        "codex/custom/scene/dragon.md",
        "codex/custom/con/dragon.md",
        "codex/custom/ok/dragon.txt",
        "research/note.pdf",
        "research/note",
        "research/.hidden.md",
        "research/x.sync-conflict-20260101-010101.md",
        "research/tmp.kalem-tmp/note.md",
        "templates/scene.md",
        "kalem.yaml",
        "collections.yaml",
        "manuscript.md",
        ".kalem/stats/a.csv",
    ] {
        assert!(!in_scope(path), "{path}");
    }
}

#[test]
fn the_scope_follows_reconcile_on_the_rider_rows() {
    assert!(
        !in_scope("trash/_folder.yaml"),
        "the trash root's folder file"
    );
    assert!(
        !in_scope("codex/places/_folder.yaml/x.md"),
        "a middle folder file under codex"
    );
    assert!(
        in_scope("manuscript/a.sync-conflict-xyz.md"),
        "a loose Syncthing name stays a scene"
    );
    assert!(
        in_scope("manuscript/(conflicted copy).md"),
        "a loose Dropbox name stays a scene"
    );
}

#[test]
fn held_opaque_matches_exact_folded_and_hash() {
    let bytes = b"---\ntitle: U\n---\nBody.\n";
    let other = b"---\ntitle: V\n---\nBody.\n";
    let mut opaque = Opaque::new();
    opaque
        .entry("manuscript/ch1/x.md".to_owned())
        .or_default()
        .insert(B3::of(bytes));
    let hash = B3::of(bytes);
    let changed = B3::of(other);
    assert!(
        held_opaque(&opaque, "manuscript/ch1/x.md", &hash),
        "exact match"
    );
    assert!(
        held_opaque(&opaque, "manuscript/CH1/x.md", &hash),
        "folded-directory match"
    );
    assert!(
        !held_opaque(&opaque, "manuscript/ch1/X.md", &hash),
        "file name case differs"
    );
    assert!(
        !held_opaque(&opaque, "manuscript/ch1/x.md", &changed),
        "hash differs"
    );
    assert!(
        !held_opaque(&opaque, "manuscript/CH1/x.md", &changed),
        "hash differs at the fold"
    );
    assert!(
        !held_opaque(&opaque, "manuscript/ch2/x.md", &hash),
        "a key in another directory"
    );
    assert!(
        !held_opaque(&Opaque::new(), "manuscript/ch1/x.md", &hash),
        "an empty set"
    );
}

#[test]
fn the_lenient_line_reads_one_spelling() {
    let block = |inner: &str| format!("---\n{inner}---\nbody\n").into_bytes();
    for (inner, want) in [
        ("id: k7f3q2xd\n", Some("k7f3q2xd")),
        ("id: \"k7f3q2xd\"\n", Some("k7f3q2xd")),
        ("id: 'k7f3q2xd'\n", Some("k7f3q2xd")),
        ("id: k7f3q2xd # mine\n", Some("k7f3q2xd")),
        ("id: \"k7f3q2xd\" # mine\n", Some("k7f3q2xd")),
        ("\"id\": k7f3q2xd\n", Some("k7f3q2xd")),
        ("'id': k7f3q2xd\n", Some("k7f3q2xd")),
        ("title: x\nid: k7f3q2xd\n", Some("k7f3q2xd")),
        ("id:   k7f3q2xd   \n", Some("k7f3q2xd")),
        ("title: x\n", None),
        ("id: k7f3q2xd\nid: other12\n", None),
        ("id: \n", None),
        ("id:\n", None),
        ("id: ch1/scene\n", None),
        ("id: \"k7f3q2xd\n", None),
        ("id : k7f3q2xd\n", None),
        ("  id: k7f3q2xd\n", None),
        ("id: !tagged k7f3q2xd\n", None),
        ("id: &anchor k7f3q2xd\n", None),
        (
            "id: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n",
            None,
        ),
    ] {
        assert_eq!(
            id_line("manuscript/s.md", &block(inner)),
            want.map(str::to_owned),
            "{inner:?}"
        );
    }
    assert_eq!(id_line("manuscript/s.md", b"body\nid: k7f3q2xd\n"), None);
    assert_eq!(id_line("manuscript/s.md", b"---\nid: k7f3q2xd\n"), None);
    assert_eq!(
        id_line("manuscript/s.md", b"---\r\nid: k7f3q2xd\r\n---\r\nbody\r\n"),
        Some("k7f3q2xd".to_owned())
    );
    assert_eq!(
        id_line("manuscript/_folder.yaml", b"order: []\nid: k7f3q2xd\n"),
        Some("k7f3q2xd".to_owned())
    );
    assert_eq!(id_line("manuscript/_folder.yaml", b"order: []\n"), None);
}

#[test]
fn the_parser_model_reads_no_id_for_a_null_word() {
    for word in ["null", "Null", "NULL", "~"] {
        assert_eq!(
            parser_id(format!("id: {word}\n").as_bytes()),
            None,
            "{word:?}"
        );
    }
    assert_eq!(parser_id(b"id: \"null\"\n").as_deref(), Some("null"));
    assert_eq!(parser_id(b"id: true\n").as_deref(), Some("true"));
}

#[test]
fn the_lenient_line_refuses_the_parsers_null_words() {
    let block = |inner: &str| format!("---\n{inner}---\nbody\n").into_bytes();
    for word in ["null", "Null", "NULL", "~"] {
        assert_eq!(
            id_line("manuscript/s.md", &block(&format!("id: {word}\n"))),
            None,
            "{word:?}"
        );
    }
    for (inner, want) in [
        ("id: \"null\"\n", Some("null")),
        ("id: 'null'\n", Some("null")),
        ("id: \"Null\"\n", Some("Null")),
        ("id: 'Null'\n", Some("Null")),
        ("id: \"NULL\"\n", Some("NULL")),
        ("id: 'NULL'\n", Some("NULL")),
        ("id: \"~\"\n", None),
        ("id: '~'\n", None),
    ] {
        assert_eq!(
            id_line("manuscript/s.md", &block(inner)),
            want.map(str::to_owned),
            "{inner:?}"
        );
    }
    for word in [
        "true", "True", "TRUE", "false", "False", "FALSE", "yes", "Yes", "YES", "no", "No", "NO",
        "on", "On", "ON", "off", "Off", "OFF", "y", "Y", "n", "N",
    ] {
        assert_eq!(
            id_line("manuscript/s.md", &block(&format!("id: {word}\n"))),
            Some(word.to_owned()),
            "{word:?}"
        );
    }
}

#[test]
fn the_parser_reads_what_the_line_does_not() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        b"---\nid: !tag k7f3q2xd\n---\nbody\n".to_vec(),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/s.md"),
        IdentOf::Unparseable { ident: None }
    );
    assert_eq!(
        local.get("manuscript/s.md"),
        Some(b"---\nid: !tag k7f3q2xd\n---\nbody\n".as_slice())
    );
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        b"---\nid: &a k7f3q2xd\n---\nbody\n".to_vec(),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/s.md"),
        IdentOf::Unparseable { ident: None }
    );
}

#[test]
fn id_less_files_are_adopted_before_they_report() {
    let mut local = MemLocal::new(config());
    local.write(at(0), "manuscript/s.md", doc(None, "body\n"), Other);
    let view = scan_all(&mut local);
    let id = match ident_of(&view, "manuscript/s.md") {
        IdentOf::Id(id) => id.as_str().to_owned(),
        other => panic!("an adopted id, not {other:?}"),
    };
    let bytes = local.get("manuscript/s.md").expect("the bytes");
    assert_eq!(id_line("manuscript/s.md", bytes), Some(id.clone()));
    assert!(bytes.starts_with(b"---\nid: "));
    let events = local.poll(at(0));
    assert!(
        events.contains(&LocalEvent::Changed {
            path: "manuscript/s.md".to_owned(),
            by: Other,
        }),
        "{events:?}"
    );
    local.write(
        at(0),
        "manuscript/ch1/_folder.yaml",
        b"order: []\n".to_vec(),
        Kalem,
    );
    let view = scan_all(&mut local);
    assert!(matches!(
        ident_of(&view, "manuscript/ch1/_folder.yaml"),
        IdentOf::Id(_)
    ));
    assert!(
        local
            .get("manuscript/ch1/_folder.yaml")
            .expect("the bytes")
            .starts_with(b"id: ")
    );
}

#[test]
fn duplicate_ids_settle_like_reconcile() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/b.md",
        doc(Some("k7f3q2xd"), "b\n"),
        Other,
    );
    local.write(
        at(0),
        "manuscript/a.md",
        doc(Some("k7f3q2xd"), "a\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/a.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    let loser = match ident_of(&view, "manuscript/b.md") {
        IdentOf::Id(id) => id,
        other => panic!("a re-adopted id, not {other:?}"),
    };
    assert_ne!(loser.as_str(), "k7f3q2xd");
    let bytes = local.get("manuscript/b.md").expect("the bytes");
    assert_eq!(
        id_line("manuscript/b.md", bytes),
        Some(loser.as_str().to_owned())
    );
    let mut local = MemLocal::new(config());
    for path in ["manuscript/x-copy.md", "manuscript/x.md"] {
        local.write(at(0), path, doc(Some("k7f3q2xd"), "x\n"), Other);
    }
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/x.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    local.write(
        at(1),
        "manuscript/0.md",
        doc(Some("k7f3q2xd"), "new\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/x.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    assert!(matches!(ident_of(&view, "manuscript/0.md"), IdentOf::Id(_)));
    assert_ne!(
        ident_of(&view, "manuscript/0.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
}

#[test]
fn locked_files_are_never_adopted() {
    let mut local = MemLocal::new(config());
    local.write(at(0), "manuscript/s.md", doc(None, "body\n"), Other);
    local.set_locked("manuscript/s.md", true);
    let view = scan_all(&mut local);
    assert_eq!(ident_of(&view, "manuscript/s.md"), IdentOf::NoId);
    assert_eq!(
        local.get("manuscript/s.md"),
        Some(doc(None, "body\n").as_slice())
    );
    local.write(
        at(1),
        "manuscript/t.md",
        doc(Some("k7f3q2xd"), "t\n"),
        Other,
    );
    local.write(
        at(1),
        "manuscript/u.md",
        doc(Some("k7f3q2xd"), "u\n"),
        Other,
    );
    local.set_locked("manuscript/u.md", true);
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/t.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    assert_eq!(
        ident_of(&view, "manuscript/u.md"),
        IdentOf::Unparseable {
            ident: Some(ident("k7f3q2xd")),
        }
    );
    local.set_locked("manuscript/s.md", false);
    let view = scan_all(&mut local);
    assert!(matches!(ident_of(&view, "manuscript/s.md"), IdentOf::Id(_)));
}

#[test]
fn broken_files_are_kept_or_skipped() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "body\n"),
        Other,
    );
    assert_eq!(
        ident_of(&scan_all(&mut local), "manuscript/s.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    local.write(
        at(1),
        "manuscript/s.md",
        b"---\nid: k7f3q2xd\n\tbroken: yes\n---\nbody\n".to_vec(),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/s.md"),
        IdentOf::Unparseable {
            ident: Some(ident("k7f3q2xd")),
        }
    );
    local.write(
        at(2),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "body\n"),
        Other,
    );
    assert_eq!(
        ident_of(&scan_all(&mut local), "manuscript/s.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    local.write(at(3), "research/note.md", vec![0xff, 0xfe], Other);
    assert_eq!(
        ident_of(&scan_all(&mut local), "research/note.md"),
        IdentOf::Unparseable { ident: None }
    );
    let mut fresh = MemLocal::new(config());
    fresh.write(
        at(0),
        "manuscript/s.md",
        b"---\nid: k7f3q2xd\n\tbroken: yes\n---\nbody\n".to_vec(),
        Other,
    );
    let view = scan_all(&mut fresh);
    assert_eq!(
        ident_of(&view, "manuscript/s.md"),
        IdentOf::Unparseable {
            ident: Some(ident("k7f3q2xd")),
        }
    );
    assert_eq!(
        fresh.get("manuscript/s.md"),
        Some(b"---\nid: k7f3q2xd\n\tbroken: yes\n---\nbody\n".as_slice())
    );
    let mut fresh = MemLocal::new(config());
    fresh.write(
        at(0),
        "manuscript/s.md",
        b"---\n---\nbody\n".to_vec(),
        Other,
    );
    assert!(matches!(
        ident_of(&scan_all(&mut fresh), "manuscript/s.md"),
        IdentOf::Id(_)
    ));
    let mut fresh = MemLocal::new(config());
    fresh.write(
        at(0),
        "manuscript/s.md",
        b"---\nid: k7f3q2xd\n".to_vec(),
        Other,
    );
    let view = scan_all(&mut fresh);
    assert!(matches!(ident_of(&view, "manuscript/s.md"), IdentOf::Id(_)));
}

#[test]
fn received_opaque_files_stay_plain_from_open_on() {
    let mut local = MemLocal::new(config());
    let bytes = doc(None, "opaque\n");
    local.write(at(0), "manuscript/s.md", bytes.clone(), Other);
    let mut opaque = Opaque::new();
    opaque.insert(
        "manuscript/s.md".to_owned(),
        BTreeSet::from([B3::of(&bytes)]),
    );
    let view = scan(&mut local, Scope::All, opaque.clone());
    assert_eq!(ident_of(&view, "manuscript/s.md"), IdentOf::NoId);
    assert_eq!(local.get("manuscript/s.md"), Some(bytes.as_slice()));
    let changed = doc(None, "opaque, edited\n");
    local.write(at(1), "manuscript/s.md", changed, Other);
    let view = scan(&mut local, Scope::All, opaque);
    assert!(matches!(ident_of(&view, "manuscript/s.md"), IdentOf::Id(_)));
}

#[test]
fn reconcile_logs_each_adoption_with_the_bytes_before() {
    let mut local = MemLocal::new(config());
    let bytes = doc(
        None, "opaque
",
    );
    local.write(at(0), "manuscript/s.md", bytes.clone(), Other);
    let mut opaque = Opaque::new();
    opaque.insert(
        "manuscript/s.md".to_owned(),
        BTreeSet::from([B3::of(&bytes)]),
    );
    scan(&mut local, Scope::All, opaque.clone());
    assert!(local.take_adoptions().is_empty());
    let changed = doc(
        None,
        "opaque, edited
",
    );
    local.write(at(1), "manuscript/s.md", changed.clone(), Other);
    scan(&mut local, Scope::All, opaque);
    let taken = local.take_adoptions();
    assert_eq!(taken.len(), 1, "one adoption is taken");
    assert_eq!(taken[0].path, "manuscript/s.md");
    assert_eq!(taken[0].before, B3::of(&changed));
    assert!(local.take_adoptions().is_empty());
}

#[test]
fn the_hook_reports_origins_late_and_sometimes_dropped() {
    let mut local = MemLocal::new(config());
    local.write(
        at(1000),
        "manuscript/a.md",
        doc(Some("aaaabbbb"), "a\n"),
        Kalem,
    );
    local.write(
        at(1000),
        "manuscript/b.md",
        doc(Some("ccccdddd"), "b\n"),
        Other,
    );
    assert_eq!(
        local.poll(at(1000)),
        vec![LocalEvent::Changed {
            path: "manuscript/a.md".to_owned(),
            by: Kalem,
        }]
    );
    assert_eq!(local.poll(at(1299)), vec![]);
    let events = local.poll(at(1300));
    assert!(
        events.len() <= 1,
        "the watcher drops, it never duplicates: {events:?}"
    );
    assert!(
        events
            .iter()
            .all(|event| matches!(event, LocalEvent::Changed { by: Other, .. }))
    );
    let mut first = MemLocal::new(config());
    let mut second = MemLocal::new(config());
    for i in 0..64u64 {
        let path = format!("manuscript/w{i:02}.md");
        first.write(at(i), &path, doc(None, "w\n"), Other);
        second.write(at(i), &path, doc(None, "w\n"), Other);
    }
    let a = first.poll(at(100_000));
    let b = second.poll(at(100_000));
    assert_eq!(a, b);
    assert!(!a.is_empty() && a.len() < 64, "some drop: {}", a.len());
    let mut local = MemLocal::new(config());
    local.write(at(0), ".kalem/stats/x.csv", b"n\n".to_vec(), Other);
    local.write(at(0), ".kalem/stats/y.csv", b"n\n".to_vec(), Kalem);
    assert_eq!(
        local.poll(at(10_000)),
        vec![LocalEvent::Changed {
            path: ".kalem/stats/y.csv".to_owned(),
            by: Kalem,
        }]
    );
}

#[test]
fn a_dead_hook_resubscribes_with_a_fresh_queue() {
    let mut local = MemLocal::new(config());
    local.write(at(0), "manuscript/a.md", doc(None, "a\n"), Other);
    local.kill_hook();
    local.write(at(100), "manuscript/b.md", doc(None, "b\n"), Kalem);
    assert_eq!(local.poll(at(10_000)), vec![LocalEvent::HookDead]);
    assert_eq!(local.poll(at(10_000)), vec![]);
    local.write(at(20_000), "manuscript/c.md", doc(None, "c\n"), Kalem);
    assert_eq!(
        local.poll(at(20_000)),
        vec![LocalEvent::Changed {
            path: "manuscript/c.md".to_owned(),
            by: Kalem,
        }]
    );
}

#[test]
fn kalems_side_writes_touch_and_notify() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/ch1/_folder.yaml",
        b"order: []\n".to_vec(),
        Kalem,
    );
    let before = local
        .get("manuscript/ch1/_folder.yaml")
        .expect("the file")
        .to_vec();
    local.binder_touch(at(100), "manuscript/ch1");
    let after = local
        .get("manuscript/ch1/_folder.yaml")
        .expect("the file")
        .to_vec();
    assert_ne!(before, after);
    assert_eq!(
        local.poll(at(100)),
        vec![
            LocalEvent::Changed {
                path: "manuscript/ch1/_folder.yaml".to_owned(),
                by: Kalem,
            },
            LocalEvent::Changed {
                path: "manuscript/ch1/_folder.yaml".to_owned(),
                by: Kalem,
            },
        ]
    );
    local.binder_touch(at(200), "manuscript/ch2");
    let view = scan_all(&mut local);
    assert!(matches!(
        ident_of(&view, "manuscript/ch2/_folder.yaml"),
        IdentOf::Id(_)
    ));
    local.stats_tick(at(300));
    local.stats_tick(at(301));
    assert_eq!(
        local.get(".kalem/stats/sim.csv"),
        Some(b"n,kind\nedit,1\nedit,2\n".as_slice())
    );
    let view = scan_all(&mut local);
    assert_eq!(ident_of(&view, ".kalem/stats/sim.csv"), IdentOf::Out);
    assert!(local.poll(at(301)).iter().any(|event| event
        == &LocalEvent::Changed {
            path: ".kalem/stats/sim.csv".to_owned(),
            by: Kalem,
        }));
}

#[test]
fn a_restore_lands_in_the_live_directory() {
    let mut local = MemLocal::new(config());
    local.write(at(0), "manuscript/CH1/a.md", doc(None, "a\n"), Kalem);
    local.write(at(0), "manuscript/CH1/b.md", doc(None, "b\n"), Kalem);
    local.write(at(0), "manuscript/ch1/c.md", doc(None, "c\n"), Kalem);
    assert_eq!(
        local.live_dir_for_restore("manuscript/ch1"),
        Some("manuscript/CH1".to_owned())
    );
    let mut tied = MemLocal::new(config());
    tied.write(at(0), "manuscript/ch1/a.md", doc(None, "a\n"), Kalem);
    tied.write(at(0), "manuscript/CH1/b.md", doc(None, "b\n"), Kalem);
    assert_eq!(
        tied.live_dir_for_restore("manuscript/ch1"),
        Some("manuscript/CH1".to_owned())
    );
    assert_eq!(local.live_dir_for_restore("manuscript/ch9"), None);
}

#[test]
fn stashes_list_by_key_and_ignore_strangers() {
    let mut local = MemLocal::new(config());
    let id = "a".repeat(26);
    local.write(
        at(0),
        &format!(".kalem/kept/stash/{id}"),
        b"stashed\n".to_vec(),
        Other,
    );
    local.write(at(0), ".kalem/kept/stash/not-a-key", b"x\n".to_vec(), Other);
    local.write(
        at(0),
        ".kalem/kept/old/manuscript/a.md",
        b"old\n".to_vec(),
        Other,
    );
    let view = scan_all(&mut local);
    let key = Key::parse(&format!("f/{id}")).expect("a stash key");
    assert_eq!(view.stashes.len(), 1);
    assert_eq!(view.stashes.get(&key), Some(&B3::of(b"stashed\n")));
    assert!(
        view.files
            .keys()
            .all(|path| !path.starts_with(".kalem/kept/"))
    );
}

#[test]
fn a_torn_scan_finds_files_unreadable_once() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "body\n"),
        Other,
    );
    assert_eq!(
        ident_of(&scan_all(&mut local), "manuscript/s.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    local.arm_torn(&["manuscript/s.md".to_owned()]);
    let view = scan_all(&mut local);
    let entry = view.files.get("manuscript/s.md").expect("the file");
    assert_eq!(entry.blake3, None);
    assert_eq!(entry.size, doc(Some("k7f3q2xd"), "body\n").len() as u64);
    assert_eq!(
        entry.ident,
        IdentOf::Unparseable {
            ident: Some(ident("k7f3q2xd")),
        }
    );
    assert!(view.complete);
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/s.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    assert!(view.files["manuscript/s.md"].blake3.is_some());
}

#[test]
fn touched_scopes_report_touched_plus_changed() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/a.md",
        doc(Some("aaaabbbb"), "a\n"),
        Other,
    );
    local.write(
        at(0),
        "manuscript/b.md",
        doc(Some("ccccdddd"), "b\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(view.files.len(), 2);
    let view = scan(&mut local, Scope::Touched(BTreeSet::new()), Opaque::new());
    assert!(view.files.is_empty());
    local.write(at(1), "manuscript/c.md", doc(None, "c\n"), Other);
    let view = scan(
        &mut local,
        Scope::Touched(BTreeSet::from(["manuscript/a.md".to_owned()])),
        Opaque::new(),
    );
    assert!(view.files.contains_key("manuscript/a.md"));
    assert!(view.files.contains_key("manuscript/c.md"));
    assert!(!view.files.contains_key("manuscript/b.md"));
    assert!(matches!(ident_of(&view, "manuscript/c.md"), IdentOf::Id(_)));
    let view = scan(&mut local, Scope::Touched(BTreeSet::new()), Opaque::new());
    assert!(view.files.is_empty());
    assert!(view.complete);
    assert_eq!(view.project_id, Some("book1".to_owned()));
    assert!(!view.case_insensitive);
}

#[test]
fn applies_write_rename_remove_and_copy() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "old\n"),
        Other,
    );
    let _ = scan_all(&mut local);
    let _ = local.poll(at(1000));
    let old = B3::of(&doc(Some("k7f3q2xd"), "old\n"));
    let new_bytes = doc(Some("k7f3q2xd"), "new\n");
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![
            Op::Write {
                path: "manuscript/n.md".to_owned(),
                bytes: Body::inline(new_bytes.clone()),
                expect: E::Absent,
            },
            Op::Write {
                path: "manuscript/s.md".to_owned(),
                bytes: Body::inline(new_bytes.clone()),
                expect: E::Is(old),
            },
        ],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(outcomes.len(), 2);
            assert_eq!(outcomes[0], Outcome::Done(Some(B3::of(&new_bytes))));
            assert_eq!(outcomes[1], Outcome::Done(Some(B3::of(&new_bytes))));
        }
        other => panic!("applied outcomes, not {other:?}"),
    }
    assert_eq!(local.checkpoint_count(), 1);
    let stale = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![
            Op::Write {
                path: "manuscript/n.md".to_owned(),
                bytes: Body::inline(b"x".to_vec()),
                expect: E::Absent,
            },
            Op::Write {
                path: "manuscript/s.md".to_owned(),
                bytes: Body::inline(b"x".to_vec()),
                expect: E::Is(old),
            },
            Op::Write {
                path: "manuscript/missing.md".to_owned(),
                bytes: Body::inline(b"x".to_vec()),
                expect: E::Is(old),
            },
        ],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(stale)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(outcomes[0], Outcome::Stale(Some(B3::of(&new_bytes))));
            assert_eq!(outcomes[1], Outcome::Stale(Some(B3::of(&new_bytes))));
            assert_eq!(outcomes[2], Outcome::Stale(None));
        }
        other => panic!("stale outcomes, not {other:?}"),
    }
    assert_eq!(local.checkpoint_count(), 1);
    let renamed = B3::of(&new_bytes);
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![
            Op::Rename {
                from: "manuscript/n.md".to_owned(),
                to: "manuscript/r.md".to_owned(),
                expect: renamed,
            },
            Op::Remove {
                path: "manuscript/s.md".to_owned(),
                expect: renamed,
                proof: TombProof::new(&proof_key()),
            },
        ],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(
                outcomes,
                vec![Outcome::Done(Some(renamed)), Outcome::Done(None)]
            );
        }
        other => panic!("applied outcomes, not {other:?}"),
    }
    assert_eq!(local.get("manuscript/r.md"), Some(new_bytes.as_slice()));
    assert_eq!(local.get("manuscript/s.md"), None);
    assert!(local.list_prefix(".kalem/kept/").is_empty());
    let copy = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![Op::Copy {
            original: "manuscript/r.md".to_owned(),
            bytes: Body::inline(b"theirs\n".to_vec()),
            secs: 1793,
            origin: crate::local::CopyOrigin::OtherClash,
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(copy)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(outcomes, vec![Outcome::Done(Some(B3::of(b"theirs\n")))]);
        }
        other => panic!("a copy outcome, not {other:?}"),
    }
    let copies = local.list_prefix(".kalem/conflicts/");
    assert_eq!(copies.len(), 2);
    assert!(
        copies
            .iter()
            .any(|path| path.ends_with("r.kalem-sync.1793.theirs.md"))
    );
    assert!(copies.iter().any(|path| path.ends_with(".json")));
    let copy = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![Op::Copy {
            original: "manuscript/r.md".to_owned(),
            bytes: Body::inline(b"theirs\n".to_vec()),
            secs: 1793,
            origin: crate::local::CopyOrigin::OtherClash,
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(copy)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(outcomes, vec![Outcome::Done(Some(B3::of(b"theirs\n")))]);
        }
        other => panic!("a copy outcome, not {other:?}"),
    }
    assert_eq!(local.list_prefix(".kalem/conflicts/").len(), 2);
    assert_eq!(local.checkpoint_count(), 2);
    assert_eq!(local.poll(at(2000)).len(), 0);
}

#[test]
fn applies_fail_locked_and_occupied() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "s\n"),
        Other,
    );
    local.write(
        at(0),
        "manuscript/t.md",
        doc(Some("eeeffffg"), "t\n"),
        Other,
    );
    local.set_locked("manuscript/s.md", true);
    let locked = B3::of(&doc(Some("k7f3q2xd"), "s\n"));
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![
            Op::Write {
                path: "manuscript/s.md".to_owned(),
                bytes: Body::inline(b"x".to_vec()),
                expect: E::Is(locked),
            },
            Op::Rename {
                from: "manuscript/s.md".to_owned(),
                to: "manuscript/u.md".to_owned(),
                expect: locked,
            },
            Op::Remove {
                path: "manuscript/s.md".to_owned(),
                expect: locked,
                proof: TombProof::new(&proof_key()),
            },
            Op::Rename {
                from: "manuscript/t.md".to_owned(),
                to: "manuscript/s.md".to_owned(),
                expect: B3::of(&doc(Some("eeeffffg"), "t\n")),
            },
        ],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(
                outcomes,
                vec![
                    Outcome::Failed(LocalFail::Locked),
                    Outcome::Failed(LocalFail::Locked),
                    Outcome::Failed(LocalFail::Locked),
                    Outcome::Failed(LocalFail::TargetOccupied),
                ]
            );
        }
        other => panic!("failed outcomes, not {other:?}"),
    }
}

#[test]
fn removes_keep_what_no_checkpoint_holds() {
    let mut cfg = config();
    cfg.history = false;
    let mut local = MemLocal::new(cfg);
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "s\n"),
        Other,
    );
    let hash = B3::of(&doc(Some("k7f3q2xd"), "s\n"));
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![Op::Remove {
            path: "manuscript/s.md".to_owned(),
            expect: hash,
            proof: TombProof::new(&proof_key()),
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => assert_eq!(outcomes, vec![Outcome::Done(None)]),
        other => panic!("a kept outcome, not {other:?}"),
    }
    let kept = local.list_prefix(".kalem/kept/");
    assert_eq!(kept.len(), 1);
    assert!(kept[0].ends_with("/manuscript/s.md"));
    assert_eq!(
        local.get(&kept[0]),
        Some(doc(Some("k7f3q2xd"), "s\n").as_slice())
    );
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "s\n"),
        Other,
    );
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![Op::Remove {
            path: "manuscript/s.md".to_owned(),
            expect: hash,
            proof: TombProof::new(&proof_key()),
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => assert_eq!(outcomes, vec![Outcome::Done(None)]),
        other => panic!("a kept outcome, not {other:?}"),
    }
    assert_eq!(local.list_prefix(".kalem/kept/").len(), 1);
    let mut local = MemLocal::new(config());
    let big = vec![b'x'; 20_000_001];
    local.write(at(0), "research/big.bin", big.clone(), Other);
    local.write(at(0), ".kalem/cache/x", b"cache\n".to_vec(), Other);
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![
            Op::Remove {
                path: "research/big.bin".to_owned(),
                expect: B3::of(&big),
                proof: TombProof::new(&proof_key()),
            },
            Op::Remove {
                path: ".kalem/cache/x".to_owned(),
                expect: B3::of(b"cache\n"),
                proof: TombProof::new(&proof_key()),
            },
        ],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(_)) => {}
        other => panic!("kept outcomes, not {other:?}"),
    }
    assert_eq!(local.list_prefix(".kalem/kept/").len(), 2);
}

#[test]
fn the_previous_scan_stays_in_step_with_applies() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/a.md",
        doc(Some("k7f3q2xd"), "a\n"),
        Other,
    );
    local.write(
        at(0),
        "manuscript/b.md",
        doc(Some("eeeffffg"), "b\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/a.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    let hash = B3::of(&doc(Some("k7f3q2xd"), "a\n"));
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![Op::Rename {
            from: "manuscript/a.md".to_owned(),
            to: "manuscript/z.md".to_owned(),
            expect: hash,
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(_)) => {}
        other => panic!("a renamed outcome, not {other:?}"),
    }
    local.write(
        at(1),
        "manuscript/a.md",
        doc(Some("k7f3q2xd"), "new\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/z.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    assert_ne!(
        ident_of(&view, "manuscript/a.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    let gone = B3::of(&doc(Some("eeeffffg"), "b\n"));
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![Op::Remove {
            path: "manuscript/b.md".to_owned(),
            expect: gone,
            proof: TombProof::new(&proof_key()),
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(_)) => {}
        other => panic!("a removed outcome, not {other:?}"),
    }
    local.write(
        at(2),
        "manuscript/b.md",
        doc(Some("eeeffffg"), "back\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/b.md"),
        IdentOf::Id(ident("eeeffffg"))
    );
}

#[test]
fn a_case_insensitive_disk_keeps_its_spellings() {
    let mut cfg = config();
    cfg.case_insensitive = true;
    let mut local = MemLocal::new(cfg);
    local.write(at(0), "CH1/scene.md", doc(Some("aaaabbbb"), "a\n"), Other);
    local.write(at(1), "ch1/other.md", doc(Some("ccccdddd"), "b\n"), Other);
    assert!(local.get("CH1/other.md").is_some());
    assert_eq!(local.get("ch1/other.md"), None);
    local.rename(at(2), "CH1/other.md", "ch1/renamed.md", Other);
    assert!(local.get("CH1/renamed.md").is_some());
    let bytes = doc(Some("eeeeffff"), "c\n");
    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![Op::Write {
            path: "cH1/applied.md".to_owned(),
            bytes: Body::inline(bytes.clone()),
            expect: E::Absent,
        }],
        opaque: Opaque::new(),
    };
    match local.exec(&LocalOp::Apply(batch)) {
        Ok(LocalReply::Applied(outcomes)) => {
            assert_eq!(outcomes, vec![Outcome::Done(Some(B3::of(&bytes)))]);
        }
        other => panic!("an applied outcome, not {other:?}"),
    }
    assert_eq!(local.get("CH1/applied.md"), Some(bytes.as_slice()));
    local.rename_folder(at(3), "CH1", "Ch1", Other);
    assert!(local.get("Ch1/scene.md").is_some());
    assert_eq!(local.get("CH1/scene.md"), None);
    let view = scan_all(&mut local);
    assert!(view.case_insensitive);
    assert!(view.files.contains_key("Ch1/scene.md"));
    let mut local = MemLocal::new(config());
    local.write(at(0), "CH1/scene.md", doc(Some("aaaabbbb"), "a\n"), Other);
    local.write(at(1), "ch1/other.md", doc(Some("ccccdddd"), "b\n"), Other);
    assert!(local.get("ch1/other.md").is_some());
}

#[test]
fn a_command_folder_rename_takes_a_free_name_beside_a_stayer() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/CH1/scene0.md",
        doc(Some("aaaabbbb"), "stayer\n"),
        Kalem,
    );
    local.write(
        at(1),
        "manuscript/ch1/scene0.md",
        doc(Some("ccccdddd"), "mover\n"),
        Other,
    );
    local.rename_folder(at(2), "manuscript/ch1", "manuscript/CH1", Kalem);
    assert_eq!(
        local.get("manuscript/CH1/scene0.md"),
        Some(doc(Some("aaaabbbb"), "stayer\n").as_slice())
    );
    assert_eq!(
        local.get("manuscript/CH1/scene0-2.md"),
        Some(doc(Some("ccccdddd"), "mover\n").as_slice())
    );
    assert_eq!(local.get("manuscript/ch1/scene0.md"), None);
}

#[test]
fn another_programs_folder_rename_replaces_the_stayer() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/CH1/scene0.md",
        doc(Some("aaaabbbb"), "stayer\n"),
        Kalem,
    );
    local.write(
        at(1),
        "manuscript/ch1/scene0.md",
        doc(Some("ccccdddd"), "mover\n"),
        Other,
    );
    local.rename_folder(at(2), "manuscript/ch1", "manuscript/CH1", Other);
    assert_eq!(
        local.get("manuscript/CH1/scene0.md"),
        Some(doc(Some("ccccdddd"), "mover\n").as_slice())
    );
    assert_eq!(local.get("manuscript/CH1/scene0-2.md"), None);
}

#[test]
fn onedrive_lookalikes_report_as_second_scenes() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/rooftop.md",
        doc(Some("k7f3q2xd"), "mine\n"),
        Other,
    );
    let copy = "manuscript/rooftop-DESKTOP-AB12CD3.md";
    local.write(at(0), copy, doc(Some("k7f3q2xd"), "theirs\n"), Other);
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/rooftop.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    let adopted = match ident_of(&view, copy) {
        IdentOf::Id(id) => id,
        other => panic!("a second scene, not {other:?}"),
    };
    assert_ne!(adopted.as_str(), "k7f3q2xd");
    let bytes = local.get(copy).expect("the bytes");
    assert_eq!(id_line(copy, bytes), Some(adopted.as_str().to_owned()));
    local.write(at(1), copy, doc(Some("eeeffffg"), "theirs\n"), Other);
    let view = scan_all(&mut local);
    assert_eq!(ident_of(&view, copy), IdentOf::Id(ident("eeeffffg")));
}

#[test]
fn syncthing_and_dropbox_copies_still_stay_out() {
    let mut local = MemLocal::new(config());
    let sync = "manuscript/a.sync-conflict-20260101-010101.md";
    let drop = "manuscript/x (Kai's conflicted copy 2026).md";
    local.write(at(0), sync, doc(Some("k7f3q2xd"), "sync\n"), Other);
    local.write(at(0), drop, doc(Some("eeeffffg"), "drop\n"), Other);
    let view = scan_all(&mut local);
    assert_eq!(ident_of(&view, sync), IdentOf::Out);
    assert_eq!(ident_of(&view, drop), IdentOf::Out);
}

#[test]
fn reads_answer_per_path_and_reopens_keep_the_disk() {
    let mut local = MemLocal::new(config());
    local.write(
        at(0),
        "manuscript/s.md",
        doc(Some("k7f3q2xd"), "s\n"),
        Other,
    );
    local.set_locked("manuscript/s.md", true);
    match local.exec(&LocalOp::Read(vec![
        "manuscript/s.md".to_owned(),
        "manuscript/missing.md".to_owned(),
    ])) {
        Ok(LocalReply::Read(files)) => {
            assert_eq!(files.len(), 2);
            assert_eq!(files[0].path, "manuscript/s.md");
            assert_eq!(
                files[0].bytes.as_ref().map(|body| body.bytes().to_vec()),
                Some(doc(Some("k7f3q2xd"), "s\n"))
            );
            assert_eq!(files[1].bytes, None);
        }
        other => panic!("read bytes, not {other:?}"),
    }
    local.set_locked("manuscript/s.md", false);
    local.write(
        at(1),
        "manuscript/a.md",
        doc(Some("k7f3q2xd"), "a\n"),
        Other,
    );
    let view = scan_all(&mut local);
    assert_eq!(
        ident_of(&view, "manuscript/a.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    let mut local = local.reopen();
    let view = scan(&mut local, Scope::Touched(BTreeSet::new()), Opaque::new());
    assert!(!view.files.is_empty());
    assert_eq!(
        ident_of(&view, "manuscript/a.md"),
        IdentOf::Id(ident("k7f3q2xd"))
    );
    let loser = match ident_of(&view, "manuscript/s.md") {
        IdentOf::Id(id) => id.as_str().to_owned(),
        other => panic!("a kept re-ID, not {other:?}"),
    };
    assert_ne!(loser, "k7f3q2xd");
    assert_eq!(
        id_line(
            "manuscript/s.md",
            local.get("manuscript/s.md").expect("the bytes")
        ),
        Some(loser)
    );
}
