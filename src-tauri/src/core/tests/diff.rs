use proptest::prelude::*;
use serde_json::Value;

use super::fixture_dir;
use crate::core::diff::{diff, tokens};
use crate::core::model::{Diff, DiffGranularity, DiffOpKind};

fn cases() -> Vec<Value> {
    let text = std::fs::read_to_string(fixture_dir("contract/diff.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    v["cases"].as_array().unwrap().clone()
}

fn side(d: &Diff, skip: DiffOpKind) -> String {
    d.ops
        .iter()
        .filter(|o| o.kind != skip)
        .map(|o| o.text.as_str())
        .collect()
}

#[test]
fn every_contract_case_matches() {
    let cases = cases();
    assert!(cases.len() >= 12);
    for c in cases {
        let g: DiffGranularity = serde_json::from_value(c["granularity"].clone()).unwrap();
        let (old, new) = (c["old"].as_str().unwrap(), c["new"].as_str().unwrap());
        let d = diff(old, new, g);
        let got = serde_json::to_value(&d).unwrap();
        assert_eq!(got["ops"], c["ops"], "{}", c["name"]);
        assert_eq!(got["inserted"], c["inserted"], "{}", c["name"]);
        assert_eq!(got["deleted"], c["deleted"], "{}", c["name"]);
        assert_eq!(side(&d, DiffOpKind::Insert), old, "{}", c["name"]);
        assert_eq!(side(&d, DiffOpKind::Delete), new, "{}", c["name"]);
    }
}

#[test]
fn word_tokens() {
    let t = tokens("Kai's anak-anak  pergi—駅の 3,000", DiffGranularity::Word);
    assert_eq!(
        t,
        [
            "Kai's",
            " ",
            "anak-anak",
            "  ",
            "pergi",
            "—",
            "駅",
            "の",
            " ",
            "3",
            ",",
            "000"
        ]
    );
    assert_eq!(
        tokens("word- -x", DiffGranularity::Word),
        ["word", "-", " ", "-", "x"]
    );
    assert_eq!(
        tokens("e\u{301}t", DiffGranularity::Char),
        ["e\u{301}", "t"]
    );
}

#[test]
fn ops_are_canonical() {
    let d = diff(
        "One two three four five six.",
        "One 2 three five six seven.",
        DiffGranularity::Word,
    );
    for w in d.ops.windows(2) {
        assert!(!(w[0].kind == DiffOpKind::Equal && w[1].kind == DiffOpKind::Equal));
        assert!(!(w[0].kind == DiffOpKind::Insert && w[1].kind == DiffOpKind::Delete));
    }
    assert!(d.ops.iter().all(|o| !o.text.is_empty()));
}

fn text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just("the "),
        Just("ferry "),
        Just("kapal "),
        Just("anak-anak "),
        Just("don't "),
        Just("駅"),
        Just("の"),
        Just("ホーム"),
        Just("。"),
        Just(", "),
        Just("\n"),
        Just("\r\n"),
        Just("  "),
        Just("👋🏽"),
        Just("e\u{301}"),
        Just("—"),
        Just("Kai"),
    ];
    prop::collection::vec(piece, 0..24).prop_map(|v| v.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn both_sides_reconstruct(old in text(), new in text(), char_mode in any::<bool>()) {
        let g = if char_mode { DiffGranularity::Char } else { DiffGranularity::Word };
        let d = diff(&old, &new, g);
        prop_assert_eq!(side(&d, DiffOpKind::Insert), old);
        prop_assert_eq!(side(&d, DiffOpKind::Delete), new);
        for w in d.ops.windows(2) {
            prop_assert!(!(w[0].kind == DiffOpKind::Equal && w[1].kind == DiffOpKind::Equal));
            prop_assert!(!(w[0].kind == DiffOpKind::Insert && w[1].kind == DiffOpKind::Delete));
        }
    }
}
