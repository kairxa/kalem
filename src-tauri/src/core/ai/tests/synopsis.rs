use super::kit::*;
use crate::core::ai::model::*;
use crate::core::ai::reply;

#[test]
fn a_folder_sends_synopsis_else_fresh_summary_else_text() {
    let k = Kit::new();
    k.memory(ROOFTOP, "On the rooftop Kai says goodbye.", &[], true);
    k.memory(CAFE, "An old summary of the café.", &[], false);
    k.memory(EKI, "The last train leaves.", &[], true);
    let o = Kit::ollama();
    k.replies(&["a", "b", "c"]);
    let a = k.run(&o, &synopsis(&[KEDATANGAN, DEPARTURE, "mnscrpt1"]));
    assert_eq!(a.state, AiTaskState::Done);
    let inputs: Vec<String> = k.chats().iter().map(|r| sent(r).2).collect();
    assert_eq!(
        inputs,
        [
            "Folder: Manuscript\n\n## Bab 1: Kedatangan\nMara pulang ke Jakarta.\n\n\
             ## Café Mélancolie\nLe café était presque vide. Mara ordered a kopi tubruk anyway.\n\n\
             ## 駅のホーム\nThe last train leaves.\n\n",
            "Folder: Bab 1: Kedatangan\n\n## Stasiun Gambir\nMara menunggu kereta terakhir. Kai tidak datang.\n\n\
             ## The Rooftop\nOn the rooftop Kai says goodbye.\n\n",
            "Folder: Departure\n\n## Café Mélancolie\nLe café était presque vide. Mara ordered a kopi tubruk anyway.\n\n\
             ## 駅のホーム\nThe last train leaves.\n\n",
        ]
    );
    let Some(AiTaskResult::Synopsis { items }) = a.result else {
        panic!()
    };
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["mnscrpt1", KEDATANGAN, DEPARTURE]);
    assert_eq!(items[1].current.as_deref(), Some("Mara pulang ke Jakarta."));
    assert_eq!(items[2].current, None);
    let e = k.estimate(&o, &synopsis(&[STASIUN]));
    use AiSend::*;
    assert_eq!(e.sends, [SceneTitles, SceneText]);
    assert_eq!(
        k.estimate(&o, &synopsis(&[DEPARTURE])).sends,
        [SceneTitles, SceneText, Synopses]
    );
}

#[test]
fn the_reply_is_one_paragraph_cut_on_a_word() {
    let k = Kit::new();
    let o = Kit::ollama();
    let long = "Mara menunggu kereta terakhir di Gambir sementara hujan turun. ".repeat(12);
    k.replies(&[&format!("Mara waits.\n\n  Kai never\ncomes.\n\n{long}")]);
    let a = k.run(&o, &synopsis(&[STASIUN]));
    let Some(AiTaskResult::Synopsis { items }) = a.result else {
        panic!("{a:?}")
    };
    let t = &items[0].text;
    assert!(!t.contains('\n'));
    assert!(t.starts_with("Mara waits. Kai never comes. Mara"));
    let n = t.chars().count();
    assert!((400..=600).contains(&n), "{n}");
    assert!(!t.ends_with(' '));
    let full = reply::synopsis(&format!("x {long}")).unwrap();
    assert!(full.chars().count() <= 600);
    let cjk = "駅".repeat(700);
    assert_eq!(reply::synopsis(&cjk).unwrap().chars().count(), 600);
}
