use std::collections::HashSet;

use super::compile_writers::{entry, layout, lines, unzip, validate_epub, xml};
use super::*;
use crate::export::ir::{self, Block, Book, Inline};
use crate::export::{self, epub, html, md, pdf};
use crate::fs::StdFs;
use crate::model::{CompileComments, CompileFormat, CompilePreset, CompileSuggestions};

pub const MODIFIED: &str = "2026-01-01T00:00:00Z";

use CompileComments::{Drop, Keep};
use CompileSuggestions::{Accept, Marked, Reject};

pub const MODES: [(CompileSuggestions, CompileComments); 3] =
    [(Accept, Drop), (Reject, Drop), (Marked, Keep)];

pub fn critic_fixture(lang: &str) -> (TempDir, PathBuf, Project) {
    let (t, root) = copy_fixture("compile-critic");
    std::fs::create_dir_all(root.join("trash")).unwrap();
    let path = root.join("kalem.yaml");
    let yaml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, yaml.replace("lang: en", &format!("lang: {lang}"))).unwrap();
    let p = open(&root);
    (t, root, p)
}

pub fn critic_book(
    lang: &str,
    format: CompileFormat,
    suggestions: CompileSuggestions,
    comments: CompileComments,
) -> (Book, CompilePreset) {
    let (_t, _root, p) = critic_fixture(lang);
    let mut preset = export::default_preset(format);
    preset.suggestions = suggestions;
    preset.comments = comments;
    let input = p.compile_input(&preset).unwrap();
    let mut book = ir::build(&input, preset.front_matter, &mut |_, _| {});
    let for_epub = format == CompileFormat::Epub;
    ir::load_images_for(&mut book, &StdFs, &input.root, for_epub);
    if for_epub {
        ir::load_cover(&mut book, &StdFs, &input.root);
    }
    (book, preset)
}

fn mode_name(s: CompileSuggestions, c: CompileComments) -> String {
    let v = |x: serde_json::Value| x.as_str().unwrap().to_string();
    format!(
        "{}_{}",
        v(serde_json::to_value(s).unwrap()),
        v(serde_json::to_value(c).unwrap())
    )
}

fn all_inlines(book: &Book) -> Vec<Inline> {
    fn inl(c: &[Inline], out: &mut Vec<Inline>) {
        for i in c {
            out.push(i.clone());
            match i {
                Inline::Emph { c }
                | Inline::Strong { c }
                | Inline::Strike { c }
                | Inline::Link { c, .. }
                | Inline::Ins { c }
                | Inline::Del { c, .. }
                | Inline::Comment { c, .. } => inl(c, out),
                _ => {}
            }
        }
    }
    fn blocks(b: &[Block], out: &mut Vec<Inline>) {
        for b in b {
            match b {
                Block::Para { c } | Block::Heading { c, .. } => inl(c, out),
                Block::Quote { c } => blocks(c, out),
                Block::List { items, .. } => items.iter().for_each(|i| blocks(i, out)),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (_, c) in ir::chapters(book) {
        for s in &c.scenes {
            blocks(&s.blocks, &mut out);
        }
    }
    for n in &book.notes {
        blocks(&n.blocks, &mut out);
    }
    out
}

fn has_sentinel(s: &str) -> bool {
    s.chars().any(export::critic::is_sentinel)
}

#[test]
fn the_ir_in_three_modes() {
    for (s, c) in MODES {
        let (book, _) = critic_book("en", CompileFormat::Pdf, s, c);
        insta::assert_yaml_snapshot!(format!("compile_critic_ir_{}", mode_name(s, c)), book);
        let all = all_inlines(&book);
        let count = |f: fn(&Inline) -> bool| all.iter().filter(|i| f(i)).count();
        let ins = count(|i| matches!(i, Inline::Ins { .. }));
        let del = count(|i| matches!(i, Inline::Del { .. }));
        let comments = count(|i| matches!(i, Inline::Comment { .. }));
        let text = ir::blocks_text(
            &ir::chapters(&book)
                .iter()
                .flat_map(|(_, c)| c.scenes.iter().flat_map(|s| s.blocks.clone()))
                .collect::<Vec<_>>(),
        );
        assert!(
            !has_sentinel(&serde_json::to_string(&book).unwrap()),
            "no sentinel"
        );
        assert!(
            text.contains("xyz stays out"),
            "the user's noncharacters go"
        );
        match (s, c) {
            (Accept, Drop) => {
                assert_eq!((ins, del, comments), (0, 0, 0));
                assert!(text.contains("Paper lanterns, dozens of them"));
                assert!(text.contains("steps in constellations"));
                assert!(text.contains("crosses an emphasis boundary here"));
                assert!(text.contains("`code {--stays--}`") || text.contains("code {--stays--}"));
                assert_eq!(
                    book.notes.len(),
                    4,
                    "three in the first scene, one in the second"
                );
            }
            (Reject, Drop) => {
                assert_eq!((ins, del, comments), (0, 0, 0));
                assert!(text.contains("Paper lanterns, hundreds of them"));
                assert!(text.contains("steps in loose constellations"));
                assert!(text.contains("a lot of things.”"));
                assert_eq!(book.notes.len(), 3);
                assert_eq!(book.dropped.len(), 1);
            }
            (Marked, Keep) => {
                assert!(ins >= 6 && del >= 6, "{ins} ins, {del} del");
                assert_eq!(comments, 5);
                let ids: HashSet<u32> = all
                    .iter()
                    .filter_map(|i| match i {
                        Inline::Comment { id, .. } => Some(*id),
                        _ => None,
                    })
                    .collect();
                assert_eq!(ids.len(), 5, "unique comment ids");
                assert!(all.iter().any(|i| matches!(
                    i,
                    Inline::Comment { text, c, .. } if text == "A point comment." && c.is_empty()
                )));
                assert!(text.contains("crosses an emphasis boundary here"));
                assert!(!text.contains("breaks--}"));
                assert!(ir::comments_in_notes(&book) == 1);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn the_ir_text_counts_like_the_docs_with_the_defaults() {
    for lang in ["en", "id"] {
        let (_t, _root, p) = critic_fixture(lang);
        let preset = export::default_preset(CompileFormat::Pdf);
        let input = p.compile_input(&preset).unwrap();
        let book = ir::build(&input, true, &mut |_, _| {});
        let tree = p.binder_tree().unwrap();
        let mut want = crate::model::Counts::default();
        for id in input.plan.docs() {
            let c = by_id(&tree.manuscript, id).counts;
            want.words += c.words;
            want.chars += c.chars;
        }
        let mut got = ir::counted(&book);
        for d in &book.dropped {
            let c = crate::counts::count_plain(d);
            got.words += c.words;
            got.chars += c.chars;
        }
        assert_eq!(got, want, "{lang}");
    }
}

fn by_id<'a>(n: &'a crate::model::BinderNode, id: &str) -> &'a crate::model::BinderNode {
    fn find<'a>(n: &'a crate::model::BinderNode, id: &str) -> Option<&'a crate::model::BinderNode> {
        if n.id == id {
            return Some(n);
        }
        n.children.iter().find_map(|c| find(c, id))
    }
    find(n, id).unwrap()
}

fn texts(format: CompileFormat, book: &Book, preset: &CompilePreset, bytes: &[u8]) -> Vec<String> {
    match format {
        CompileFormat::Docx | CompileFormat::Epub => unzip(bytes)
            .into_iter()
            .map(|(_, d, _)| String::from_utf8_lossy(&d).into_owned())
            .collect(),
        CompileFormat::Pdf => {
            let doc = layout(book, preset);
            let mut out: Vec<String> = lines(&doc).into_iter().flatten().map(|(_, t)| t).collect();
            out.push(String::from_utf8_lossy(bytes).into_owned());
            out.push(
                serde_json::to_string(&pdf::book_json(
                    book,
                    preset,
                    export::DEFAULT_FONT,
                    pdf::bundled_fonts(),
                ))
                .unwrap(),
            );
            out
        }
        _ => vec![String::from_utf8(bytes.to_vec()).unwrap()],
    }
}

#[test]
fn no_sentinel_reaches_any_output() {
    for (s, c) in MODES {
        for format in CompileFormat::ALL {
            let (book, preset) = critic_book("en", format, s, c);
            let out =
                export::render(&book, &preset, pdf::bundled_fonts(), MODIFIED, "book").unwrap();
            for t in texts(format, &book, &preset, &out.bytes) {
                assert!(!has_sentinel(&t), "{format:?} {s:?} {c:?}");
                if matches!(
                    format,
                    CompileFormat::Html | CompileFormat::Epub | CompileFormat::Pdf
                ) {
                    for comment in [
                        "Decide the colour",
                        "A point comment",
                        "Too loud",
                        "Pager?",
                        "right year",
                    ] {
                        assert!(!t.contains(comment), "{format:?} {s:?} {c:?}: {comment}");
                    }
                }
            }
        }
    }
}

#[test]
fn markdown_writes_criticmarkup_as_in_the_source() {
    let (book, _) = critic_book("en", CompileFormat::Md, Marked, Keep);
    let out = String::from_utf8(md::render(&book, "book-images")).unwrap();
    insta::assert_snapshot!("compile_critic_md_marked_keep", out);
    for want in [
        "{~~hundreds~>dozens~~}",
        "{--loose --}constellations",
        "things{++, most of them wrong++}",
        "{==a colour that was not quite orange==}{>>Decide the colour; echo it in ch. 4?<<}",
        "{>>A point comment.<<}",
        "{==**bold** words==}{>>Too loud?<<}",
        "*an {++emphasised++} insert*",
        "[^scen0001-1]",
        "[^scen0002-1]: Catatan {++kaki++} pertama.",
        "{>>Is this the right year?<<}",
        "{--old--}{++new++}",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert!(out.contains("A plain highlight with no comment"));
    assert!(
        out.contains("crosses an emphasis\\*\\* boundary")
            || out.contains("**crosses an emphasis** boundary")
    );
    let (book, _) = critic_book("en", CompileFormat::Md, Accept, Drop);
    let plain = String::from_utf8(md::render(&book, "book-images")).unwrap();
    assert!(!plain.contains("{++") && !plain.contains("{>>"), "{plain}");
    let input = ir::Input {
        id: "back".into(),
        title: "T".into(),
        author: None,
        lang: "en".into(),
        plan: ir::Plan {
            items: vec![ir::PlanItem::Chapter(ir::PlanChapter {
                title: None,
                docs: vec!["md".into()],
            })],
            excluded: 0,
        },
        bodies: std::collections::HashMap::from([("md".to_string(), out.clone())]),
        paths: std::collections::HashMap::new(),
        titles: std::collections::HashMap::new(),
        hashes: std::collections::HashMap::new(),
        chapter_nodes: Vec::new(),
        root: PathBuf::new(),
        suggestions: Marked,
        comments: Keep,
        description: None,
        series: None,
        series_number: None,
        cover: None,
    };
    let back = ir::build(&input, false, &mut |_, _| {});
    assert_eq!(back.notes.len(), book.notes.len());
    let kinds = |b: &Book| {
        all_inlines(b)
            .iter()
            .filter(|i| {
                matches!(
                    i,
                    Inline::Ins { .. } | Inline::Del { .. } | Inline::Comment { .. }
                )
            })
            .count()
    };
    let (marked, _) = critic_book("en", CompileFormat::Md, Marked, Keep);
    assert_eq!(kinds(&back), kinds(&marked));
}

#[test]
fn html_and_epub_mark_changes_and_never_print_comments() {
    for (s, c) in MODES {
        let (book, preset) = critic_book("en", CompileFormat::Html, s, c);
        let out = String::from_utf8(html::render(&book, &preset)).unwrap();
        xml(&out).unwrap_or_else(|e| panic!("{s:?}: {e}"));
        assert_eq!(out.matches("<style>").count(), 1);
        let marked = s == Marked;
        assert_eq!(out.contains("<ins>"), marked, "{s:?}");
        assert_eq!(out.contains("<del>"), marked, "{s:?}");
        assert_eq!(out.contains("ins { text-decoration: underline"), marked);
        if marked {
            assert!(
                out.contains("<del>hundreds</del><ins>dozens</ins>"),
                "{out}"
            );
            assert!(out.contains("<del>loose </del>constellations"));
        }
        if s == Reject {
            assert!(out.contains("Paper lanterns, hundreds of them"));
        }
    }
    let dir = fixtures_out();
    for lang in ["en", "id"] {
        let (book, preset) = critic_book(lang, CompileFormat::Epub, Marked, Keep);
        let bytes = epub::render(&book, &preset, MODIFIED).unwrap();
        let files = validate_epub(&bytes);
        let css = entry(&files, "OEBPS/style.css");
        assert!(css.contains("del { text-decoration: line-through"));
        let chapter = entry(&files, "OEBPS/chapter-1.xhtml");
        assert!(chapter.contains("<ins>") && chapter.contains("<del>"));
        assert!(chapter.contains("epub:type=\"noteref\" role=\"doc-noteref\""));
        let notes = entry(&files, "OEBPS/notes.xhtml");
        assert!(notes.contains("epub:type=\"endnotes\" role=\"doc-endnotes\""));
        assert_eq!(notes.matches("epub:type=\"endnote\"").count(), 4);
        assert!(!notes.contains("doc-endnote\""));
        assert_eq!(notes.matches("role=\"doc-backlink\"").count(), 4);
        assert!(
            notes.contains("<del>old</del><ins>new</ins>"),
            "a suggestion in a note"
        );
        std::fs::write(dir.join(format!("{lang}-marked.epub")), &bytes).unwrap();
    }
}

pub fn fixtures_out() -> PathBuf {
    let dir = std::env::var_os("KALEM_COMPILE_FIXTURES_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::workspace_root().join("src-tauri/target/compile-fixtures"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn pdf_marks_both_sides_and_keeps_notes_at_the_foot() {
    let (book, preset) = critic_book("en", CompileFormat::Pdf, Marked, Keep);
    let data = pdf::book_json(&book, &preset, export::DEFAULT_FONT, pdf::bundled_fonts());
    let json = serde_json::to_string(&data).unwrap();
    assert!(json.contains("\"t\":\"ins\"") && json.contains("\"t\":\"del\""));
    assert!(
        !json.contains("Decide the colour"),
        "no comment text in the data"
    );
    insta::assert_snapshot!(
        "compile_critic_pdf_input_marked_keep",
        serde_json::to_string_pretty(&data["divisions"]).unwrap()
    );
    let doc = layout(&book, &preset);
    let pages = lines(&doc);
    let all: String = pages
        .iter()
        .flatten()
        .map(|(_, t)| t.replace('\u{ad}', ""))
        .collect::<Vec<_>>()
        .join("\n");
    for both in ["hundreds", "dozens", "loose", "most of them wrong"] {
        assert!(all.contains(both), "{both}");
    }
    let height = pdf::page_mm(preset.page).1 * 72.0 / 25.4;
    for (reference, note) in [("eighty-nine", "1989 timetable"), ("dermaga", "Catatan")] {
        let page = pages
            .iter()
            .position(|p| {
                p.iter()
                    .any(|(_, t)| t.replace('\u{ad}', "").contains(reference))
            })
            .unwrap_or_else(|| panic!("{reference}"));
        let (y, _) = pages[page]
            .iter()
            .find(|(_, t)| t.replace('\u{ad}', "").contains(note))
            .unwrap_or_else(|| panic!("{note} on page {page}"));
        assert!(*y > height * 0.6, "{note} at {y} of {height}");
    }
    assert!(
        decorated(&doc, "dozens", Deco::Under),
        "dozens underlined (marked)"
    );
    assert!(
        decorated(&doc, "hundreds", Deco::Strike),
        "hundreds struck (marked)"
    );
    assert!(
        decorated(&doc, "loose", Deco::Strike),
        "loose struck (marked)"
    );
    assert!(
        decorated(&doc, "most of them wrong", Deco::Under),
        "the insertion underlined (marked)"
    );
    assert!(
        !decorated(&doc, "dozens", Deco::Strike),
        "the new side is not struck"
    );
    let (book_a, preset_a) = critic_book("en", CompileFormat::Pdf, Accept, Drop);
    let accepted = layout(&book_a, &preset_a);
    assert!(
        !decorated(&accepted, "dozens", Deco::Under),
        "accepted: dozens is plain"
    );
    let (book, preset) = critic_book("en", CompileFormat::Pdf, Reject, Drop);
    let all: String = lines(&layout(&book, &preset))
        .into_iter()
        .flatten()
        .map(|(_, t)| t.replace('\u{ad}', ""))
        .collect();
    assert!(all.contains("hundreds") && !all.contains("dozens"));
}

#[derive(Clone, Copy, PartialEq)]
enum Deco {
    Under,
    Strike,
}

#[allow(clippy::type_complexity)]
fn items(
    frame: &typst::layout::Frame,
    at: typst::layout::Point,
    texts: &mut Vec<(f64, f64, f64, String)>,
    shapes: &mut Vec<(f64, f64, f64)>,
) {
    use typst::layout::FrameItem;
    use typst::visualize::Geometry;
    for (pos, item) in frame.items() {
        let p = at + *pos;
        match item {
            FrameItem::Group(g) => items(
                &g.frame,
                p + typst::layout::Point::new(g.transform.tx, g.transform.ty),
                texts,
                shapes,
            ),
            FrameItem::Text(t) => texts.push((
                p.x.to_pt(),
                (p.x + t.width()).to_pt(),
                p.y.to_pt(),
                t.text.as_str().replace('\u{ad}', ""),
            )),
            FrameItem::Shape(s, _) => {
                if let Geometry::Line(to) = &s.geometry
                    && to.y.to_pt().abs() < 0.01
                    && to.x.to_pt().abs() > 0.5
                {
                    let (a, b) = (p.x.to_pt(), (p + *to).x.to_pt());
                    shapes.push((a.min(b), a.max(b), p.y.to_pt()));
                }
            }
            _ => {}
        }
    }
}

fn decorated(doc: &typst_layout::PagedDocument, word: &str, deco: Deco) -> bool {
    doc.pages().iter().any(|page| {
        let (mut texts, mut shapes) = (Vec::new(), Vec::new());
        items(
            &page.frame,
            typst::layout::Point::zero(),
            &mut texts,
            &mut shapes,
        );
        texts
            .iter()
            .filter(|t| t.3.contains(word))
            .any(|&(x0, x1, base, _)| {
                shapes.iter().any(|&(a, b, y)| {
                    let within = a < x1 - 0.5 && b > x0 + 0.5;
                    let place = match deco {
                        Deco::Under => y > base && y < base + 6.0,
                        Deco::Strike => y < base - 1.0 && y > base - 8.0,
                    };
                    within && place
                })
            })
    })
}
