use proptest::prelude::*;

use crate::core::project::Project;
use crate::core::project::frontmatter::split;
use crate::core::store::hash;

fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-zA-Z0-9 ,.!?'\"*_#>`-]{0,40}",
        "[éèōūñçÉ àäöü ]{0,12}",
        "[駅のホーム雨東京星空、。「」]{0,12}",
        Just("{++added++} {--gone--} {~~old~>new~~}".to_string()),
        Just("{==mark==}{>>comment<<}".to_string()),
        Just("[^1]: a footnote".to_string()),
        Just("---".to_string()),
        Just(String::new()),
    ]
}

fn frontmatter(nl: &'static str) -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just(format!("---{nl}---{nl}")),
        Just(format!("---{nl}id: abcdefgh{nl}---{nl}")),
        Just(format!(
            "---{nl}id: abcdefgh{nl}title: 駅 # note{nl}keywords: [a, b]{nl}---{nl}"
        )),
        Just(format!("---{nl}title: Tanpa id{nl}---{nl}")),
    ]
}

fn doc() -> impl Strategy<Value = (String, String)> {
    prop_oneof![Just("\n"), Just("\r\n")].prop_flat_map(|nl| {
        let body =
            (prop::collection::vec(line(), 0..12), any::<bool>()).prop_map(move |(lines, end)| {
                let mut b = lines.join(nl);
                if end && !b.is_empty() {
                    b.push_str(nl);
                }
                b
            });
        (frontmatter(nl), body)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn frontmatter_without_a_final_newline_survives_saves(
        nl in prop_oneof![Just("\n"), Just("\r\n")],
        close in prop_oneof![Just("---"), Just("...")],
        (_, body) in doc(),
    ) {
        prop_assume!(!body.is_empty());
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("p");
        Project::create(&root, "No newline").unwrap().close().unwrap();
        let path = root.join("manuscript/doc.md");
        std::fs::write(&path, format!("---{nl}id: abcdefgh{nl}title: Kept{nl}{close}")).unwrap();
        let mut p = Project::open(&root).unwrap();
        let d = p.doc_read("abcdefgh").unwrap();
        prop_assert_eq!(&d.body, "");
        let r = p.doc_write("abcdefgh", &body, &d.hash).unwrap();
        prop_assert_eq!(r.written_hash(), Some(hash(body.as_bytes())));
        let again = format!("{body}x");
        let r = p.doc_write("abcdefgh", &again, &hash(body.as_bytes())).unwrap();
        prop_assert_eq!(r.written_hash(), Some(hash(again.as_bytes())));
        let d = p.doc_read("abcdefgh").unwrap();
        prop_assert_eq!(&d.meta.title, "Kept");
        prop_assert_eq!(&d.body, &again);
        p.close().unwrap();
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn unchanged_body_round_trips_byte_identically((front, body) in doc()) {
        prop_assume!(!(front.is_empty() && body.starts_with("---")));
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("p");
        Project::create(&root, "Round trip").unwrap().close().unwrap();
        let path = root.join("manuscript/doc.md");
        let original = format!("{front}{body}");
        std::fs::write(&path, &original).unwrap();

        let mut p = Project::open(&root).unwrap();
        let opened = std::fs::read(&path).unwrap();
        if front.contains("id: ") {
            prop_assert_eq!(&opened, original.as_bytes(), "no write on open");
        }
        prop_assert_eq!(split(&opened).body, body.as_bytes(), "adoption never touches the body");

        let id = p.binder_tree().unwrap().manuscript.children[0].id.clone();
        let d = p.doc_read(&id).unwrap();
        prop_assert_eq!(&d.body, &body);
        prop_assert_eq!(&d.hash, &hash(body.as_bytes()));

        let r = p.doc_write(&id, &d.body, &d.hash).unwrap();
        prop_assert_eq!(r.written_hash(), Some(d.hash.clone()));
        prop_assert_eq!(&std::fs::read(&path).unwrap(), &opened);

        let other = format!("{body}x");
        let r = p.doc_write(&id, &other, &d.hash).unwrap();
        prop_assert_eq!(r.written_hash(), Some(hash(other.as_bytes())));
        let r = p.doc_write(&id, &body, &hash(other.as_bytes())).unwrap();
        prop_assert_eq!(r.written_hash(), Some(d.hash.clone()));
        prop_assert_eq!(&std::fs::read(&path).unwrap(), &opened);
        p.close().unwrap();
    }
}
