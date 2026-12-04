use comrak::nodes::NodeValue;
use comrak::{Arena, Options, parse_document};
use serde_json::Value;

use crate::core::critic::{CriticKind, Rules, spans, spans_with};

fn corpus() -> Vec<Value> {
    let text = std::fs::read_to_string(super::fixture_dir("dialect/corpus.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    v["cases"].as_array().unwrap().clone()
}

fn expected(case: &Value) -> Vec<(String, usize, usize)> {
    let md = case["md"].as_str().unwrap();
    let mut at = 0;
    case["critic"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| {
            let kind = pair[0].as_str().unwrap().to_string();
            let src = pair[1].as_str().unwrap();
            let from = at
                + md[at..]
                    .find(src)
                    .unwrap_or_else(|| panic!("{src:?} in {md:?}"));
            at = from + src.len();
            (kind, from, at)
        })
        .collect()
}

fn got(md: &str, rules: Rules) -> Vec<(String, usize, usize)> {
    spans_with(md, rules)
        .into_iter()
        .map(|s| (s.kind.name().to_string(), s.from, s.to))
        .collect()
}

#[test]
fn every_corpus_case_gives_its_spans() {
    let cases = corpus();
    assert!(cases.len() >= 35);
    for case in &cases {
        let md = case["md"].as_str().unwrap();
        assert_eq!(
            got(md, Rules::DIALECT),
            expected(case),
            "{}: {md:?}",
            case["name"]
        );
    }
}

fn comrak_notes(md: &str) -> (Vec<String>, Vec<String>) {
    let mut blanked = md.to_string();
    for s in spans(md).iter().filter(|s| s.kind == CriticKind::Comment) {
        let bytes: String = md[s.from..s.to]
            .chars()
            .flat_map(|c| match c {
                '\n' | '\r' => std::iter::repeat_n(c, 1),
                c => std::iter::repeat_n(' ', c.len_utf8()),
            })
            .collect();
        blanked.replace_range(s.from..s.to, &bytes);
    }
    let mut o = Options::default();
    o.extension.footnotes = true;
    o.parse.leave_footnote_definitions = true;
    let arena = Arena::new();
    let root = parse_document(&arena, &blanked, &o);
    let (mut refs, mut defs) = (Vec::new(), Vec::new());
    for n in root.descendants() {
        match &n.data().value {
            NodeValue::FootnoteReference(r) => refs.push(r.name.clone()),
            NodeValue::FootnoteDefinition(d) => defs.push(d.name.clone()),
            _ => {}
        }
    }
    (refs, defs)
}

#[test]
fn every_corpus_case_gives_its_footnotes_in_comrak() {
    for case in corpus() {
        let md = case["md"].as_str().unwrap();
        let want_refs: Vec<String> = case["refs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r[1].as_bool().unwrap())
            .map(|r| r[0].as_str().unwrap().to_string())
            .collect();
        let want_defs: Vec<String> = case["defs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d[0].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            comrak_notes(md),
            (want_refs, want_defs),
            "{}: {md:?}",
            case["name"]
        );
    }
}

#[test]
fn every_rule_is_pinned_by_the_corpus() {
    let cases = corpus();
    let failing = |rules: Rules| {
        cases
            .iter()
            .filter(|c| got(c["md"].as_str().unwrap(), rules) != expected(c))
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let d = Rules::DIALECT;
    for (what, rules) in [
        ("parsing inside inline code", Rules { code: false, ..d }),
        ("a span across a blank line", Rules { blocks: false, ..d }),
        ("accepting {~~x~~}", Rules { arrow: false, ..d }),
    ] {
        let f = failing(rules);
        println!("mutation {what}: {} cases fail: {f:?}", f.len());
        assert!(!f.is_empty(), "{what}: no corpus case fails");
    }
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn scanning_the_60_kb_scene_is_quick() {
    let body = long_scene();
    assert!(body.len() >= 60_000);
    let t = std::time::Instant::now();
    let n = spans(&body).len();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "spans of the {} KB scene: {n} in {ms:.1} ms",
        body.len() / 1000
    );
    assert!(n >= 200);
    assert!(ms < 300.0, "{ms} ms");
}

pub fn long_scene() -> String {
    let mut s = String::new();
    let mut k = 0;
    while s.len() < 60_000 {
        k += 1;
        let extra = match k % 5 {
            0 => format!(" {{==the lanterns==}}{{>>note {k}<<}} drifted"),
            1 => format!(
                " the {{~~old~>new~~}} ferry{}",
                if k % 10 == 1 {
                    format!("[^{k}]")
                } else {
                    String::new()
                }
            ),
            2 => " {++quietly ++}and".to_string(),
            3 => " {--slowly--} out".to_string(),
            _ => " `code {++x++}` here".to_string(),
        };
        s.push_str(&format!(
            "Paper lanterns, dozens of them, drifted out from the shrine steps{extra} in loose constellations, each one a small warm planet.\n\n"
        ));
    }
    for k in (1..=k).filter(|k| k % 10 == 1) {
        s.push_str(&format!("[^{k}]: Check the timetable, note {k}.\n\n"));
    }
    s
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn counting_the_60_kb_scene_is_quick() {
    let body = long_scene();
    crate::core::counts::count(&body);
    let t = std::time::Instant::now();
    let c = crate::core::counts::count(&body);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "counts of the {} KB scene: {c:?} in {ms:.1} ms",
        body.len() / 1000
    );
    assert!(c.words > 9_000);
    assert!(ms <= 50.0, "{ms} ms");
}

#[test]
fn ai_marks_are_plain_criticmarkup() {
    let cases = corpus();
    let mut n = 0;
    for case in &cases {
        let md = case["md"].as_str().unwrap();
        if !md.contains("@ai:") {
            continue;
        }
        n += 1;
        let plain = md.replace("@ai: ", "").replace("@ai:", "");
        assert_eq!(
            crate::core::counts::count(md),
            crate::core::counts::count(&plain),
            "{}",
            case["name"]
        );
        let s = spans(md);
        for w in s.windows(2) {
            assert!(
                w[0].to <= w[1].from,
                "{}: no span holds another",
                case["name"]
            );
            if md[w[1].from..].starts_with("{>>@ai:") {
                assert_eq!(w[1].kind, CriticKind::Comment);
            }
        }
    }
    assert!(n >= 8, "{n} cases with an @ai mark");
}
