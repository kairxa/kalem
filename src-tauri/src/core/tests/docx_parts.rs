use std::collections::{HashMap, HashSet};

use super::compile_critic::{MODIFIED, critic_book};
use super::compile_writers::{unzip, xml};
use crate::core::export::{self, docx, pdf};
use crate::core::model::{CompileComments, CompileFormat, CompileSuggestions, CompileWarning};

const COMMENTS_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const FOOTNOTES_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

struct Parts {
    files: HashMap<String, String>,
    comments: HashMap<String, String>,
    authors: Vec<String>,
}

fn validate(bytes: &[u8]) -> Parts {
    docx_rs::read_docx(bytes).expect("docx-rs reads it back");
    let files: HashMap<String, String> = unzip(bytes)
        .into_iter()
        .filter(|(n, ..)| !n.ends_with('/'))
        .map(|(n, d, _)| (n, String::from_utf8_lossy(&d).into_owned()))
        .collect();
    for (name, text) in &files {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            xml(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
    let types = xml(&files["[Content_Types].xml"]).unwrap();
    let overrides: HashMap<String, String> = types
        .elements
        .iter()
        .filter(|(n, _)| n == "Override")
        .map(|(_, a)| (a["PartName"].clone(), a["ContentType"].clone()))
        .collect();
    for part in overrides.keys() {
        assert!(
            files.contains_key(part.trim_start_matches('/')),
            "an override for a missing part {part}"
        );
    }
    let rels = xml(&files["word/_rels/document.xml.rels"]).unwrap();
    let mut rel_types = HashSet::new();
    for (name, a) in &rels.elements {
        if name != "Relationship" || a.get("TargetMode").is_some_and(|m| m == "External") {
            continue;
        }
        let target = format!("word/{}", a["Target"]);
        assert!(
            files.contains_key(&target),
            "a relationship to a missing {target}"
        );
        rel_types.insert(a["Type"].clone());
    }
    let has_comments = files.contains_key("word/comments.xml");
    if has_comments {
        assert_eq!(
            overrides.get("/word/comments.xml").map(String::as_str),
            Some(COMMENTS_TYPE)
        );
        assert!(
            rel_types.contains(&format!("{REL}comments")),
            "{rel_types:?}"
        );
    }
    let document = &files["word/document.xml"];
    if document.contains("<w:footnoteReference") {
        assert_eq!(
            overrides.get("/word/footnotes.xml").map(String::as_str),
            Some(FOOTNOTES_TYPE)
        );
        assert!(rel_types.contains(&format!("{REL}footnotes")));
        let notes = xml(&files["word/footnotes.xml"]).unwrap();
        let have: HashSet<String> = notes
            .elements
            .iter()
            .filter(|(n, _)| n == "w:footnote")
            .map(|(_, a)| a["w:id"].clone())
            .collect();
        for (n, a) in &xml(document).unwrap().elements {
            if n == "w:footnoteReference" {
                assert!(have.contains(&a["w:id"]), "footnote {}", a["w:id"]);
            }
        }
    }
    let doc = xml(document).unwrap();
    let mut counts: HashMap<(&str, String), usize> = HashMap::new();
    for (n, a) in &doc.elements {
        if let Some(kind) = [
            "w:commentRangeStart",
            "w:commentRangeEnd",
            "w:commentReference",
        ]
        .iter()
        .find(|k| *k == n)
        {
            *counts.entry((kind, a["w:id"].clone())).or_default() += 1;
        }
    }
    let mut comments = HashMap::new();
    let mut authors = Vec::new();
    if has_comments {
        let c = xml(&files["word/comments.xml"]).unwrap();
        let text = &files["word/comments.xml"];
        for (n, a) in &c.elements {
            if n == "w:comment" {
                let id = a["w:id"].clone();
                assert!(!comments.contains_key(&id), "comment id {id} twice");
                if let Some(d) = a.get("w:date") {
                    assert!(
                        chrono::DateTime::parse_from_rfc3339(d).is_ok(),
                        "w:date {d}"
                    );
                }
                authors.push(a["w:author"].clone());
                let at = text.find(&format!("w:id=\"{id}\"")).unwrap();
                let end = at + text[at..].find("</w:comment>").unwrap();
                let body = xml(&format!("<x {}</x>", &text[at..end]))
                    .map(|x| x.text)
                    .unwrap_or_default();
                comments.insert(id, body);
            }
        }
    }
    let ids: HashSet<&String> = counts.keys().map(|(_, id)| id).collect();
    assert_eq!(ids.len(), comments.len(), "every range has its comment");
    for id in ids {
        assert!(comments.contains_key(id), "a range without a comment: {id}");
        for kind in [
            "w:commentRangeStart",
            "w:commentRangeEnd",
            "w:commentReference",
        ] {
            assert_eq!(counts.get(&(kind, id.clone())), Some(&1), "{kind} {id}");
        }
    }
    let mut ann: HashSet<String> = comments.keys().cloned().collect();
    for (n, a) in &doc.elements {
        if n == "w:ins" || n == "w:del" {
            assert!(!a["w:author"].is_empty());
            assert!(ann.insert(a["w:id"].clone()), "{n} id {} reused", a["w:id"]);
        }
    }
    Parts {
        files,
        comments,
        authors,
    }
}

fn critic_docx(
    s: CompileSuggestions,
    c: CompileComments,
) -> (Vec<u8>, Vec<CompileWarning>, crate::core::export::ir::Book) {
    let (book, preset) = critic_book("en", CompileFormat::Docx, s, c);
    let out = export::render(&book, &preset, pdf::bundled_fonts(), MODIFIED, "book").unwrap();
    (out.bytes, out.warnings, book)
}

#[test]
fn comments_and_tracked_changes() {
    let (bytes, warnings, _) = critic_docx(CompileSuggestions::Marked, CompileComments::Keep);
    let parts = validate(&bytes);
    assert_eq!(warnings, [CompileWarning::CommentsSkipped { count: 1 }]);
    let mut texts: Vec<&str> = parts.comments.values().map(String::as_str).collect();
    texts.sort();
    assert_eq!(
        texts,
        [
            "A point comment.",
            "Decide the colour; echo it in ch. 4?",
            "Ponsel di 1998? Pager?",
            "Too loud?"
        ]
    );
    assert!(parts.authors.iter().all(|a| a == "Ayu Lestari"));
    let comments_xml = &parts.files["word/comments.xml"];
    assert!(!comments_xml.contains("w:date"), "undated");
    let document = &parts.files["word/document.xml"];
    let start = document.find("<w:commentRangeStart w:id=\"1\"").unwrap();
    let end = document.find("<w:commentRangeEnd w:id=\"1\"").unwrap();
    assert!(document[start..end].contains("a colour that was not quite orange"));
    assert!(!document[start..end].contains("Its flame"));
    let start = document.find("<w:commentRangeStart w:id=\"2\"").unwrap();
    let end = document.find("<w:commentRangeEnd w:id=\"2\"").unwrap();
    assert!(
        !document[start..end].contains("<w:t"),
        "{}",
        &document[start..end]
    );
    let ins = regex::Regex::new(r#"<w:ins w:id="\d+" w:author="Ayu Lestari">"#).unwrap();
    let del = regex::Regex::new(r#"<w:del w:id="\d+" w:author="Ayu Lestari">"#).unwrap();
    assert!(ins.find_iter(document).count() >= 4);
    assert!(del.find_iter(document).count() >= 4);
    assert!(document.contains(">hundreds</w:delText>"));
    assert!(document.contains(">dozens</w:t>"));
    assert!(!document.contains("w:date"));
    let notes = &parts.files["word/footnotes.xml"];
    assert!(notes.contains(">old</w:delText>") && notes.contains("<w:ins "));
    assert!(
        !notes.contains("right year"),
        "the note's comment is left out"
    );
}

#[test]
fn the_defaults_have_no_comments_part_and_no_changes() {
    for (s, c) in [
        (CompileSuggestions::Accept, CompileComments::Drop),
        (CompileSuggestions::Reject, CompileComments::Drop),
    ] {
        let (bytes, warnings, _) = critic_docx(s, c);
        assert!(warnings.is_empty(), "{warnings:?}");
        let parts = validate(&bytes);
        assert!(!parts.files.contains_key("word/comments.xml"));
        assert!(!parts.files.contains_key("word/commentsExtended.xml"));
        assert!(!parts.files["[Content_Types].xml"].contains("comments"));
        assert!(!parts.files["word/_rels/document.xml.rels"].contains("comments"));
        let document = &parts.files["word/document.xml"];
        assert!(!document.contains("<w:ins ") && !document.contains("<w:del "));
        assert!(!document.contains("commentRange"));
    }
    let (book, preset) = super::compile::fixture_book("en", CompileFormat::Docx);
    let parts = validate(&docx::render(&book, &preset).unwrap());
    assert!(!parts.files.contains_key("word/comments.xml"));
}

#[test]
fn suggestions_only_and_comments_only() {
    let (bytes, warnings, _) = critic_docx(CompileSuggestions::Marked, CompileComments::Drop);
    assert!(warnings.is_empty());
    let parts = validate(&bytes);
    assert!(!parts.files.contains_key("word/comments.xml"));
    assert!(parts.files["word/document.xml"].contains("<w:del "));
    let (bytes, warnings, _) = critic_docx(CompileSuggestions::Accept, CompileComments::Keep);
    assert_eq!(warnings, [CompileWarning::CommentsSkipped { count: 1 }]);
    let parts = validate(&bytes);
    assert_eq!(parts.comments.len(), 4);
    assert!(!parts.files["word/document.xml"].contains("<w:ins "));
}

#[test]
fn an_author_with_markup_characters_stays_well_formed() {
    let (mut book, preset) = critic_book(
        "en",
        CompileFormat::Docx,
        CompileSuggestions::Marked,
        CompileComments::Keep,
    );
    let author = "Ayu & \"Co\" <x> 'y'";
    book.author = Some(author.into());
    let parts = validate(&docx::render(&book, &preset).unwrap());
    assert!(
        parts.authors.iter().all(|a| a == author),
        "{:?}",
        parts.authors
    );
    let doc = xml(&parts.files["word/document.xml"]).unwrap();
    let change_authors: Vec<&String> = doc
        .elements
        .iter()
        .filter(|(n, _)| n == "w:ins" || n == "w:del")
        .map(|(_, a)| &a["w:author"])
        .collect();
    assert!(!change_authors.is_empty());
    assert!(
        change_authors.iter().all(|a| *a == author),
        "{change_authors:?}"
    );
}

#[test]
fn the_bytes_are_stable() {
    let (a, ..) = critic_docx(CompileSuggestions::Marked, CompileComments::Keep);
    let (b, ..) = critic_docx(CompileSuggestions::Marked, CompileComments::Keep);
    let files = |x: &[u8]| -> Vec<(String, Vec<u8>)> {
        unzip(x).into_iter().map(|(n, d, _)| (n, d)).collect()
    };
    let strip = regex::Regex::new(r#"w14:(paraId|textId)="[0-9A-Fa-f]+""#).unwrap();
    for ((n1, d1), (n2, d2)) in files(&a).into_iter().zip(files(&b)) {
        assert_eq!(n1, n2);
        let (t1, t2) = (String::from_utf8_lossy(&d1), String::from_utf8_lossy(&d2));
        assert_eq!(
            strip.replace_all(&t1, ""),
            strip.replace_all(&t2, ""),
            "{n1}"
        );
    }
}
