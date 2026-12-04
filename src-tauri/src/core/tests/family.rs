use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::core::model::{
    FamilyMember, FamilyPlan, FamilyRequest, FamilyRole, FamilyRules, FamilySuggestion,
    GenderFilter, GeneratedName, GenerationRule, NameGender, NameOrder, NamePart, NamePartKind,
    NasabStyle,
};
use crate::core::names::family::{RulesData, links, parse_rules, rules, suggest};
use crate::core::names::{self, NamesData};
use crate::core::watch::CoreEvent;

fn table() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/family.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn small(t: &Value) -> (NamesData, RulesData) {
    let data = names::parse(t["data"].to_string().as_bytes()).unwrap();
    let rules = parse_rules(t["rules"].to_string().as_bytes()).unwrap();
    (data, rules)
}

fn kind_str(k: NamePartKind) -> &'static str {
    match k {
        NamePartKind::Given => "given",
        NamePartKind::Family => "family",
        NamePartKind::Single => "single",
        NamePartKind::Patronym => "patronym",
    }
}

fn given(n: &GeneratedName) -> &NamePart {
    n.parts
        .iter()
        .find(|p| matches!(p.kind, NamePartKind::Given | NamePartKind::Single))
        .expect("a given part")
}

fn family(n: &GeneratedName) -> Vec<&str> {
    n.parts
        .iter()
        .filter(|p| p.kind == NamePartKind::Family)
        .map(|p| p.text.as_str())
        .collect()
}

fn patronym(n: &GeneratedName) -> Option<&str> {
    n.parts
        .iter()
        .find(|p| p.kind == NamePartKind::Patronym)
        .map(|p| p.text.as_str())
}

fn strs(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

fn in_data(data: &NamesData, p: &NamePart) -> bool {
    let Some(c) = data.cultures.get(&p.culture) else {
        return false;
    };
    let list = match p.kind {
        NamePartKind::Given => &c.given,
        NamePartKind::Family => &c.family,
        NamePartKind::Single => &c.single,
        NamePartKind::Patronym => return true,
    };
    list.iter().any(|n| n.t == p.text)
}

fn always(data: &NamesData, req: &FamilyRequest, got: &FamilySuggestion, name: &str) {
    let mut seen = HashSet::new();
    let others: Vec<&GeneratedName> = std::iter::once(&req.person)
        .chain(req.members.iter().map(|m| &m.name))
        .collect();
    for (i, n) in got.names.iter().enumerate() {
        assert!(
            seen.insert(&n.display),
            "{name}: candidate {i} repeats a display"
        );
        let joined: Vec<&str> = n.parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(n.display, joined.join(" "), "{name}: candidate {i} display");
        for o in &others {
            assert_ne!(
                n.display, o.display,
                "{name}: candidate {i} is a family name"
            );
            let og = o
                .parts
                .iter()
                .find(|p| matches!(p.kind, NamePartKind::Given | NamePartKind::Single));
            if let Some(og) = og {
                assert_ne!(given(n).text, og.text, "{name}: candidate {i} given taken");
            }
        }
        for (j, p) in n.parts.iter().enumerate() {
            if !got.derived.contains(&p.kind) && p.kind != NamePartKind::Patronym {
                assert!(
                    in_data(data, p),
                    "{name}: candidate {i} part {j} not in data"
                );
            }
        }
    }
    let ranks: Vec<usize> = got
        .notes
        .iter()
        .map(|n| {
            [
                "no_generation_match",
                "no_reading_match",
                "no_birth_order_name",
                "no_father",
                "no_mother",
                "no_family_name",
            ]
            .iter()
            .position(|x| json!(n) == json!(x))
            .unwrap()
        })
        .collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{name}: notes order");
}

fn check_expect(got: &FamilySuggestion, e: &Value, name: &str) {
    let names = &got.names;
    let each =
        |f: &dyn Fn(usize, &GeneratedName)| names.iter().enumerate().for_each(|(i, n)| f(i, n));
    if let Some(c) = e.get("count") {
        assert_eq!(names.len() as u64, c.as_u64().unwrap(), "{name}: count");
    }
    if let Some(c) = e.get("count_max") {
        assert!(
            names.len() as u64 <= c.as_u64().unwrap(),
            "{name}: count_max"
        );
        assert!(!names.is_empty(), "{name}: some");
    }
    if let Some(d) = e.get("derived") {
        assert_eq!(json!(got.derived), *d, "{name}: derived");
    }
    if let Some(d) = e.get("notes") {
        assert_eq!(json!(got.notes), *d, "{name}: notes");
    }
    if let Some(v) = e.get("culture") {
        each(&|i, n| assert_eq!(n.culture, v.as_str().unwrap(), "{name}: {i} culture"));
    }
    if let Some(v) = e.get("order") {
        each(&|i, n| assert_eq!(json!(n.order), *v, "{name}: {i} order"));
    }
    if let Some(v) = e.get("parts") {
        each(&|i, n| {
            let kinds: Vec<&str> = n.parts.iter().map(|p| kind_str(p.kind)).collect();
            assert_eq!(json!(kinds), *v, "{name}: {i} parts");
        });
    }
    if let Some(v) = e.get("gender_in") {
        each(&|i, n| {
            assert!(
                v.as_array().unwrap().contains(&json!(n.gender)),
                "{name}: {i} gender"
            )
        });
    }
    if let Some(v) = e.get("family_texts") {
        each(&|i, n| assert_eq!(json!(family(n)), *v, "{name}: {i} family"));
    }
    if let Some(v) = e.get("family_count") {
        each(&|i, n| {
            assert_eq!(
                family(n).len() as u64,
                v.as_u64().unwrap(),
                "{name}: {i} family count"
            )
        });
    }
    if let Some(v) = e.get("family_at") {
        for (k, t) in v.as_object().unwrap() {
            let at: usize = k.parse().unwrap();
            each(&|i, n| {
                assert_eq!(
                    family(n).get(at).copied(),
                    t.as_str(),
                    "{name}: {i} family {at}"
                )
            });
        }
    }
    if let Some(v) = e.get("family_not_at") {
        for (k, t) in v.as_object().unwrap() {
            let at: usize = k.parse().unwrap();
            let bad = strs(t);
            each(&|i, n| {
                let f = family(n);
                assert!(
                    f.len() > at && !bad.iter().any(|b| b == f[at]),
                    "{name}: {i} family {at}"
                );
            });
        }
    }
    if let Some(v) = e.get("family_not") {
        let bad = strs(v);
        each(&|i, n| {
            assert!(
                !family(n).iter().any(|f| bad.iter().any(|b| b == f)),
                "{name}: {i} family_not"
            )
        });
    }
    if let Some(v) = e.get("family_culture") {
        each(&|i, n| {
            for p in n.parts.iter().filter(|p| p.kind == NamePartKind::Family) {
                assert_eq!(p.culture, v.as_str().unwrap(), "{name}: {i} family culture");
            }
        });
    }
    if let Some(v) = e.get("given_text") {
        each(&|i, n| assert_eq!(given(n).text, v.as_str().unwrap(), "{name}: {i} given"));
    }
    if let Some(v) = e.get("given_in") {
        let ok = strs(v);
        each(&|i, n| assert!(ok.contains(&given(n).text), "{name}: {i} given_in"));
    }
    if let Some(v) = e.get("given_kind") {
        each(&|i, n| {
            assert_eq!(
                kind_str(given(n).kind),
                v.as_str().unwrap(),
                "{name}: {i} given kind"
            )
        });
    }
    if let Some(v) = e.get("given_culture") {
        each(&|i, n| {
            assert_eq!(
                given(n).culture,
                v.as_str().unwrap(),
                "{name}: {i} given culture"
            )
        });
    }
    if let Some(v) = e.get("given_native_in") {
        let ok = strs(v);
        each(&|i, n| {
            assert!(
                given(n).native.as_ref().is_some_and(|x| ok.contains(x)),
                "{name}: {i} native_in"
            )
        });
    }
    if let Some(v) = e.get("given_native_prefix") {
        let pre = v.as_str().unwrap();
        each(&|i, n| {
            assert!(
                given(n)
                    .native
                    .as_deref()
                    .is_some_and(|x| x.starts_with(pre)),
                "{name}: {i} prefix"
            )
        });
    }
    if let Some(v) = e.get("given_native_char_at") {
        let pos = v["pos"].as_u64().unwrap() as usize;
        let ch = v["char"].as_str().unwrap().chars().next().unwrap();
        each(&|i, n| {
            let nat: Vec<char> = given(n).native.as_deref().unwrap_or("").chars().collect();
            assert!(nat.len() == 2 && nat[pos] == ch, "{name}: {i} char_at");
        });
    }
    if let Some(v) = e.get("patronym") {
        each(&|i, n| assert_eq!(patronym(n), v.as_str(), "{name}: {i} patronym"));
    }
    if let Some(v) = e.get("patronym_by_gender") {
        each(&|i, n| {
            let key = if n.gender == NameGender::F { "f" } else { "m" };
            assert_eq!(
                patronym(n),
                v[key].as_str(),
                "{name}: {i} patronym by gender"
            );
        });
    }
    if e.get("no_patronym").is_some() {
        each(&|i, n| assert_eq!(patronym(n), None, "{name}: {i} no patronym"));
    }
}

#[test]
fn contract_suggest() {
    let t = table();
    let (data, rules) = small(&t);
    let cases = t["suggest"].as_array().unwrap();
    assert!(cases.len() >= 30);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let req: FamilyRequest =
            serde_json::from_value(c["request"].clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let res = suggest(&data, &rules, &req, 0);
        if let Some(kind) = c["expect"].get("error") {
            assert_eq!(kind_of(res.unwrap_err()), kind.as_str().unwrap(), "{name}");
            continue;
        }
        let got = res.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        always(&data, &req, &got, name);
        check_expect(&got, &c["expect"], name);
        assert_eq!(
            suggest(&data, &rules, &req, 0).unwrap(),
            got,
            "{name}: same seed"
        );
        if got.names.len() >= 10 {
            let mut next = req.clone();
            next.seed = req.seed.map(|s| s + 1);
            assert_ne!(
                suggest(&data, &rules, &next, 0).unwrap().names,
                got.names,
                "{name}: seed + 1"
            );
        }
    }
}

#[test]
fn another_seed_another_list() {
    let t = table();
    let (data, rules) = small(&t);
    let c = t["suggest"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["name"]
                .as_str()
                .unwrap()
                .starts_with("en shared: with keep_surname")
        })
        .unwrap();
    let mut req: FamilyRequest = serde_json::from_value(c["request"].clone()).unwrap();
    req.count = 20;
    req.gender = GenderFilter::Any;
    let a = suggest(&data, &rules, &req, 0).unwrap();
    assert!(a.names.len() >= 10, "{}", a.names.len());
    req.seed = req.seed.map(|s| s + 1);
    assert_ne!(suggest(&data, &rules, &req, 0).unwrap().names, a.names);
}

#[test]
fn contract_links() {
    let t = table();
    for c in t["links"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let plan: FamilyPlan = serde_json::from_value(c["plan"].clone()).unwrap();
        let ids: Vec<String> = (0..=plan.members.len()).map(|i| format!("id{i}")).collect();
        assert_eq!(json!(links(&plan, &ids)), c["expect"], "{name}");
    }
}

fn create_project(t: &Value, c: &Value) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("family");
    let lang = c["lang"].as_str().unwrap();
    for (path, text) in t["create_base"].as_object().unwrap() {
        put(&root, path, &text.as_str().unwrap().replace("{lang}", lang));
    }
    std::fs::create_dir_all(root.join("trash")).unwrap();
    if c["templates"].as_bool().unwrap() {
        for kind in ["character", "place", "item", "lore"] {
            let src = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("resources/templates/{lang}/{kind}.md"));
            put(
                &root,
                &format!("templates/{kind}.md"),
                &std::fs::read_to_string(src).unwrap(),
            );
        }
    }
    for (path, text) in c["files"].as_object().unwrap() {
        put(&root, path, text.as_str().unwrap());
    }
    (tmp, root)
}

fn fill_ids(s: &str, ids: &[String]) -> String {
    let mut out = s.to_string();
    for (i, id) in ids.iter().enumerate().rev() {
        out = out.replace(&format!("<id:{i}>"), id);
    }
    out
}

#[test]
fn contract_create() {
    let t = table();
    for c in t["create"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let (_tmp, root) = create_project(&t, c);
        let fs = Arc::new(RecordingFs::default());
        let mut p = open_with(fs.clone(), &root);
        let plan: FamilyPlan =
            serde_json::from_value(c["plan"].clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let before = files(&root);
        fs.renamed_to.lock().unwrap().clear();
        let got = capture_events(&mut p);
        let res = p.family_create(&plan);
        if let Some(kind) = c.get("error") {
            assert_eq!(kind_of(res.unwrap_err()), kind.as_str().unwrap(), "{name}");
            assert_eq!(files(&root), before, "{name}: nothing written");
            continue;
        }
        let created = res.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let want_ids = strs(&c["expect_ids"]);
        assert_eq!(created.ids.len(), want_ids.len(), "{name}: ids");
        for (got_id, want) in created.ids.iter().zip(&want_ids) {
            if want.starts_with("<id:") {
                assert!(crate::core::project::ids::is_id(got_id), "{name}: {got_id}");
            } else {
                assert_eq!(got_id, want, "{name}");
            }
        }
        let distinct: HashSet<&String> = created.ids.iter().collect();
        assert_eq!(distinct.len(), created.ids.len(), "{name}: distinct ids");
        let after = files(&root);
        let mut expected: BTreeMap<String, String> = BTreeMap::new();
        for (path, text) in c["expect_files"].as_object().unwrap() {
            let path = fill_ids(path, &created.ids);
            let want = fill_ids(text.as_str().unwrap(), &created.ids);
            let have = after
                .get(&path)
                .map(|b| String::from_utf8_lossy(b).into_owned());
            assert_eq!(have.as_deref(), Some(want.as_str()), "{name}: {path}");
            expected.insert(path, want);
        }
        for path in strs(&c["unchanged"]) {
            assert_eq!(
                after.get(&path),
                before.get(&path),
                "{name}: {path} unchanged"
            );
        }
        for path in after.keys() {
            if (path.starts_with("codex/") || path.starts_with("templates/"))
                && before.get(path) != after.get(path)
            {
                assert!(expected.contains_key(path), "{name}: unexpected {path}");
            }
        }
        let renames: Vec<String> = fs
            .renamed_to
            .lock()
            .unwrap()
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        for path in expected.keys().filter(|p| p.starts_with("codex/")) {
            assert_eq!(
                renames.iter().filter(|r| *r == path).count(),
                1,
                "{name}: one write of {path}"
            );
        }
        let events = got.lock().unwrap().clone();
        assert!(
            !events.iter().any(|e| matches!(e, CoreEvent::Codex(_))),
            "{name}"
        );
        for id in &created.ids {
            assert!(
                created.entries.iter().any(|e| &e.id == id),
                "{name}: {id} listed"
            );
        }
        assert_eq!(created.entries, p.codex_list().unwrap(), "{name}: the list");
        let back = p.codex_list().unwrap();
        let person = back.iter().find(|e| e.id == created.ids[0]).unwrap();
        assert!(!person.family.is_empty(), "{name}: the person's links");
    }
}

fn capture_events(p: &mut Project) -> Arc<Mutex<Vec<CoreEvent>>> {
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    p.set_sink(Arc::new(move |e| g.lock().unwrap().push(e)));
    got
}

#[test]
fn create_all_announces_new_mentions() {
    let t = table();
    let c = t["create"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"].as_str().unwrap().starts_with("a new es person"))
        .unwrap()
        .clone();
    let (_tmp, root) = create_project(&t, &c);
    put(
        &root,
        "manuscript/Arrival.md",
        "---\nid: scen0001\ntitle: Arrival\n---\nCelestro waited on the pier.\n",
    );
    put(
        &root,
        "manuscript/_folder.yaml",
        "id: root0001\ntitle: Manuscript\norder: [scen0001]\n",
    );
    let mut p = open(&root);
    let got = capture_events(&mut p);
    let plan: FamilyPlan = serde_json::from_value(c["plan"].clone()).unwrap();
    let created = p.family_create(&plan).unwrap();
    let father = &created.ids[1];
    let updated: Vec<Vec<String>> = got
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            CoreEvent::Mentions(m) => Some(m.entries.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(updated, vec![vec![father.clone()]]);
    assert_eq!(p.mentions(father).unwrap().len(), 1);
    assert_eq!(
        std::fs::read_to_string(root.join("manuscript/Arrival.md")).unwrap(),
        "---\nid: scen0001\ntitle: Arrival\n---\nCelestro waited on the pier.\n"
    );
}

#[test]
fn links_survive_trash_and_rename() {
    let t = table();
    let c = t["create"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["name"]
                .as_str()
                .unwrap()
                .starts_with("an existing entry as the person")
        })
        .unwrap()
        .clone();
    let (_tmp, root) = create_project(&t, &c);
    let mut p = open(&root);
    let plan: FamilyPlan = serde_json::from_value(c["plan"].clone()).unwrap();
    let created = p.family_create(&plan).unwrap();
    let mara = root.join("codex/characters/Mara Kisaragi.md");
    let before = std::fs::read(&mara).unwrap();
    let mother = &created.ids[1];
    p.node_trash(mother).unwrap();
    p.node_restore(mother).unwrap();
    p.node_rename(mother, "Brinna K.").unwrap();
    assert_eq!(std::fs::read(&mara).unwrap(), before);
    let e = p
        .codex_list()
        .unwrap()
        .into_iter()
        .find(|e| e.id == "maraksrg")
        .unwrap();
    assert_eq!(e.family.len(), 1);
    assert_eq!(&e.family[0].of, mother);
}

#[test]
fn a_block_family_list_is_rewritten_as_one_line() {
    let t = table();
    let mut c = t["create"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["name"]
                .as_str()
                .unwrap()
                .starts_with("an existing entry as the person")
        })
        .unwrap()
        .clone();
    let file = "---\nid: maraksrg\ntitle: Mara Kisaragi\nkind: character\nfamily:\n  - relation: sibling\n    of: kaia0001\nmeta:\n  age: \"34\"\n---\nBody.\n";
    c["files"] = json!({ "codex/characters/Mara Kisaragi.md": file });
    let (_tmp, root) = create_project(&t, &c);
    let mut p = open(&root);
    let plan: FamilyPlan = serde_json::from_value(c["plan"].clone()).unwrap();
    let created = p.family_create(&plan).unwrap();
    let got = std::fs::read_to_string(root.join("codex/characters/Mara Kisaragi.md")).unwrap();
    assert_eq!(
        got,
        format!(
            "---\nid: maraksrg\ntitle: Mara Kisaragi\nkind: character\nfamily: [{{ relation: sibling, of: kaia0001 }}, {{ relation: child, of: {} }}]\nmeta:\n  age: \"34\"\n---\nBody.\n",
            created.ids[1]
        )
    );
}

fn person(culture: &str, given: &names::Name, family: &names::Name) -> GeneratedName {
    let data = names::data();
    let order = data.cultures[culture].order;
    let g = NamePart {
        kind: NamePartKind::Given,
        text: given.t.clone(),
        native: given.n.clone(),
        culture: culture.into(),
    };
    let f = NamePart {
        kind: NamePartKind::Family,
        text: family.t.clone(),
        native: family.n.clone(),
        culture: culture.into(),
    };
    let parts = if order == NameOrder::FamilyGiven {
        vec![f, g]
    } else {
        vec![g, f]
    };
    GeneratedName {
        display: parts
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        culture: culture.into(),
        order,
        gender: given.g.unwrap_or(NameGender::U),
        parts,
    }
}

fn request(p: GeneratedName, role: FamilyRole, rules: FamilyRules) -> FamilyRequest {
    FamilyRequest {
        person: p,
        members: Vec::new(),
        role,
        side: None,
        culture: String::new(),
        gender: GenderFilter::Any,
        rules,
        count: 5,
        seed: Some(11),
        fixed: None,
    }
}

#[test]
fn real_dataset_rules_hold() {
    let data = names::data();
    let ko = &data.cultures["ko"];
    let first = |n: &names::Name| n.n.as_deref().and_then(|s| s.chars().next());
    let two = |n: &names::Name| n.n.as_deref().is_some_and(|s| s.chars().count() == 2);
    let pick = ko
        .given
        .iter()
        .find(|g| {
            two(g)
                && ko
                    .given
                    .iter()
                    .filter(|o| two(o) && first(o) == first(g))
                    .count()
                    >= 7
        })
        .expect("a shared first syllable");
    let req = request(
        person("ko", pick, &ko.family[0]),
        FamilyRole::Sibling,
        FamilyRules {
            generation: GenerationRule::First,
            ..Default::default()
        },
    );
    let got = suggest(data, rules(), &req, 0).unwrap();
    assert_eq!(got.names.len(), 5);
    let shared = got
        .names
        .iter()
        .filter(|n| given(n).native.as_deref().and_then(|s| s.chars().next()) == first(pick))
        .count();
    println!("ko generation: {shared} of 5 share the first syllable");
    assert_eq!(shared, 5);

    let ja = &data.cultures["ja"];
    let prefix = |n: &names::Name| {
        n.n.as_deref()
            .and_then(crate::core::names::family::reading_prefix)
    };
    let pick = ja
        .given
        .iter()
        .find(|g| {
            prefix(g).is_some() && ja.given.iter().filter(|o| prefix(o) == prefix(g)).count() >= 7
        })
        .expect("a shared reading prefix");
    let req = request(
        person("ja", pick, &ja.family[0]),
        FamilyRole::Sibling,
        FamilyRules {
            reading: true,
            ..Default::default()
        },
    );
    let got = suggest(data, rules(), &req, 0).unwrap();
    let pre = prefix(pick).unwrap();
    let shared = got
        .names
        .iter()
        .filter(|n| {
            given(n)
                .native
                .as_deref()
                .is_some_and(|s| s.starts_with(&pre))
        })
        .count();
    println!(
        "ja reading: {shared} of {} share the prefix",
        got.names.len()
    );
    assert!(got.names.len() == 5 && shared == 5);
    assert!(got.notes.is_empty());

    let es = &data.cultures["es"];
    let es_name = |g: usize, f1: usize, f2: usize| {
        let mut p = person("es", &es.given[g], &es.family[f1]);
        p.parts.push(NamePart {
            kind: NamePartKind::Family,
            text: es.family[f2].t.clone(),
            native: None,
            culture: "es".into(),
        });
        p.display = format!("{} {}", p.display, es.family[f2].t);
        p
    };
    let father = es_name(0, 0, 1);
    let father = GeneratedName {
        gender: NameGender::M,
        ..father
    };
    let mother = es_name(1, 2, 3);
    let mut req = request(father.clone(), FamilyRole::Child, FamilyRules::default());
    req.members.push(FamilyMember {
        role: FamilyRole::Spouse,
        side: None,
        name: mother.clone(),
    });
    let got = suggest(data, rules(), &req, 0).unwrap();
    let ok = got
        .names
        .iter()
        .filter(|n| family(n) == [father.parts[1].text.as_str(), mother.parts[1].text.as_str()])
        .count();
    println!(
        "es child: {ok} of {} have [father.f1, mother.f1]",
        got.names.len()
    );
    assert_eq!(ok, 5);

    let ar = &data.cultures["ar"];
    let son = ar
        .given
        .iter()
        .find(|g| g.g == Some(NameGender::M))
        .unwrap();
    let mut req = request(
        person("ar", son, &ar.family[0]),
        FamilyRole::Child,
        FamilyRules {
            nasab: NasabStyle::Bin,
            ..Default::default()
        },
    );
    req.gender = GenderFilter::M;
    let got = suggest(data, rules(), &req, 0).unwrap();
    let ok = got
        .names
        .iter()
        .filter(|n| patronym(n).is_some_and(|p| p.starts_with("bin ")))
        .count();
    println!("ar nasab: {ok} of {} sons start with bin", got.names.len());
    assert_eq!(ok, 5);
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn suggest_speed_on_the_real_dataset() {
    let data = names::data();
    let ja = &data.cultures["ja"];
    let p = person("ja", &ja.given[0], &ja.family[0]);
    let roles = [
        FamilyRole::Father,
        FamilyRole::Mother,
        FamilyRole::Sibling,
        FamilyRole::Spouse,
        FamilyRole::Child,
    ];
    let _ = suggest(
        data,
        rules(),
        &request(p.clone(), FamilyRole::Sibling, FamilyRules::default()),
        1,
    );
    let start = Instant::now();
    for i in 0..100u32 {
        let mut req = request(
            p.clone(),
            roles[i as usize % roles.len()],
            FamilyRules {
                reading: i % 2 == 0,
                birth_order: i % 3 == 0,
                ..Default::default()
            },
        );
        req.seed = Some(i);
        req.gender = if i % 2 == 0 {
            GenderFilter::M
        } else {
            GenderFilter::F
        };
        let got = suggest(data, rules(), &req, 0).unwrap();
        assert!(!got.names.is_empty());
    }
    let took = start.elapsed();
    println!("family_suggest: 100 calls in {took:?}");
    assert!(took <= Duration::from_millis(100), "{took:?}");
}
