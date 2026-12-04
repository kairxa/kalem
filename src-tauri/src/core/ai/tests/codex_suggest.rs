use serde_json::json;

use super::kit::*;
use crate::core::ai::codex_suggest;
use crate::core::ai::memfile;
use crate::core::ai::model::*;
use crate::core::ai::tasks;
use crate::core::fs::StdFs;
use crate::core::tests::{copy_fixture, open, put};

fn kit() -> Kit {
    let (tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "codex/characters/Mara Kisaragi.md",
        "---\nid: m4ta8ke1\ntitle: Mara Kisaragi\nkind: character\naliases: [Mara, { text: Kisa, disabled: true }]\n---\n",
    );
    put(
        &root,
        "codex/places/Gambir Station.md",
        "---\nid: g4mb1rst\ntitle: Gambir Station\nkind: place\naliases: [Gambir]\n---\n",
    );
    let p = open(&root);
    let k = Kit::with(tmp, root, p);
    let mem = |id: &str, fresh: bool, who: &[&str], place: &[&str]| {
        let mut m = k.memory(id, "s", who, fresh);
        m.place = place
            .iter()
            .map(|n| AiMemoryRef {
                id: None,
                name: Some(n.to_string()),
            })
            .collect();
        std::fs::write(memfile::file_path(&k.root, id), memfile::to_bytes(&m)).unwrap();
    };
    mem(
        STASIUN,
        true,
        &["Pak Darto", "Kisa", "Mara"],
        &["Gambir", "Café Mélancolie"],
    );
    mem(ROOFTOP, true, &["pak darto", "Bu Siti"], &["Gang Kelinci"]);
    mem(
        CAFE,
        false,
        &["PAK DARTO", "Kisa"],
        &["gang kelinci", "Gambir"],
    );
    mem(
        EKI,
        true,
        &["Bu Siti", "Hiro"],
        &["Cafe\u{301} Me\u{301}lancolie"],
    );
    k
}

fn candidates(k: &Kit) -> Vec<AiCodexCandidate> {
    let b = k.book();
    let (_, all) = tasks::memories(&StdFs, &k.root, &b);
    codex_suggest::candidates(&b, &all, &codex_suggest::dismissed(&StdFs, &k.root))
}

#[test]
fn the_exact_candidates_with_no_request() {
    let k = kit();
    let got = candidates(&k);
    let names: Vec<(&str, u32)> = got.iter().map(|c| (c.name.as_str(), c.scenes)).collect();
    assert_eq!(
        names,
        [
            ("Pak Darto", 3),
            ("Bu Siti", 2),
            ("Café Mélancolie", 2),
            ("Gang Kelinci", 2)
        ]
    );
    assert!(unicode_normalization::is_nfc(&got[2].name));
    assert!(got[0].snippet.starts_with("Hujan mengguyur atap peron."));
    assert!(!got[0].snippet.contains("{>>"));
    assert!(got[0].snippet.chars().count() <= codex_suggest::SNIPPET);
    assert_eq!(k.chats().len(), 0);
    let e = k.estimate(&Kit::ollama(), &AiTask::Codex {});
    assert_eq!((e.requests, e.memory_needed), (1, false));
    assert_eq!(k.chats().len(), 0);
}

#[test]
fn snippets_center_on_the_name() {
    let body = format!(
        "{} Pak Darto menjaga pintu. {}",
        "a ".repeat(100),
        "b ".repeat(100)
    );
    let s = codex_suggest::snippet(&body, "pak darto");
    assert!(s.contains("Pak Darto menjaga pintu."));
    assert!(s.chars().count() <= 160);
    assert!(s.starts_with("…a a"));
    assert!(s.ends_with("b…"));
}

#[test]
fn snippets_cut_between_words() {
    let body = format!(
        "{}Pak Darto {}",
        "lanterns ".repeat(20),
        "drifting ".repeat(30)
    );
    let s = codex_suggest::snippet(&body, "pak darto");
    assert!(s.chars().count() <= 160);
    assert!(s.starts_with('…') && s.ends_with('…'));
    let words: Vec<&str> = s.trim_matches('…').split(' ').collect();
    assert!(
        words
            .iter()
            .all(|w| ["lanterns", "drifting", "Pak", "Darto"].contains(w)),
        "{s}"
    );
    assert_eq!(
        codex_suggest::snippet("Pak Darto waits.", "pak darto"),
        "Pak Darto waits."
    );
}

#[test]
fn dismissals_persist_and_survive_a_memory_clear() {
    let k = kit();
    codex_suggest::dismiss(
        &StdFs,
        &k.root,
        &["BU SITI".into(), "Cafe\u{301} Me\u{301}lancolie".into()],
    )
    .unwrap();
    let file = std::fs::read_to_string(codex_suggest::dismissed_path(&k.root)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(v, json!({"v": 1, "names": ["bu siti", "café mélancolie"]}));
    let names: Vec<String> = candidates(&k).into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["Pak Darto", "Gang Kelinci"]);
    let k2_names: Vec<String> = codex_suggest::dismissed(&StdFs, &k.root)
        .into_iter()
        .collect();
    assert_eq!(k2_names, ["bu siti", "café mélancolie"]);
    let b = k.book();
    let st = k.t.ai.memory_clear(&b, &k.root).unwrap();
    assert_eq!(st.built, 0);
    assert!(codex_suggest::dismissed_path(&k.root).exists());
    assert!(!memfile::scenes_dir(&k.root).exists());
    assert_eq!(
        codex_suggest::dismissed(&StdFs, &k.root).len(),
        2,
        "kept by the clear"
    );
    let e = k.estimate(&Kit::ollama(), &AiTask::Codex {});
    assert!(e.memory_needed);
    assert_eq!(e.reason, Some(AiTaskBlock::NoMemory));
}

#[test]
fn the_tasks_ideas_are_validated() {
    let k = kit();
    k.replies(&[r#"[
        {"name": "pak darto", "kind": "character", "of": null},
        {"name": "Gang Kelinci", "kind": "place", "of": "Gambir"},
        {"name": "Hiro", "kind": "character", "of": null},
        {"name": "Bu Siti", "kind": "character", "of": "nope0000"}
    ]"#]);
    let a = k.run(&Kit::ollama(), &AiTask::Codex {});
    assert_eq!(a.state, AiTaskState::Done);
    assert_eq!(
        a.unreadable, 2,
        "a name that isn't a candidate, an unknown `of`"
    );
    let Some(AiTaskResult::Codex { ideas }) = a.result else {
        panic!()
    };
    assert_eq!(
        ideas,
        [
            AiCodexIdea {
                name: "Pak Darto".into(),
                kind: crate::core::model::CodexKind::Character,
                of: None
            },
            AiCodexIdea {
                name: "Gang Kelinci".into(),
                kind: crate::core::model::CodexKind::Place,
                of: Some("g4mb1rst".into())
            }
        ]
    );
    let input = sent(&k.chats()[0]).2;
    assert!(input.starts_with("Pak Darto\t3\t"));
    assert_eq!(input.lines().count(), 4);
}
