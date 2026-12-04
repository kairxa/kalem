use serde_json::Value;

use super::*;
use crate::core::model::{GeneratedName, NameFilter, NameOrder, NamePartKind};
use crate::core::names::{self, NamesData, generate};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../tests/fixtures/contract/names.json")).unwrap()
}

fn mini(f: &Value) -> NamesData {
    serde_json::from_value(f["data"].clone()).unwrap()
}

fn kind_name(k: NamePartKind) -> &'static str {
    match k {
        NamePartKind::Given => "given",
        NamePartKind::Family => "family",
        NamePartKind::Single => "single",
        NamePartKind::Patronym => "patronym",
    }
}

fn rank(data: &NamesData, culture: &str, kind: NamePartKind, text: &str) -> (usize, usize) {
    let c = &data.cultures[culture];
    let list = match kind {
        NamePartKind::Given => &c.given,
        NamePartKind::Family => &c.family,
        NamePartKind::Single => &c.single,
        NamePartKind::Patronym => &c.given,
    };
    let mut ranked: Vec<_> = list.iter().collect();
    ranked.sort_by_key(|n| std::cmp::Reverse(n.w));
    let i = ranked
        .iter()
        .position(|n| n.t == text)
        .unwrap_or_else(|| panic!("{text} not in {culture} {}", kind_name(kind)));
    (i, ranked.len())
}

const MACRONS: &[char] = &['ā', 'ē', 'ī', 'ō', 'ū', 'Ā', 'Ē', 'Ī', 'Ō', 'Ū'];

fn check(data: &NamesData, filter: &NameFilter, got: &[GeneratedName], expect: &Value, name: &str) {
    let mut seen = std::collections::HashSet::new();
    let fixed = filter.fixed.clone().unwrap_or_default();
    for n in got {
        assert!(seen.insert(&n.display), "{name}: {} twice", n.display);
        let joined: Vec<&str> = n.parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(n.display, joined.join(" "), "{name}");
        for p in &n.parts {
            let is_fixed = [&fixed.given, &fixed.family]
                .iter()
                .any(|f| f.as_ref() == Some(p));
            if !is_fixed {
                rank(data, &p.culture, p.kind, &p.text);
            }
        }
    }
    let e = |k: &str| expect.get(k);
    if let Some(c) = e("count") {
        assert_eq!(got.len() as u64, c.as_u64().unwrap(), "{name}: count");
    }
    for n in got {
        if let Some(c) = e("name_culture") {
            assert_eq!(n.culture, c.as_str().unwrap(), "{name}");
        }
        if let Some(o) = e("order") {
            assert_eq!(
                serde_json::to_value(n.order).unwrap(),
                *o,
                "{name}: {}",
                n.display
            );
        }
        if let Some(kinds) = e("parts") {
            let got: Vec<&str> = n.parts.iter().map(|p| kind_name(p.kind)).collect();
            assert_eq!(
                serde_json::to_value(got).unwrap(),
                *kinds,
                "{name}: {}",
                n.display
            );
        }
        if let Some(cs) = e("part_cultures") {
            for p in &n.parts {
                assert!(
                    cs.as_array()
                        .unwrap()
                        .contains(&Value::from(p.culture.as_str())),
                    "{name}: {}",
                    p.culture
                );
            }
        }
        if let Some(gs) = e("gender_in") {
            let g = serde_json::to_value(n.gender).unwrap();
            assert!(
                gs.as_array().unwrap().contains(&g),
                "{name}: {} is {g}",
                n.display
            );
        }
        if e("families_differ").is_some() {
            let fam: Vec<&str> = n
                .parts
                .iter()
                .filter(|p| p.kind == NamePartKind::Family)
                .map(|p| p.text.as_str())
                .collect();
            assert!(fam.len() == 2 && fam[0] != fam[1], "{name}: {}", n.display);
        }
        for p in &n.parts {
            let (i, len) = rank(data, &p.culture, p.kind, &p.text);
            if e("common_only").is_some() {
                assert!(
                    i < len.div_ceil(4).max(1),
                    "{name}: {} is not common",
                    p.text
                );
            }
            if e("rare_only").is_some() {
                assert!(
                    i >= len - len.div_ceil(2).max(1),
                    "{name}: {} is not rare",
                    p.text
                );
            }
        }
        if e("mixed").is_some() {
            let g = n
                .parts
                .iter()
                .find(|p| p.kind == NamePartKind::Given)
                .unwrap();
            let f = n
                .parts
                .iter()
                .find(|p| p.kind == NamePartKind::Family)
                .unwrap();
            assert_ne!(g.culture, f.culture, "{name}: {}", n.display);
            assert_eq!(n.culture, format!("{}+{}", g.culture, f.culture), "{name}");
        }
        for (key, kind) in [
            ("fixed_family", NamePartKind::Family),
            ("fixed_given", NamePartKind::Given),
        ] {
            if let Some(t) = e(key) {
                assert!(
                    n.parts
                        .iter()
                        .any(|p| p.kind == kind && p.text == t.as_str().unwrap()),
                    "{name}: {}",
                    n.display
                );
            }
        }
    }
    if e("some_macron").is_some() {
        assert!(
            got.iter().any(|n| n.display.contains(MACRONS)),
            "{name}: no macron"
        );
    }
}

#[test]
fn every_names_json_case_holds() {
    let f = fixture();
    let data = mini(&f);
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let filter: NameFilter = serde_json::from_value(case["filter"].clone()).unwrap();
        let got = generate(&data, &filter, 0).unwrap();
        check(&data, &filter, &got, &case["expect"], name);
        assert_eq!(
            generate(&data, &filter, 0).unwrap(),
            got,
            "{name}: same seed, same list"
        );
        if got.len() >= 10 {
            let next = NameFilter {
                seed: filter.seed.map(|s| s + 1),
                ..filter.clone()
            };
            assert_ne!(
                generate(&data, &next, 0).unwrap(),
                got,
                "{name}: seed + 1 differs"
            );
        }
    }
}

#[test]
fn every_names_json_error_is_invalid() {
    let f = fixture();
    let data = mini(&f);
    for case in f["errors"].as_array().unwrap() {
        let filter: NameFilter = serde_json::from_value(case["filter"].clone()).unwrap();
        let e = generate(&data, &filter, 0).unwrap_err();
        assert_eq!(
            kind_of(e),
            case["kind"].as_str().unwrap(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn no_seed_uses_the_given_one() {
    let f = fixture();
    let data = mini(&f);
    let mut filter: NameFilter = serde_json::from_value(f["cases"][1]["filter"].clone()).unwrap();
    filter.seed = None;
    assert_eq!(
        generate(&data, &filter, 42).unwrap(),
        generate(&data, &filter, 42).unwrap()
    );
    assert_ne!(
        generate(&data, &filter, 42).unwrap(),
        generate(&data, &filter, 43).unwrap()
    );
}

fn ja(f: &Value) -> Vec<GeneratedName> {
    let data = mini(f);
    let filter: NameFilter = serde_json::from_value(f["cases"][0]["filter"].clone()).unwrap();
    generate(&data, &filter, 0).unwrap()
}

#[test]
fn the_shortlist_is_one_line_per_name_and_reads_back() {
    let f = fixture();
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    assert_eq!(p.names_shortlist().unwrap(), []);
    let mut names: Vec<GeneratedName> = ja(&f).into_iter().take(3).collect();
    names.push(names[0].clone());
    let saved = p.names_shortlist_set(&names).unwrap();
    assert_eq!(saved, names[..3]);
    let text = std::fs::read_to_string(root.join(".kalem/names-shortlist.yaml")).unwrap();
    assert_eq!(text.lines().count(), 3, "{text}");
    assert!(text.starts_with("- { display: "), "{text}");
    assert_eq!(open(&root).names_shortlist().unwrap(), saved);
}

#[test]
fn a_star_keeps_what_another_device_and_the_user_wrote() {
    let f = fixture();
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    let names: Vec<GeneratedName> = ja(&f).into_iter().take(3).collect();
    let file = root.join(".kalem/names-shortlist.yaml");
    assert_eq!(
        p.names_shortlist_toggle(&names[0], true).unwrap(),
        names[..1]
    );
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(&crate::core::project::names::line(&names[1]));
    text.push_str("- Mara Kisaragi # my pick\n");
    std::fs::write(&file, &text).unwrap();
    let got = p.names_shortlist_toggle(&names[2], true).unwrap();
    assert_eq!(got, names);
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.starts_with(&text), "{after}");
    assert!(after.contains("- Mara Kisaragi # my pick\n"), "{after}");
    assert_eq!(p.names_shortlist_toggle(&names[2], true).unwrap(), names);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), after);
    let got = p.names_shortlist_toggle(&names[0], false).unwrap();
    assert_eq!(got, names[1..]);
    let left = std::fs::read_to_string(&file).unwrap();
    assert_eq!(
        left,
        after.replacen(&crate::core::project::names::line(&names[0]), "", 1)
    );
    p.names_shortlist_set(&names[..1]).unwrap();
    let set = std::fs::read_to_string(&file).unwrap();
    assert!(set.starts_with("- Mara Kisaragi # my pick\n"), "{set}");
    assert_eq!(p.names_shortlist().unwrap(), names[..1]);
}

#[test]
fn the_shortlist_line_format() {
    let name: GeneratedName = serde_json::from_value(serde_json::json!({
        "display": "Satō Yūki", "culture": "ja", "order": "family-given", "gender": "u",
        "parts": [
            { "kind": "family", "text": "Satō", "native": "佐藤", "culture": "ja" },
            { "kind": "given", "text": "Yūki", "native": "悠希", "culture": "ja" }
        ]
    }))
    .unwrap();
    assert_eq!(
        crate::core::project::names::line(&name),
        "- { display: Satō Yūki, culture: ja, order: family-given, gender: u, parts: [{ kind: family, text: Satō, native: 佐藤, culture: ja }, { kind: given, text: Yūki, native: 悠希, culture: ja }] }\n"
    );
    let jv: GeneratedName = serde_json::from_value(serde_json::json!({
        "display": "No", "culture": "jv", "order": "single", "gender": "m",
        "parts": [{ "kind": "single", "text": "No", "native": null, "culture": "jv" }]
    }))
    .unwrap();
    let l = crate::core::project::names::line(&jv);
    assert_eq!(crate::core::project::names::parse(&l), [jv], "{l}");
}

#[test]
fn a_damaged_shortlist_keeps_its_readable_lines() {
    let f = fixture();
    let names: Vec<GeneratedName> = ja(&f).into_iter().take(2).collect();
    let good: Vec<String> = names
        .iter()
        .map(crate::core::project::names::line)
        .collect();
    let text = format!("{}- {{ display: [broken\n- just text\n{}", good[0], good[1]);
    assert_eq!(crate::core::project::names::parse(&text), names);
    assert_eq!(crate::core::project::names::parse(""), []);
}

#[test]
fn names_info_lists_every_culture_and_source() {
    let info = names::info(names::data());
    let codes: Vec<&str> = info.cultures.iter().map(|c| c.code.as_str()).collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    assert_eq!(codes, sorted, "sorted by code");
    assert!(!info.sources.is_empty());
    assert_eq!(info.version, 1);
    let ja = info.cultures.iter().find(|c| c.code == "ja").unwrap();
    assert_eq!(ja.order, NameOrder::FamilyGiven);
    assert!(ja.macrons);
}

#[test]
fn the_dataset_has_every_culture_at_its_minimum_size() {
    let bytes = include_bytes!("../../../resources/names.v1.json");
    assert!(bytes.len() < 2 * 1024 * 1024, "{} bytes", bytes.len());
    let data = names::parse(bytes).unwrap();
    assert_eq!(data.v, 1);
    let codes: Vec<&str> = data.cultures.keys().map(String::as_str).collect();
    for want in ["en", "id", "jv", "su", "ja", "zh", "ko", "es", "ar"] {
        assert!(codes.contains(&want), "{want} missing from {codes:?}");
    }
    use crate::core::model::NameGender;
    for (code, c) in &data.cultures {
        let gendered = |g: NameGender| c.given.iter().filter(|n| n.g == Some(g)).count();
        if c.order == NameOrder::Single {
            continue;
        }
        assert!(c.given.len() >= 100, "{code}: {} given", c.given.len());
        assert!(gendered(NameGender::M) >= 30, "{code}: male given");
        assert!(gendered(NameGender::F) >= 30, "{code}: female given");
        assert!(c.family.len() >= 50, "{code}: {} family", c.family.len());
    }
    for code in ["jv", "su"] {
        let c = &data.cultures[code];
        assert_eq!(c.order, NameOrder::Single, "{code}");
        assert!(c.single.len() >= 60, "{code}: {} single", c.single.len());
    }
    for (code, n) in [("es", 2), ("en", 1), ("ja", 1)] {
        assert_eq!(data.cultures[code].families, n, "{code} families");
    }
    let open = [
        "CC0-1.0",
        "PDDL-1.0",
        "public-domain",
        "MIT",
        "BSD",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "Apache-2.0",
        "CC-BY-4.0",
        "CC-BY-SA-4.0",
        "ODbL-1.0",
    ];
    for s in &data.sources {
        assert!(
            open.contains(&s.licence.as_str()),
            "{}: {}",
            s.id,
            s.licence
        );
    }
}

const LONG_VOWEL_EXCEPTIONS: &[&str] = &["Inoue"];

#[test]
fn japanese_is_hepburn_with_macrons() {
    let ja = &names::data().cultures["ja"];
    assert!(ja.macrons);
    assert_eq!(ja.order, NameOrder::FamilyGiven);
    let has = |list: &[names::Name], text: &str, native: &[&str]| {
        list.iter()
            .any(|n| n.t == text && n.n.as_deref().is_some_and(|x| native.contains(&x)))
    };
    for (kanji, text) in [
        ("佐藤", "Satō"),
        ("伊藤", "Itō"),
        ("加藤", "Katō"),
        ("大野", "Ōno"),
        ("河野", "Kōno"),
        ("井上", "Inoue"),
    ] {
        assert!(has(&ja.family, text, &[kanji]), "family {kanji} {text}");
    }
    for (kanji, kana, text) in [
        ("優子", "ゆうこ", "Yūko"),
        ("翔太", "しょうた", "Shōta"),
        ("雄一", "ゆういち", "Yūichi"),
    ] {
        assert!(has(&ja.given, text, &[kanji, kana]), "given {kanji} {text}");
    }
    let odd: Vec<&str> = ja
        .given
        .iter()
        .chain(&ja.family)
        .map(|n| n.t.as_str())
        .filter(|t| {
            let l = t.to_lowercase();
            (l.contains("ou") || l.contains("uu") || l.contains("oo"))
                && !LONG_VOWEL_EXCEPTIONS.contains(t)
        })
        .collect();
    assert!(odd.is_empty(), "unmarked long vowels: {odd:?}");
    let macrons = ja
        .given
        .iter()
        .chain(&ja.family)
        .filter(|n| n.t.chars().any(|c| "āīūēōĀĪŪĒŌ".contains(c)))
        .count();
    assert!(macrons >= 50, "{macrons} names with a macron");
}

fn pinyin_syllables() -> std::collections::HashSet<String> {
    const INITIALS: &[&str] = &[
        "zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x",
        "r", "z", "c", "s", "y", "w", "",
    ];
    const FINALS: &[&str] = &[
        "a", "o", "e", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng", "ong", "er", "i", "ia",
        "ie", "iao", "iu", "ian", "in", "iang", "ing", "iong", "u", "ua", "uo", "uai", "ui", "uan",
        "un", "uang", "ü", "üe", "üan", "ün", "ue", "v", "ve",
    ];
    let allowed = |i: &str, f: &str| -> bool {
        let umlaut = f.starts_with('ü') || f == "v" || f == "ve";
        if matches!(i, "j" | "q" | "x") {
            return f.starts_with('i')
                || f.starts_with('ü')
                || matches!(f, "u" | "ue" | "uan" | "un");
        }
        if umlaut {
            return matches!(i, "n" | "l");
        }
        if i == "y" {
            return matches!(
                f,
                "a" | "o"
                    | "e"
                    | "ao"
                    | "ou"
                    | "an"
                    | "ang"
                    | "i"
                    | "in"
                    | "ing"
                    | "ong"
                    | "u"
                    | "ue"
                    | "uan"
                    | "un"
            );
        }
        if i == "w" {
            return matches!(
                f,
                "a" | "o" | "ai" | "ei" | "an" | "en" | "ang" | "eng" | "u"
            );
        }
        if matches!(i, "zh" | "ch" | "sh" | "r" | "z" | "c" | "s")
            && f.starts_with('i')
            && f.len() > 1
        {
            return false;
        }
        if matches!(i, "g" | "k" | "h" | "f") && f.starts_with('i') {
            return false;
        }
        !(i.is_empty() && (f.starts_with('i') || f.starts_with('u')))
    };
    INITIALS
        .iter()
        .flat_map(|i| {
            FINALS
                .iter()
                .filter(move |f| allowed(i, f))
                .map(move |f| format!("{i}{f}"))
        })
        .collect()
}

fn is_pinyin(text: &str, syllables: &std::collections::HashSet<String>) -> bool {
    let lower = text.to_lowercase();
    if !lower
        .chars()
        .all(|c| c.is_ascii_lowercase() || matches!(c, 'ü' | '\'' | '-' | ' '))
    {
        return false;
    }
    lower
        .split(['\'', '-', ' '])
        .filter(|w| !w.is_empty())
        .all(|word| {
            let chars: Vec<char> = word.chars().collect();
            let mut ok = vec![false; chars.len() + 1];
            ok[0] = true;
            for end in 1..=chars.len() {
                ok[end] = (1..=end.min(6)).any(|len| {
                    ok[end - len]
                        && syllables.contains(&chars[end - len..end].iter().collect::<String>())
                });
            }
            ok[chars.len()]
        })
}

#[test]
fn the_pinyin_check_accepts_pinyin_and_rejects_other_spellings() {
    let s = pinyin_syllables();
    for ok in [
        "Zhang", "Xiaoming", "Lü", "Ouyang", "Jiahui", "Zhuang", "Xi'an",
    ] {
        assert!(is_pinyin(ok, &s), "{ok}");
    }
    for bad in ["Wong", "Ng", "Cheung", "Kwok", "Michael", "Tse", "Hsu"] {
        assert!(!is_pinyin(bad, &s), "{bad}");
    }
}

#[test]
fn chinese_korean_and_indonesian_lists_keep_their_own_names() {
    let data = names::data();
    let han = |s: &str| {
        !s.is_empty()
            && s.chars().all(|c| {
                ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
            })
    };
    let hangul =
        |s: &str| !s.is_empty() && s.chars().all(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c));
    let syllables = pinyin_syllables();
    let zh = &data.cultures["zh"];
    let not_pinyin = zh
        .given
        .iter()
        .chain(&zh.family)
        .filter(|n| !is_pinyin(&n.t, &syllables))
        .count();
    assert_eq!(not_pinyin, 0, "zh entries not in pinyin");
    let no_han = zh
        .given
        .iter()
        .chain(&zh.family)
        .filter(|n| !n.n.as_deref().is_some_and(han))
        .count();
    assert_eq!(no_han, 0, "zh entries without Han characters");
    let ko = &data.cultures["ko"];
    let no_hangul = ko
        .given
        .iter()
        .chain(&ko.family)
        .filter(|n| !n.n.as_deref().is_some_and(hangul))
        .count();
    assert_eq!(no_hangul, 0, "ko entries without Hangul");
    let long = ko
        .family
        .iter()
        .filter(|n| n.n.as_deref().is_some_and(|x| x.chars().count() > 2))
        .count();
    assert_eq!(long, 0, "ko family names longer than two syllables");
    let id = &data.cultures["id"];
    for western in [
        "John",
        "Jessica",
        "Joseph",
        "Michael",
        "David",
        "Elizabeth",
        "Quinn",
        "Ryder",
        "Austin",
        "Jacob",
    ] {
        assert!(
            !id.family.iter().any(|n| n.t == western),
            "id family has {western}"
        );
    }
}

fn real(cultures: &[&str], count: u32, mix: bool, seed: u32) -> Vec<GeneratedName> {
    let filter: NameFilter = serde_json::from_value(serde_json::json!({
        "cultures": cultures, "gender": "any", "commonness": "any", "count": count,
        "mix": mix, "seed": seed, "fixed": null
    }))
    .unwrap();
    generate(names::data(), &filter, 0).unwrap()
}

#[test]
fn real_generation_keeps_each_cultures_rules() {
    let ja = real(&["ja"], 20, false, 1);
    assert_eq!(ja.len(), 20);
    let mut shown: Vec<&str> = ja.iter().map(|n| n.display.as_str()).collect();
    shown.sort_unstable();
    shown.dedup();
    assert_eq!(shown.len(), 20, "distinct");
    assert!(
        ja.iter()
            .any(|n| n.display.chars().any(|c| "āīūēōĀĪŪĒŌ".contains(c))),
        "a macron in {shown:?}"
    );
    for code in ["zh", "ko", "ja"] {
        for n in real(&[code], 20, false, 3) {
            assert_eq!(n.order, NameOrder::FamilyGiven, "{code}");
            assert_eq!(n.parts[0].kind, NamePartKind::Family, "{}", n.display);
        }
    }
    for code in ["jv", "su"] {
        for n in real(&[code], 20, false, 4) {
            assert_eq!(n.order, NameOrder::Single, "{code}");
            assert_eq!(n.parts.len(), 1, "{}", n.display);
            assert_eq!(n.parts[0].kind, NamePartKind::Single);
        }
    }
    for n in real(&["es"], 20, false, 5) {
        let fam: Vec<&str> = n
            .parts
            .iter()
            .filter(|p| p.kind == NamePartKind::Family)
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(fam.len(), 2, "{}", n.display);
        assert_ne!(fam[0], fam[1], "{}", n.display);
    }
    let mixed = real(&["id", "ja"], 20, true, 6);
    assert!(mixed.iter().any(|n| n.culture == "id+ja"), "{mixed:?}");
    for n in &mixed {
        let mut cs: Vec<&str> = n.parts.iter().map(|p| p.culture.as_str()).collect();
        cs.sort_unstable();
        cs.dedup();
        assert_eq!(cs, ["id", "ja"], "{}", n.display);
    }
}
