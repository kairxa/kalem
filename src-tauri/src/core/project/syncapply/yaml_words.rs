#![cfg(feature = "sync")]

use super::id_line;
use crate::core::project::reconcile::parse_doc;

const REFUSED: &[&str] = &["null", "Null", "NULL", "~"];

const STRINGS: &[&str] = &[
    "true", "True", "TRUE", "false", "False", "FALSE", "yes", "Yes", "YES", "no", "No", "NO", "on",
    "On", "ON", "off", "Off", "OFF", "y", "Y", "n", "N",
];

fn parsed_id(value: &str) -> Result<Option<String>, String> {
    let bytes = format!("---\nid: {value}\n---\n");
    parse_doc(bytes.as_bytes()).map(|front| front.id)
}

#[test]
fn the_parser_reads_no_id_for_the_refused_words() {
    for w in REFUSED {
        assert_eq!(
            parsed_id(w).unwrap_or_else(|m| panic!("{w:?} parses: {m}")),
            None,
            "{w:?}"
        );
    }
    for w in STRINGS {
        assert_eq!(
            parsed_id(w).unwrap_or_else(|m| panic!("{w:?} parses: {m}")),
            Some(w.to_string()),
            "{w:?}"
        );
    }
}

#[test]
fn quoted_words_stay_strings() {
    for w in REFUSED.iter().chain(STRINGS.iter()) {
        for value in [format!("\"{w}\""), format!("'{w}'")] {
            assert_eq!(
                parsed_id(&value).unwrap_or_else(|m| panic!("{value} parses: {m}")),
                Some(w.to_string()),
                "{value}"
            );
        }
    }
}

#[test]
fn id_line_refuses_the_parsers_null_words() {
    let doc = |value: &str| format!("---\nid: {value}\n---\nBody.\n").into_bytes();
    for w in REFUSED {
        assert_eq!(id_line("manuscript/s.md", &doc(w)), None, "{w:?}");
    }
    for (value, want) in [
        ("\"null\"", Some("null")),
        ("'null'", Some("null")),
        ("\"Null\"", Some("Null")),
        ("'Null'", Some("Null")),
        ("\"NULL\"", Some("NULL")),
        ("'NULL'", Some("NULL")),
        ("\"~\"", None),
        ("'~'", None),
    ] {
        assert_eq!(
            id_line("manuscript/s.md", &doc(value)).as_deref(),
            want,
            "{value}"
        );
    }
    for w in STRINGS {
        assert_eq!(
            id_line("manuscript/s.md", &doc(w)).as_deref(),
            Some(*w),
            "{w:?}"
        );
    }
}
