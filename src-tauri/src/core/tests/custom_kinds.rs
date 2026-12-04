use super::*;
use crate::core::model::{CodexKind, CodexKindMove, CodexKindPatch, CodexPatch, Ink};

fn kalem_yaml(root: &Path) -> String {
    std::fs::read_to_string(root.join("kalem.yaml")).unwrap()
}

fn made(p: &mut Project, name: &str, color: Ink) -> String {
    p.codex_kind_create(name, color).unwrap().id
}

fn entry_in(p: &mut Project, kind: CodexKind, custom: Option<&str>, title: &str) -> String {
    p.codex_create_of(kind, custom, title, &[], None)
        .unwrap()
        .id
}

#[test]
fn a_kind_is_one_kalem_yaml_line_and_its_entries_live_in_its_own_folder() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let made = p.codex_kind_create("  Creatures ", Ink::Fuji).unwrap();
    assert_eq!(made.id, "creatures");
    assert_eq!(
        made.project.codex_kinds,
        [crate::core::model::CodexKindDef {
            id: "creatures".into(),
            name: "Creatures".into(),
            color: Ink::Fuji,
            listed: true
        }]
    );
    let after = files(&root);
    let changed: Vec<&String> = after
        .keys()
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert_eq!(changed, ["kalem.yaml"]);
    let (gone, added) = line_diff(&before["kalem.yaml"], &after["kalem.yaml"]);
    assert!(gone.is_empty(), "{gone:?}");
    assert_eq!(
        added,
        [
            "codex_kinds:\n",
            "  - { id: creatures, name: Creatures, color: fuji }\n"
        ]
    );

    let id = entry_in(&mut p, CodexKind::Custom, Some("creatures"), "Gryphon");
    let text = std::fs::read_to_string(root.join("codex/custom/creatures/Gryphon.md")).unwrap();
    assert!(text.contains("\nkind: custom\n"), "{text}");
    let list = p.codex_list().unwrap();
    let e = list.iter().find(|e| e.id == id).unwrap();
    assert_eq!(
        (e.kind, e.custom_kind.as_deref(), e.path.as_str()),
        (
            CodexKind::Custom,
            Some("creatures"),
            "codex/custom/creatures/Gryphon.md"
        )
    );
    assert_eq!(list.last().unwrap().id, id);
    assert!(!root.join("templates").exists() || before.keys().any(|k| k.starts_with("templates/")));
    for (k, c) in [
        (CodexKind::Custom, Some("dragons")),
        (CodexKind::Custom, None),
        (CodexKind::Place, Some("creatures")),
    ] {
        let e = p.codex_create_of(k, c, "X", &[], None).unwrap_err();
        assert_eq!(kind_of(e), "invalid", "{k:?} {c:?}");
    }
}

#[test]
fn names_are_checked_and_a_rename_or_recolour_touches_one_line_only() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let id = made(&mut p, "Creatures", Ink::Fuji);
    made(&mut p, "Factions", Ink::Shu);
    let entry = entry_in(&mut p, CodexKind::Custom, Some(&id), "Gryphon");
    for bad in [
        "",
        "   ",
        "factions",
        "Characters",
        "Lore",
        "Tokoh",
        &"x".repeat(41),
    ] {
        let e = p.codex_kind_create(bad, Ink::Ai).unwrap_err();
        assert_eq!(kind_of(e), "invalid", "{bad:?}");
    }
    let e = p
        .codex_kind_set(
            &id,
            &CodexKindPatch {
                name: Some("Factions".into()),
                color: None,
            },
        )
        .unwrap_err();
    assert!(e.to_string().contains("kind_name_taken"), "{e}");
    let before = files(&root);
    let info = p
        .codex_kind_set(
            &id,
            &CodexKindPatch {
                name: Some("Beasts".into()),
                color: Some(Ink::Koke),
            },
        )
        .unwrap();
    let k = info.codex_kinds.iter().find(|k| k.id == id).unwrap();
    assert_eq!((k.name.as_str(), k.color), ("Beasts", Ink::Koke));
    let after = files(&root);
    let changed: Vec<&String> = after
        .keys()
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert_eq!(changed, ["kalem.yaml"], "the entry and its folder stay");
    let (gone, added) = line_diff(&before["kalem.yaml"], &after["kalem.yaml"]);
    assert_eq!((gone.len(), added.len()), (1, 1), "{gone:?} {added:?}");
    assert_eq!(
        added[0],
        "  - { id: creatures, name: Beasts, color: koke }\n"
    );
    assert_eq!(
        p.codex_list()
            .unwrap()
            .iter()
            .find(|e| e.id == entry)
            .unwrap()
            .custom_kind
            .as_deref(),
        Some("creatures")
    );
    assert_eq!(
        kind_of(
            p.codex_kind_set("character", &CodexKindPatch::default())
                .unwrap_err()
        ),
        "invalid"
    );
    assert_eq!(
        kind_of(
            p.codex_kind_set("dragons", &CodexKindPatch::default())
                .unwrap_err()
        ),
        "not_found"
    );
}

#[test]
fn an_entry_switches_between_built_in_and_custom_kinds_keeping_its_id() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    made(&mut p, "Creatures", Ink::Fuji);
    made(&mut p, "Factions", Ink::Shu);
    let id = entry_in(&mut p, CodexKind::Place, None, "Old Pier");
    let to = |kind, custom: Option<&str>| CodexPatch {
        kind: Some(kind),
        custom_kind: custom.map(String::from),
        ..Default::default()
    };
    let steps: [(CodexKind, Option<&str>, &str); 3] = [
        (
            CodexKind::Custom,
            Some("creatures"),
            "codex/custom/creatures/Old Pier.md",
        ),
        (
            CodexKind::Custom,
            Some("factions"),
            "codex/custom/factions/Old Pier.md",
        ),
        (CodexKind::Item, None, "codex/items/Old Pier.md"),
    ];
    for (kind, custom, path) in steps {
        let e = p.codex_set(&id, &to(kind, custom)).unwrap();
        assert_eq!(
            (
                e.id.as_str(),
                e.kind,
                e.custom_kind.as_deref(),
                e.path.as_str()
            ),
            (id.as_str(), kind, custom, path)
        );
        assert!(root.join(path).exists());
        let text = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(
            text.contains(&format!(
                "\nkind: {}\n",
                crate::core::codex::kind_name(kind)
            )),
            "{text}"
        );
    }
    assert_eq!(
        kind_of(
            p.codex_set(&id, &to(CodexKind::Custom, Some("dragons")))
                .unwrap_err()
        ),
        "invalid"
    );
    let half = CodexPatch {
        custom_kind: Some("creatures".into()),
        ..Default::default()
    };
    assert_eq!(kind_of(p.codex_set(&id, &half).unwrap_err()), "invalid");
}

#[test]
fn delete_is_refused_while_entries_remain_and_moves_them_all_first() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let id = made(&mut p, "Creatures", Ink::Fuji);
    let live = entry_in(&mut p, CodexKind::Custom, Some(&id), "Gryphon");
    let gone = entry_in(&mut p, CodexKind::Custom, Some(&id), "Kraken");
    p.node_trash(&gone).unwrap();
    let e = p.codex_kind_delete(&id, None).unwrap_err();
    assert!(e.to_string().contains("kind_not_empty"), "{e}");
    p.codex_kind_delete(
        &id,
        Some(&CodexKindMove {
            kind: CodexKind::Custom,
            custom_kind: Some(id.clone()),
        }),
    )
    .unwrap_err();
    let info = p
        .codex_kind_delete(
            &id,
            Some(&CodexKindMove {
                kind: CodexKind::Character,
                custom_kind: None,
            }),
        )
        .unwrap();
    assert!(info.codex_kinds.is_empty());
    assert!(!kalem_yaml(&root).contains("creatures"));
    let e = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == live)
        .unwrap();
    assert_eq!(
        (e.kind, e.path.as_str()),
        (CodexKind::Character, "codex/characters/Gryphon.md")
    );
    assert!(
        !root.join("codex/custom/creatures").exists(),
        "the empty folder goes"
    );
    p.node_restore(&gone).unwrap();
    let back = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == gone)
        .unwrap();
    assert_eq!(back.kind, CodexKind::Character);
}

#[test]
fn an_empty_kind_deletes_and_its_entry_restores_into_a_folder_that_comes_back() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let id = made(&mut p, "Spells", Ink::Akari);
    let e = entry_in(&mut p, CodexKind::Custom, Some(&id), "Light");
    p.node_trash(&e).unwrap();
    let yaml = kalem_yaml(&root).replace(
        "codex_kinds:\n  - { id: spells, name: Spells, color: akari }\n",
        "",
    );
    std::fs::write(root.join("kalem.yaml"), yaml).unwrap();
    let _ = std::fs::remove_dir_all(root.join("codex/custom/spells"));
    let mut p = open(&root);
    assert!(p.snapshot().unwrap().project.codex_kinds.is_empty());
    p.node_restore(&e).unwrap();
    let back = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|x| x.id == e)
        .unwrap();
    assert_eq!(
        (back.kind, back.custom_kind.as_deref()),
        (CodexKind::Custom, Some("spells")),
        "an entry, never a scene"
    );
    let kinds = p.snapshot().unwrap().project.codex_kinds;
    assert_eq!(
        (
            kinds[0].id.as_str(),
            kinds[0].name.as_str(),
            kinds[0].color,
            kinds[0].listed
        ),
        ("spells", "spells", Ink::Nezumi, false)
    );
    p.codex_kind_set(
        "spells",
        &CodexKindPatch {
            name: Some("Spells".into()),
            color: None,
        },
    )
    .unwrap();
    assert!(kalem_yaml(&root).contains("{ id: spells, name: Spells, color: nezumi }"));
}

#[test]
fn folders_under_codex_custom_are_adopted_only_with_a_usable_id() {
    let (_t, root) = copy_fixture("en-id");
    put(
        &root,
        "codex/custom/beasts/Wyrm.md",
        "---\nid: wyrm0001\ntitle: Wyrm\n---\nBig.\n",
    );
    put(
        &root,
        "codex/custom/My Beasts/Odd.md",
        "---\nid: odd00001\ntitle: Odd\n---\n",
    );
    put(
        &root,
        "codex/custom/character/Fake.md",
        "---\nid: fake0001\ntitle: Fake\n---\n",
    );
    put(
        &root,
        "codex/custom/Loose.md",
        "---\nid: loose001\ntitle: Loose\n---\n",
    );
    let p = open(&root);
    let kinds = p.snapshot().unwrap().project.codex_kinds;
    assert_eq!(
        kinds.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(),
        ["beasts"]
    );
    let list = p.codex_list().unwrap();
    let wyrm = list.iter().find(|e| e.id == "wyrm0001").unwrap();
    assert_eq!(wyrm.custom_kind.as_deref(), Some("beasts"));
    for odd in ["odd00001", "fake0001", "loose001"] {
        assert!(!list.iter().any(|e| e.id == odd), "{odd} is not an entry");
    }
    let tree = p.binder_tree().unwrap();
    assert!(!outline(&tree).contains("Odd") && !outline(&tree).contains("Fake"));
}

#[test]
fn a_custom_kinds_template_says_which_kind_and_is_used_for_it() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let id = made(&mut p, "Creatures", Ink::Fuji);
    let e = entry_in(&mut p, CodexKind::Custom, Some(&id), "Gryphon");
    let list = p.template_save(&e, "Beast sheet").unwrap();
    let t = list.iter().find(|t| t.title == "Beast sheet").unwrap();
    assert_eq!(
        (t.for_kind, t.custom_kind.as_deref()),
        (crate::core::model::TemplateFor::Custom, Some("creatures"))
    );
    let text = std::fs::read_to_string(root.join(&t.id)).unwrap();
    assert!(
        text.contains("template_for: custom\n") && text.contains("template_kind: creatures\n"),
        "{text}"
    );
    let made = p
        .codex_create_of(CodexKind::Custom, Some(&id), "Roc", &[], Some(&t.id))
        .unwrap();
    assert!(p.codex_list().unwrap().iter().any(|x| x.id == made.id));
    assert_eq!(
        kind_of(
            p.codex_create_of(CodexKind::Place, None, "Bay", &[], Some(&t.id))
                .unwrap_err()
        ),
        "invalid"
    );
}

#[test]
fn a_deleted_kinds_templates_follow_its_entries_or_become_scene_templates() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let id = made(&mut p, "Creatures", Ink::Fuji);
    let e = entry_in(&mut p, CodexKind::Custom, Some(&id), "Gryphon");
    let list = p.template_save(&e, "Beast sheet").unwrap();
    let tid = list
        .iter()
        .find(|t| t.title == "Beast sheet")
        .unwrap()
        .id
        .clone();
    let bom = "\u{feff}---\r\ntitle: Old beast\r\ntemplate_for: custom\r\ntemplate_kind: creatures\r\n---\r\n## Habitat\r\n\r\n---\r\ntemplate_for: custom\r\n";
    std::fs::write(root.join("templates/Old beast.md"), bom).unwrap();
    let mut p = open(&root);
    p.codex_kind_delete(
        &id,
        Some(&CodexKindMove {
            kind: CodexKind::Place,
            custom_kind: None,
        }),
    )
    .unwrap();
    let text = std::fs::read_to_string(root.join(&tid)).unwrap();
    assert!(
        text.contains("template_for: place\n") && !text.contains("template_kind"),
        "{text}"
    );
    let old = std::fs::read_to_string(root.join("templates/Old beast.md")).unwrap();
    assert_eq!(
        old,
        "\u{feff}---\r\ntitle: Old beast\r\ntemplate_for: place\r\n---\r\n## Habitat\r\n\r\n---\r\ntemplate_for: custom\r\n",
        "the frontmatter only: the body's lines stay"
    );
    let infos = p.templates_list().unwrap();
    assert!(
        infos
            .iter()
            .filter(|t| t.title.contains("east"))
            .all(|t| t.for_kind == crate::core::model::TemplateFor::Place)
    );

    let id = made(&mut p, "Spells", Ink::Akari);
    let e = entry_in(&mut p, CodexKind::Custom, Some(&id), "Light");
    let list = p.template_save(&e, "Spell sheet").unwrap();
    let tid = list
        .iter()
        .find(|t| t.title == "Spell sheet")
        .unwrap()
        .id
        .clone();
    p.codex_set(
        &e,
        &CodexPatch {
            kind: Some(CodexKind::Item),
            ..Default::default()
        },
    )
    .unwrap();
    p.codex_kind_delete(&id, None).unwrap();
    let t = p
        .templates_list()
        .unwrap()
        .into_iter()
        .find(|t| t.id == tid)
        .unwrap();
    assert_eq!(
        (t.for_kind, t.custom_kind),
        (crate::core::model::TemplateFor::Scene, None)
    );
}
