use serde_json::json;

use super::*;
use crate::core::Error;
use crate::core::model::{FieldDef, FieldType, PlotlineDef};
use crate::core::project::format::{RESERVED_FIELDS, project_from_yaml};
use crate::core::watch::CoreEvent;

fn def(key: &str, t: FieldType) -> FieldDef {
    FieldDef {
        key: key.into(),
        name: None,
        field_type: t,
        options: Vec::new(),
        reserved: false,
    }
}

fn reserved() -> Vec<FieldDef> {
    RESERVED_FIELDS
        .iter()
        .map(|(k, t)| FieldDef {
            reserved: true,
            ..def(k, *t)
        })
        .collect()
}

#[test]
fn contract_fields_and_plotlines() {
    let (_t, root, c) = contract_project();
    let info = open(&root).snapshot().unwrap().project;
    let want: Vec<FieldDef> = serde_json::from_value(c["expect"]["fields"].clone()).unwrap();
    assert_eq!(info.fields, want);
    let want: Vec<PlotlineDef> = serde_json::from_value(c["expect"]["plotlines"].clone()).unwrap();
    assert_eq!(info.plotlines, want);
}

#[test]
fn en_id_fixture_fields_in_file_order() {
    let (_t, root) = copy_fixture("en-id");
    let info = open(&root).snapshot().unwrap().project;
    assert_eq!(info.fields, reserved());
    assert_eq!(
        info.plotlines,
        [
            PlotlineDef {
                id: "main".into(),
                name: Some("Main plot".into()),
                color: None,
            },
            PlotlineDef {
                id: "kai-letters".into(),
                name: Some("Kai's letters".into()),
                color: None,
            }
        ]
    );
}

#[test]
fn a_new_project_lists_the_reserved_fields_and_its_kalem_yaml_is_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("baru");
    let p = Project::create(&root, "Baru").unwrap();
    let info = p.snapshot().unwrap().project;
    assert_eq!(info.fields, reserved());
    assert_eq!(info.plotlines, []);
    assert_eq!(
        std::fs::read_to_string(root.join("kalem.yaml")).unwrap(),
        format!(
            "format: 1\nid: {}\ntitle: Baru\nlang: en\ntargets: {{project: null, session: null, unit: words}}\nlabels: [scene, chapter, interlude]\nstatuses: [todo, draft, revised, done]\n",
            info.id
        )
    );
}

#[test]
fn fields_are_read_leniently() {
    let src = "id: x\nfields:\n  Bad: { type: text }\n  1a: { type: text }\n  ok: text\n  n: { type: Number }\n  c: { type: choice, options: [1, true, x, ~, [a]], name: '  ' }\n  pov: { type: date, name: Viewpoint }\n  d: { type: date, options: [a] }\nplotlines: [solo, 3, { name: no id }, { id: two }, ~]\n";
    let p = project_from_yaml(src.as_bytes()).unwrap();
    let f = p.field_defs();
    let keys: Vec<&str> = f.iter().map(|d| d.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "ok",
            "n",
            "c",
            "pov",
            "d",
            "story_date",
            "story_sort",
            "location",
            "plotlines"
        ]
    );
    assert_eq!(f[0].field_type, FieldType::Text, "not a mapping: no type");
    assert_eq!(f[1].field_type, FieldType::Text, "type names are exact");
    assert_eq!(f[2].options, ["1", "true", "x"]);
    assert_eq!(f[2].name, None, "a blank name is no name");
    assert_eq!(
        (f[3].field_type, f[3].name.as_deref(), f[3].reserved),
        (FieldType::CodexRef, Some("Viewpoint"), true)
    );
    assert_eq!(
        f[4].options,
        Vec::<String>::new(),
        "options are for choice only"
    );
    let ids: Vec<String> = p.plotline_defs().into_iter().map(|d| d.id).collect();
    assert_eq!(ids, ["solo", "3", "two"]);
    for odd in [
        "fields: [a]\n",
        "fields: ~\n",
        "fields: text\n",
        "fields:\n",
    ] {
        let p = project_from_yaml(format!("id: x\n{odd}").as_bytes()).unwrap();
        assert_eq!(p.field_defs().len(), 5, "{odd}");
    }
}

#[test]
fn fields_set_rewrites_only_the_fields_block() {
    let (_t, root) = copy_fixture("en-id");
    let path = root.join("kalem.yaml");
    let before = std::fs::read_to_string(&path)
        .unwrap()
        .replace("lang: id\n", "lang: id # Bahasa Indonesia\n")
        .replace("fields:\n", "fields: # custom fields\n");
    std::fs::write(&path, &before).unwrap();
    let mut p = open(&root);

    let mut fields = reserved();
    fields[3].name = Some("Tempat".into());
    fields.insert(
        1,
        FieldDef {
            options: vec!["Tenang".into(), "Tegang, sekali".into()],
            ..def("mood", FieldType::Choice)
        },
    );
    fields.push(def("tension", FieldType::Number));
    let info = p.fields_set(&fields).unwrap();
    let mut want = fields.clone();
    want[1].reserved = false;
    want[6].reserved = false;
    assert_eq!(info.fields, want);

    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        after,
        before.replace(
            "  pov: { type: codex-ref, kind: character }\n  story_date: { type: text }\n  story_sort: { type: sort-key }\n  location: { type: text }\n  plotlines: { type: plotlines }\n",
            "  pov: { type: codex-ref, kind: character }\n  mood: { type: choice, options: [Tenang, \"Tegang, sekali\"] }\n  story_date: { type: text }\n  story_sort: { type: sort-key }\n  location: { type: text, name: Tempat }\n  plotlines: { type: plotlines }\n  tension: { type: number }\n"
        )
    );
    assert_eq!(p.handle_fs_events(std::slice::from_ref(&path)), []);
    drop(p);
    assert_eq!(open(&root).snapshot().unwrap().project.fields, want);
}

#[test]
fn fields_set_inserts_a_missing_block_after_the_tag_lists() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("baru");
    let mut p = Project::create(&root, "Baru").unwrap();
    let before = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    let mut fields = vec![def("weather", FieldType::Text)];
    fields.extend(reserved());
    p.fields_set(&fields).unwrap();
    let after = std::fs::read_to_string(root.join("kalem.yaml")).unwrap();
    assert_eq!(
        after,
        format!(
            "{before}fields:\n  weather: {{ type: text }}\n  pov: {{ type: codex-ref }}\n  story_date: {{ type: text }}\n  story_sort: {{ type: sort-key }}\n  location: {{ type: text }}\n  plotlines: {{ type: plotlines }}\n"
        )
    );
    p.fields_set(&fields).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("kalem.yaml")).unwrap(),
        after
    );
}

#[test]
fn fields_set_rejects_bad_lists_and_writes_nothing() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let before = files(&root);
    let with = |f: &dyn Fn(&mut Vec<FieldDef>)| {
        let mut list = reserved();
        f(&mut list);
        list
    };
    let cases = [
        (
            "a reserved field missing",
            with(&|l| l.retain(|d| d.key != "pov")),
        ),
        (
            "a reserved field retyped",
            with(&|l| l[1].field_type = FieldType::Date),
        ),
        (
            "a malformed key",
            with(&|l| l.push(def("Mood", FieldType::Text))),
        ),
        (
            "a key starting with a digit",
            with(&|l| l.push(def("1a", FieldType::Text))),
        ),
        (
            "a key with a dash",
            with(&|l| l.push(def("a-b", FieldType::Text))),
        ),
        (
            "a key too long",
            with(&|l| l.push(def(&"k".repeat(33), FieldType::Text))),
        ),
        ("an empty key", with(&|l| l.push(def("", FieldType::Text)))),
        (
            "a duplicate key",
            with(&|l| l.push(def("pov", FieldType::CodexRef))),
        ),
        ("a blank name", with(&|l| l[0].name = Some("  ".into()))),
    ];
    for (what, list) in cases {
        let err = p.fields_set(&list).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)), "{what}: {err:?}");
        assert_eq!(files(&root), before, "{what}: nothing written");
    }
    p.fields_set(&with(&|l| l.push(def(&"k".repeat(32), FieldType::Text))))
        .unwrap();
}

#[test]
fn an_external_fields_edit_reloads_the_project() {
    let (_t, root) = copy_fixture("en-id");
    let p = open(&root);
    let path = root.join("kalem.yaml");
    let text = std::fs::read_to_string(&path).unwrap().replace(
        "fields:\n",
        "fields:\n  mood: { type: choice, options: [a] }\n",
    );
    std::fs::write(&path, text).unwrap();
    match &p.handle_fs_events(std::slice::from_ref(&path))[..] {
        [CoreEvent::Reloaded(s)] => {
            assert_eq!(s.project.fields[0].key, "mood");
            assert_eq!(s.project.fields[0].options, ["a"]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn field_lines_quote_what_needs_it() {
    use crate::core::project::format::field_line;
    assert_eq!(
        field_line("pov", &json!({"kind": "character", "type": "codex-ref"})),
        "  pov: { type: codex-ref, kind: character }"
    );
    assert_eq!(
        field_line(
            "x",
            &json!({"type": "choice", "name": "Kai's {set}", "options": ["a: b", "c"]})
        ),
        "  x: { type: choice, name: \"Kai's {set}\", options: [\"a: b\", c] }"
    );
}

#[test]
fn fields_set_keeps_what_it_does_not_change() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("baru");
    let mut p = Project::create(&root, "Baru").unwrap();
    let path = root.join("kalem.yaml");
    let head = std::fs::read_to_string(&path).unwrap();
    let block = "\
fields:
  # how the scene feels
  Mood: { type: text }
  rating: { type: stars }
  arc: { type: text, options: [a, b] }
  pov: { type: codex-ref }
  story_date: { type: text }
  story_sort: { type: text }
  location: { type: text }
  # timeline
  plotlines: { type: plotlines }
";
    std::fs::write(&path, format!("{head}{block}")).unwrap();
    drop(p);
    p = open(&root);
    let mut fields = p.snapshot().unwrap().project.fields;
    assert_eq!(fields[0].key, "rating", "Mood is skipped");
    assert_eq!(fields[0].field_type, FieldType::Text, "stars reads as text");
    fields.push(def("tension", FieldType::Number));
    p.fields_set(&fields).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("{head}{block}  tension: {{ type: number }}\n")
    );
    let mut fields = p.snapshot().unwrap().project.fields;
    fields[0].name = Some("Rating".into());
    fields.retain(|f| f.key != "arc");
    p.fields_set(&fields).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!(
            "{head}{}  tension: {{ type: number }}\n",
            block
                .replace(
                    "  rating: { type: stars }\n",
                    "  rating: { type: text, name: Rating }\n"
                )
                .replace("  arc: { type: text, options: [a, b] }\n", "")
        )
    );
}
