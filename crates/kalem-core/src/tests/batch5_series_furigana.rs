use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::*;
use crate::counts;
use crate::export::{self, compile_to};
use crate::fs::StdFs;
use crate::furigana::{self, project_base_only, strip_to_base};
use crate::model::{
    Alias, AliasCase, CodexKind, CodexPatch, CompileFormat, NodeKind, SearchQuery, SearchScope,
    SeriesBookLink, SeriesCreateBookRequest, SeriesPullFields, SeriesPullMode, SeriesPullRequest,
    SeriesRecord, TextScope,
};
use crate::ooxml::{self, DocxReadOptions};
use crate::project::docx_review;
use crate::series;

fn make_temp_project(title: &str) -> (TempDir, Project) {
    let tmp = TempDir::new().unwrap();
    let proj = Project::create(tmp.path(), title).unwrap();
    (tmp, proj)
}

fn write_body(proj: &mut Project, id: &str, body: &str) {
    let hash = proj.doc_read(id).unwrap().hash;
    proj.doc_write(id, body, &hash).unwrap();
}

#[test]
fn furigana_parity_fixture_matches_rust_scanner() {
    let fixture_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src-tauri/tests/fixtures/contract/furigana-parity.json");
    let raw = fs::read_to_string(&fixture_path).expect("read furigana-parity.json");
    let doc: serde_json::Value = serde_json::from_str(&raw).expect("parse furigana-parity.json");

    let parse_cases = doc["parse_cases"].as_array().expect("parse_cases array");
    assert!(parse_cases.len() >= 8);
    for case in parse_cases {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let expected_spans = case["spans"].as_array().unwrap();
        let got = furigana::spans(text);
        assert_eq!(got.len(), expected_spans.len(), "case {name} span count");
        for (sp, exp) in got.iter().zip(expected_spans.iter()) {
            assert_eq!(
                &text[sp.base.clone()],
                exp["base"].as_str().unwrap(),
                "{name} base"
            );
            assert_eq!(
                &text[sp.reading.clone()],
                exp["reading"].as_str().unwrap(),
                "{name} reading"
            );
            let from_u16 = text[..sp.from].encode_utf16().count() as u64;
            let to_u16 = text[..sp.to].encode_utf16().count() as u64;
            assert_eq!(from_u16, exp["from"].as_u64().unwrap(), "{name} from");
            assert_eq!(to_u16, exp["to"].as_u64().unwrap(), "{name} to");
        }
    }

    let proj_cases = doc["projection_cases"]
        .as_array()
        .expect("projection_cases array");
    for case in proj_cases {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let proj = project_base_only(text);
        assert_eq!(
            proj.text,
            case["projected"].as_str().unwrap(),
            "{name} projected"
        );
        let query = case["query"].as_str().unwrap();
        let start = proj.text.find(query).expect("query in projected");
        let end = start + query.len();
        assert_eq!(
            proj.crosses_ruby_boundary(start, end),
            case["crosses_boundary"].as_bool().unwrap(),
            "{name} crosses_boundary"
        );
        let orig = proj.orig_range(start, end).expect("orig range");
        let got_u16 = [
            text[..orig.start].encode_utf16().count() as u64,
            text[..orig.end].encode_utf16().count() as u64,
        ];
        let exp_arr = case["expect_orig_utf16"].as_array().unwrap();
        assert_eq!(
            got_u16,
            [exp_arr[0].as_u64().unwrap(), exp_arr[1].as_u64().unwrap()],
            "{name} orig_utf16"
        );
    }

    let count_cases = doc["count_cases"].as_array().expect("count_cases array");
    for case in count_cases {
        let text = case["text"].as_str().unwrap();
        let c = counts::count(text);
        assert_eq!(
            c.words as u64,
            case["words"].as_u64().unwrap(),
            "{text} words"
        );
    }
}

#[test]
fn furigana_counts_codex_search_replace_and_split_guard() {
    let (_tmp, mut proj) = make_temp_project("Furigana Test");
    let snap = proj.snapshot().unwrap();
    let root = snap.tree.manuscript.id;
    let inst = snap.open.unwrap().instance;
    let doc = proj
        .node_create(&root, NodeKind::Doc, "Harbour", None, None)
        .unwrap();
    let body = "She saw {漢字|かんじ} and {東京|とうきょう} on the sign.";
    write_body(&mut proj, &doc.id, body);

    let c = counts::count(body);
    let plain = counts::count("She saw 漢字 and 東京 on the sign.");
    assert_eq!(c.words, plain.words);
    assert_eq!(c.chars, plain.chars);

    let entry = proj
        .codex_create(CodexKind::Place, "東京", &[], None)
        .unwrap();
    let mentions = proj.mentions(&entry.id).unwrap();
    assert_eq!(mentions.len(), 1);
    assert_eq!(mentions[0].doc, doc.id);

    let q_exact = SearchQuery {
        text: "東京".into(),
        regex: false,
        case: false,
        whole_word: false,
        scope: SearchScope::Manuscript,
        fields: vec![TextScope::Body],
    };
    let found = proj.search(&q_exact).unwrap();
    assert_eq!(found.total, 1);

    let q_cross = SearchQuery {
        text: "and 東".into(),
        regex: false,
        case: false,
        whole_word: false,
        scope: SearchScope::Manuscript,
        fields: vec![TextScope::Body],
    };
    let preview = proj.replace_preview(&q_cross, "or 西").unwrap();
    assert_eq!(preview.total, 0);
    assert_eq!(preview.skipped_ruby_boundary, 1);
    let applied = proj.replace_apply(&q_cross, "or 西", None).unwrap();
    assert_eq!(applied.replaced, 0);
    assert_eq!(applied.skipped_ruby_boundary, 1);
    assert_eq!(proj.doc_read(&doc.id).unwrap().body, body);

    let read = proj.doc_read(&doc.id).unwrap();
    let inside_ruby = body.find("かん").unwrap();
    let utf16_offset = body[..inside_ruby].encode_utf16().count() as u32;
    let split_err = proj.scene_split(&inst, &doc.id, utf16_offset, "Part 2", &read.hash, None);
    assert!(split_err.is_err());

    assert_eq!(strip_to_base(body), "She saw 漢字 and 東京 on the sign.");
}

#[test]
fn furigana_exports_html_docx_pdf_md_and_docx_review() {
    let (_tmp, mut proj) = make_temp_project("Furigana Export");
    let root = proj.snapshot().unwrap().tree.manuscript.id;
    let doc = proj
        .node_create(&root, NodeKind::Doc, "Lantern", None, None)
        .unwrap();
    let body = "A {Lentera|ランタン} glowed near {東京|とうきょう}[^n1]. Literal \\{keep|this}.\n\n[^n1]: Note about {漢字|かんじ}.";
    write_body(&mut proj, &doc.id, body);

    let out_dir = TempDir::new().unwrap();
    let mut preset = export::default_config().presets.remove(0);
    let input = proj.compile_input(&preset).unwrap();
    let fonts = export::pdf::bundled_fonts();

    let html_path = out_dir.path().join("book.html");
    preset.format = CompileFormat::Html;
    compile_to(&input, &preset, &html_path, &StdFs, fonts, 1, &mut |_| {}).unwrap();
    let html = fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("<ruby>Lentera<rp>(</rp><rt lang=\"ja\">ランタン</rt><rp>)</rp></ruby>"));
    assert!(html.contains("<ruby lang=\"ja\">東京<rp>(</rp><rt>とうきょう</rt><rp>)</rp></ruby>"));
    assert!(html.contains("{keep|this}"));

    let md_path = out_dir.path().join("book.md");
    preset.format = CompileFormat::Md;
    compile_to(&input, &preset, &md_path, &StdFs, fonts, 2, &mut |_| {}).unwrap();
    let md = fs::read_to_string(&md_path).unwrap();
    assert!(md.contains("{Lentera|ランタン}"));
    assert!(md.contains("\\{keep\\|this\\}"));

    let docx_path = out_dir.path().join("book.docx");
    preset.format = CompileFormat::Docx;
    compile_to(&input, &preset, &docx_path, &StdFs, fonts, 3, &mut |_| {}).unwrap();
    let docx_bytes = fs::read(&docx_path).unwrap();
    let parsed = ooxml::read_docx_bytes(&docx_bytes, DocxReadOptions::default()).unwrap();
    let mut used_notes = Vec::new();
    let mut warnings = Vec::new();
    let rendered: String = parsed
        .paras
        .iter()
        .map(|p| {
            ooxml::md::render_paragraph(
                p,
                ooxml::md::RenderMode::Accepted,
                &parsed.comments,
                &HashMap::new(),
                &mut used_notes,
                &mut warnings,
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    assert!(rendered.contains("{Lentera|ランタン}"));
    assert!(rendered.contains("{東京|とうきょう}"));
    assert!(rendered.contains("\\{keep|this}"));

    let (review, _session) = docx_review::inspect_docx(&proj, &docx_path).unwrap();
    assert!(!review.scenes.is_empty());
    assert!(
        review.scenes.iter().all(|s| s.changes.is_empty()),
        "unedited ruby DOCX should produce zero false diffs"
    );

    let edited_docx_path = out_dir.path().join("book-edited.docx");
    {
        use std::io::{Cursor, Read, Write};
        let mut zin = zip::ZipArchive::new(Cursor::new(&docx_bytes)).unwrap();
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zout = zip::ZipWriter::new(&mut buf);
            for i in 0..zin.len() {
                let mut f = zin.by_index(i).unwrap();
                let name = f.name().to_string();
                let mut data = Vec::new();
                f.read_to_end(&mut data).unwrap();
                if name == "word/document.xml" {
                    let xml = String::from_utf8(data)
                        .unwrap()
                        .replace(" glowed near ", " shone near ");
                    data = xml.into_bytes();
                }
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated);
                zout.start_file(&name, opts).unwrap();
                zout.write_all(&data).unwrap();
            }
            zout.finish().unwrap();
        }
        fs::write(&edited_docx_path, buf.into_inner()).unwrap();
    }
    let (edited_review, _edited_session) =
        docx_review::inspect_docx(&proj, &edited_docx_path).unwrap();
    let ruby_changes: Vec<_> = edited_review
        .scenes
        .iter()
        .flat_map(|s| s.changes.iter())
        .collect();
    assert!(
        !ruby_changes.is_empty(),
        "edited ruby paragraph should produce a review item"
    );
    assert!(
        ruby_changes
            .iter()
            .all(|c| c.advisory_only && c.lossy && !c.default_included),
        "edits in a ruby paragraph must be advisory-only: {ruby_changes:?}"
    );

    let pdf_path = out_dir.path().join("book.pdf");
    preset.format = CompileFormat::Pdf;
    let pdf_res = compile_to(&input, &preset, &pdf_path, &StdFs, fonts, 4, &mut |_| {}).unwrap();
    assert!(pdf_path.exists());
    assert!(fs::metadata(&pdf_path).unwrap().len() > 500);
    assert!(
        !pdf_res
            .warnings
            .iter()
            .any(|w| format!("{w:?}").contains("was ignored")),
        "Typst must never drop inline ruby blocks"
    );
}

#[test]
fn series_registry_scans_pull_and_create_book_end_to_end() {
    let app_data = TempDir::new().unwrap();
    let reg_path = app_data.path().join("series.yaml");

    let book1_dir = TempDir::new().unwrap();
    let book1_path = book1_dir.path().join("book1");
    let mut book1 = Project::create(&book1_path, "Book One").unwrap();
    let b1_snap = book1.snapshot().unwrap();
    let b1_id = b1_snap.project.id;
    let b1_root = b1_snap.tree.manuscript.id;
    let b1_scene = book1
        .node_create(&b1_root, NodeKind::Doc, "Ch 1", None, None)
        .unwrap();
    write_body(&mut book1, &b1_scene.id, "One two three four five.");
    let mara = book1
        .codex_create(
            CodexKind::Character,
            "Mara",
            &[Alias {
                text: "M.".into(),
                case: AliasCase::Insensitive,
                disabled: false,
            }],
            None,
        )
        .unwrap();
    book1
        .codex_set(
            &mara.id,
            &CodexPatch {
                summary: Some(Some("Harbour keeper".into())),
                ..Default::default()
            },
        )
        .unwrap();
    write_body(&mut book1, &mara.id, "Keeps the lantern key.");

    let book2_dir = TempDir::new().unwrap();
    let book2_path = book2_dir.path().join("book2");
    let hist2_dir = TempDir::new().unwrap();
    let mut book2 = Project::create(&book2_path, "Book Two").unwrap();
    with_history(&mut book2, hist2_dir.path());
    let b2_snap = book2.snapshot().unwrap();
    let b2_id = b2_snap.project.id;
    let b2_inst = b2_snap.open.unwrap().instance;
    let b2_root = b2_snap.tree.manuscript.id;
    let b2_scene = book2
        .node_create(&b2_root, NodeKind::Doc, "Ch 1", None, None)
        .unwrap();
    write_body(&mut book2, &b2_scene.id, "Six seven eight.");

    let mut reg = series::registry::load_registry(&reg_path).unwrap();
    let ser_id = series::generate_series_id(|_| false);
    reg.series.push(SeriesRecord {
        id: ser_id.clone(),
        title: "Harbour Trilogy".into(),
        books: vec![
            SeriesBookLink {
                project_id: b1_id.clone(),
                path: series::registry::canonical_path_string(&book1_path),
                book_number: Some("1".into()),
                last_known_title: "Book One".into(),
            },
            SeriesBookLink {
                project_id: b2_id.clone(),
                path: series::registry::canonical_path_string(&book2_path),
                book_number: Some("2".into()),
                last_known_title: "Book Two".into(),
            },
        ],
    });
    series::registry::save_registry(&reg_path, &reg).unwrap();
    let reloaded = series::registry::load_registry(&reg_path).unwrap();
    assert_eq!(reloaded.series.len(), 1);
    let rec = &reloaded.series[0];

    let mut cache = series::scan::ScanCache::default();
    let ov = series::scan::scan_overview(rec, Some(&book2), &mut cache);
    assert_eq!(ov.books.len(), 2);
    assert_eq!(ov.total_words, 8);

    let codex_snap = series::scan::scan_codex(rec, Some(&book2));
    assert_eq!(codex_snap.groups.len(), 1);
    assert_eq!(codex_snap.groups[0].title, "Mara");
    assert_eq!(codex_snap.groups[0].entries.len(), 1);

    let detail = series::scan::read_codex_detail(rec, &b1_id, &mara.id, Some(&book2)).unwrap();
    assert_eq!(detail.body.trim(), "Keeps the lantern key.");

    let shared = book2.shared();
    let pull_res = series::pull::pull_codex_entry(
        &shared,
        rec,
        &SeriesPullRequest {
            series_id: ser_id.clone(),
            expected_instance: b2_inst.clone(),
            source_project_id: b1_id.clone(),
            source_entry_id: mara.id.clone(),
            expected_source_file_hash: detail.file_hash.clone(),
            mode: SeriesPullMode::Copy,
            target_entry_id: None,
            expected_target_file_hash: None,
            fields: SeriesPullFields {
                title: true,
                aliases: true,
                summary: true,
                body: true,
                meta: false,
                family: false,
                name: false,
                link: false,
                portrait: false,
            },
        },
    )
    .unwrap();
    let pulled = pull_res.entry.as_ref().expect("pulled entry");
    assert_eq!(pulled.title, "Mara");
    assert_eq!(pulled.summary.as_deref(), Some("Harbour keeper"));

    let b2_mara_detail =
        series::scan::read_codex_detail(rec, &b2_id, &pulled.id, Some(&book2)).unwrap();
    let update_res = series::pull::pull_codex_entry(
        &shared,
        rec,
        &SeriesPullRequest {
            series_id: ser_id.clone(),
            expected_instance: b2_inst.clone(),
            source_project_id: b1_id.clone(),
            source_entry_id: mara.id.clone(),
            expected_source_file_hash: detail.file_hash.clone(),
            mode: SeriesPullMode::Update,
            target_entry_id: Some(pulled.id.clone()),
            expected_target_file_hash: Some(b2_mara_detail.file_hash),
            fields: SeriesPullFields {
                title: true,
                aliases: false,
                summary: true,
                body: true,
                meta: false,
                family: false,
                name: false,
                link: false,
                portrait: false,
            },
        },
    )
    .unwrap();
    assert!(update_res.doc_change.is_some());

    let stale = series::pull::pull_codex_entry(
        &shared,
        rec,
        &SeriesPullRequest {
            series_id: ser_id.clone(),
            expected_instance: b2_inst.clone(),
            source_project_id: b1_id.clone(),
            source_entry_id: mara.id.clone(),
            expected_source_file_hash: "deadbeef".into(),
            mode: SeriesPullMode::Copy,
            target_entry_id: None,
            expected_target_file_hash: None,
            fields: SeriesPullFields {
                title: true,
                aliases: false,
                summary: false,
                body: false,
                meta: false,
                family: false,
                name: false,
                link: false,
                portrait: false,
            },
        },
    );
    assert!(stale.is_err());

    let book3_dir = TempDir::new().unwrap();
    let book3_path = book3_dir.path().join("book3");
    let created_book = series::create::create_series_book_staged(
        rec,
        &SeriesCreateBookRequest {
            series_id: ser_id.clone(),
            dest_path: book3_path.to_string_lossy().into_owned(),
            title: "Book Three".into(),
            book_number: Some("3".into()),
            lang: Some("en".into()),
            seed_from_project_id: Some(b1_id.clone()),
            seed_codex: true,
            seed_calendar: true,
        },
        &book3_path,
    )
    .unwrap();
    assert_eq!(created_book.seeded_entries, 1);

    let tl = series::scan::scan_timeline(rec, Some(&book2));
    assert!(tl.calendars_compatible);

    let regen = book2.project_regenerate_id(&b2_inst).unwrap();
    assert_ne!(regen.id, b2_id);
}

#[test]
fn furigana_utf8_backslash_and_replace_group_and_ooxml_revisions_and_flanking() {
    let hostile = "Before \\漢 and \\é and \\🎉 then {東京|とうきょう} and \\";
    let spans = furigana::spans(hostile);
    assert_eq!(spans.len(), 1);
    assert_eq!(&hostile[spans[0].base.clone()], "東京");
    let proj = project_base_only(hostile);
    assert!(proj.text.contains("東京"));
    assert!(counts::count(hostile).words > 0);

    let (_tmp, mut proj_book) = make_temp_project("Replace Group Test");
    let root = proj_book.snapshot().unwrap().tree.manuscript.id;
    let doc = proj_book
        .node_create(&root, NodeKind::Doc, "Group", None, None)
        .unwrap();
    write_body(&mut proj_book, &doc.id, "Word {aa|えー} end.");

    let q = SearchQuery {
        text: "a".into(),
        regex: false,
        case: false,
        whole_word: false,
        fields: vec![TextScope::Body],
        scope: SearchScope::Manuscript,
    };
    let preview = proj_book.replace_preview(&q, "").unwrap();
    assert_eq!(preview.total, 0);
    assert_eq!(preview.skipped_ruby_boundary, 2);

    let applied_all = proj_book.replace_apply(&q, "", None).unwrap();
    assert_eq!(applied_all.replaced, 0);
    assert_eq!(applied_all.skipped_ruby_boundary, 2);
    assert_eq!(
        proj_book.doc_read(&doc.id).unwrap().body,
        "Word {aa|えー} end."
    );

    let found = proj_book.search(&q).unwrap();
    assert_eq!(found.total, 2);
    let first_hit = &found.docs[0].hits[0];
    let one_ref = crate::model::HitRef {
        doc: doc.id.clone(),
        field: first_hit.field,
        start: first_hit.start,
        end: first_hit.end,
    };
    let applied_one = proj_book.replace_apply(&q, "", Some(&[one_ref])).unwrap();
    assert_eq!(applied_one.replaced, 1);
    assert_eq!(applied_one.skipped_ruby_boundary, 0);
    assert_eq!(
        proj_book.doc_read(&doc.id).unwrap().body,
        "Word {a|えー} end."
    );

    write_body(
        &mut proj_book,
        &doc.id,
        "**{Lentera|ランタン}**nya\n\nは**{漢字|かんじ}**を",
    );
    let mut preset = export::default_config().presets.remove(0);
    preset.format = CompileFormat::Html;
    let out_dir = TempDir::new().unwrap();
    let html_p = out_dir.path().join("flank.html");
    let inp = proj_book.compile_input(&preset).unwrap();
    compile_to(
        &inp,
        &preset,
        &html_p,
        &StdFs,
        export::pdf::bundled_fonts(),
        1,
        &mut |_| {},
    )
    .unwrap();
    let html = fs::read_to_string(&html_p).unwrap();
    assert!(
        !html.contains("<strong>"),
        "punctuation-letter boundary should not produce strong: {html}"
    );

    let mixed_doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p>
<w:r><w:ruby><w:rubyPr/><w:rt><w:r><w:t>かんじ</w:t></w:r></w:rt><w:rubyBase><w:del w:id="1" w:author="Ed"><w:r><w:delText>旧</w:delText></w:r></w:del><w:ins w:id="2" w:author="Ed"><w:r><w:t>新</w:t></w:r></w:ins></w:rubyBase></w:ruby></w:r>
</w:p></w:body></w:document>"#;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        use std::io::Write;
        let mut zw = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("[Content_Types].xml", opts).unwrap();
        zw.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
        zw.start_file("_rels/.rels", opts).unwrap();
        zw.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#).unwrap();
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(mixed_doc_xml.as_bytes()).unwrap();
        zw.finish().unwrap();
    }
    let parsed = ooxml::read_docx_bytes(&buf.into_inner(), DocxReadOptions::default()).unwrap();
    assert!(
        parsed
            .warnings
            .iter()
            .any(|w| w.kind == ooxml::DocxWarningKind::CriticFallback)
    );
    let mut notes = Vec::new();
    let mut warns = Vec::new();
    let acc = ooxml::md::render_paragraph(
        &parsed.paras[0],
        ooxml::md::RenderMode::Accepted,
        &parsed.comments,
        &HashMap::new(),
        &mut notes,
        &mut warns,
    );
    let rej = ooxml::md::render_paragraph(
        &parsed.paras[0],
        ooxml::md::RenderMode::Rejected,
        &parsed.comments,
        &HashMap::new(),
        &mut notes,
        &mut warns,
    );
    assert!(acc.contains('新') && !acc.contains('旧'), "accepted={acc}");
    assert!(rej.contains('旧') && !rej.contains('新'), "rejected={rej}");

    let fn_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="1"><w:p><w:r><w:t>Keep </w:t></w:r><w:del w:id="3" w:author="Ed"><w:r><w:ruby><w:rubyPr/><w:rt><w:r><w:t>けす</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>消</w:t></w:r></w:rubyBase></w:ruby></w:r></w:del><w:r><w:ruby><w:rubyPr/><w:rt><w:r><w:t>のこす</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>残</w:t></w:r></w:rubyBase></w:ruby></w:r></w:p></w:footnote></w:footnotes>"#;
    let fn_doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Body</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p></w:body></w:document>"#;
    let mut fn_buf = std::io::Cursor::new(Vec::new());
    {
        use std::io::Write;
        let mut zw = zip::ZipWriter::new(&mut fn_buf);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("[Content_Types].xml", opts).unwrap();
        zw.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/></Types>"#).unwrap();
        zw.start_file("_rels/.rels", opts).unwrap();
        zw.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#).unwrap();
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(fn_doc_xml.as_bytes()).unwrap();
        zw.start_file("word/footnotes.xml", opts).unwrap();
        zw.write_all(fn_xml.as_bytes()).unwrap();
        zw.finish().unwrap();
    }
    let fn_parsed =
        ooxml::read_docx_bytes(&fn_buf.into_inner(), DocxReadOptions::default()).unwrap();
    let fn_text = fn_parsed
        .footnotes
        .get("1")
        .map(|f| f.text.as_str())
        .unwrap_or("");
    assert!(
        !fn_text.contains('消'),
        "deleted footnote ruby leaked: {fn_text}"
    );
    assert!(
        fn_text.contains("{残|のこす}"),
        "live footnote ruby missing: {fn_text}"
    );

    let many_bad = format!("{}aaa", "{aa|r} ".repeat(500));
    write_body(&mut proj_book, &doc.id, &many_bad);
    let preview_agree = proj_book.replace_preview(&q, "").unwrap();
    assert_eq!(preview_agree.total, 3);
    assert!(!preview_agree.truncated);
    assert_eq!(preview_agree.skipped_ruby_boundary, 1000);
    let apply_agree = proj_book.replace_apply(&q, "", None).unwrap();
    assert_eq!(apply_agree.replaced, 3);
    assert_eq!(apply_agree.skipped_ruby_boundary, 1000);

    write_body(&mut proj_book, &doc.id, "{aa|r--}");
    let critic_prev = proj_book.replace_preview(&q, "-").unwrap();
    assert_eq!(critic_prev.total, 0);
    assert_eq!(critic_prev.skipped_ruby_boundary, 2);

    let interleaved = format!("{{abbc{}|r}}", "x".repeat(27));
    write_body(&mut proj_book, &doc.id, &interleaved);
    let q_inter = SearchQuery {
        text: "(a|bb|c)".into(),
        regex: true,
        case: true,
        whole_word: false,
        fields: vec![TextScope::Body],
        scope: SearchScope::Manuscript,
    };
    let inter_prev = proj_book.replace_preview(&q_inter, "$1$1").unwrap();
    assert_eq!(inter_prev.total, 0);
    assert_eq!(inter_prev.skipped_ruby_boundary, 3);
    let inter_apply = proj_book.replace_apply(&q_inter, "$1$1", None).unwrap();
    assert_eq!(inter_apply.replaced, 0);
    assert_eq!(inter_apply.skipped_ruby_boundary, 3);
    assert_eq!(proj_book.doc_read(&doc.id).unwrap().body, interleaved);
}

#[test]
fn series_pull_preserves_unselected_frontmatter_and_timeline_reads_long_scenes_and_hardening() {
    let (_t1, mut book1) = make_temp_project("Source Book");
    let (_t2, mut book2) = make_temp_project("Target Book");
    let b1_snap = book1.snapshot().unwrap();
    let b2_snap = book2.snapshot().unwrap();
    let b1_id = b1_snap.project.id.clone();
    let b2_id = b2_snap.project.id.clone();
    let b2_inst = b2_snap.open.as_ref().unwrap().instance.clone();

    let b1_ms = b1_snap.tree.manuscript.id.clone();
    let long_scene = book1
        .node_create(&b1_ms, NodeKind::Doc, "Long Dated Scene", None, None)
        .unwrap();
    let long_body = "x".repeat(40 * 1024);
    write_body(&mut book1, &long_scene.id, &long_body);
    let long_path = Path::new(&b1_snap.project.root)
        .join(&book1.snapshot().unwrap().tree.manuscript.children[0].path);
    let long_raw = fs::read_to_string(&long_path).unwrap();
    let patched_long = long_raw.replacen("---\n", "---\nmeta:\n  when: \"2025-05-01\"\n", 1);
    fs::write(&long_path, patched_long).unwrap();

    let src_entry = book1
        .codex_create(CodexKind::Character, "Mara", &[], None)
        .unwrap();
    book1
        .codex_set(
            &src_entry.id,
            &CodexPatch {
                summary: Some(Some("Updated summary from book 1".into())),
                tint: Some(Some(crate::model::Ink::Shu)),
                ..Default::default()
            },
        )
        .unwrap();

    let dst_entry = book2
        .codex_create(CodexKind::Character, "Mara", &[], None)
        .unwrap();
    let dst_rel = dst_entry
        .entries
        .iter()
        .find(|e| e.id == dst_entry.id)
        .unwrap()
        .path
        .clone();
    let dst_abs = Path::new(&b2_snap.project.root).join(&dst_rel);
    let custom_raw = format!(
        "---\nid: {}\ntitle: Mara\nkind: character\naliases: [{{ text: \"Lady M\", note: \"keep-custom-alias-prop\" }}]\ntint: custom_unknown_ink\nportrait_focus: [0.1234, 0.5678]\nlabel: Lead\nstatus: Revised\nsynopsis: Keep this synopsis\nkeywords: [alpha, beta]\ntarget: 1200\ncustom_ext: preserve-me\nsummary: Old summary\n---\nOriginal target body.\n",
        dst_entry.id
    );
    fs::write(&dst_abs, &custom_raw).unwrap();
    let _ = book2.doc_read(&dst_entry.id).unwrap();

    let reg_dir = TempDir::new().unwrap();
    let reg_path = reg_dir.path().join("series.json");
    let mut reg = series::registry::SeriesRegistry::default();
    let ser_id = reg
        .create_series(
            "Hardening Cycle",
            None,
            Some(SeriesBookLink {
                project_id: b1_id.clone(),
                path: b1_snap.project.root.clone(),
                book_number: Some("1".into()),
                last_known_title: "Source Book".into(),
            }),
        )
        .unwrap()
        .id
        .clone();
    reg.link_book(
        &ser_id,
        SeriesBookLink {
            project_id: b2_id.clone(),
            path: b2_snap.project.root.clone(),
            book_number: Some("2".into()),
            last_known_title: "Target Book".into(),
        },
    )
    .unwrap();
    series::registry::save_registry(&reg_path, &reg).unwrap();
    let rec = reg.find(&ser_id).unwrap();

    let tl = series::scan::scan_timeline(rec, Some(&book2));
    assert!(
        tl.items.iter().any(|i| i.title == "Long Dated Scene"),
        "40 KiB closed scene with meta.when must appear in timeline: {:?}",
        tl.items
    );

    let src_detail =
        series::scan::read_codex_detail(rec, &b1_id, &src_entry.id, Some(&book2)).unwrap();
    let dst_detail =
        series::scan::read_codex_detail(rec, &b2_id, &dst_entry.id, Some(&book2)).unwrap();
    let shared = book2.shared();

    let unauth = series::pull::pull_codex_entry_guarded(
        &shared,
        rec,
        &SeriesPullRequest {
            series_id: ser_id.clone(),
            expected_instance: b2_inst.clone(),
            source_project_id: b1_id.clone(),
            source_entry_id: src_entry.id.clone(),
            expected_source_file_hash: src_detail.file_hash.clone(),
            mode: SeriesPullMode::Update,
            target_entry_id: Some(dst_entry.id.clone()),
            expected_target_file_hash: Some(dst_detail.file_hash.clone()),
            fields: SeriesPullFields {
                title: false,
                aliases: false,
                summary: true,
                body: false,
                meta: false,
                family: false,
                name: false,
                link: false,
                portrait: false,
            },
        },
        &|| false,
    );
    assert!(unauth.is_err());

    let updated = series::pull::pull_codex_entry(
        &shared,
        rec,
        &SeriesPullRequest {
            series_id: ser_id.clone(),
            expected_instance: b2_inst.clone(),
            source_project_id: b1_id.clone(),
            source_entry_id: src_entry.id.clone(),
            expected_source_file_hash: src_detail.file_hash.clone(),
            mode: SeriesPullMode::Update,
            target_entry_id: Some(dst_entry.id.clone()),
            expected_target_file_hash: Some(dst_detail.file_hash.clone()),
            fields: SeriesPullFields {
                title: false,
                aliases: false,
                summary: true,
                body: false,
                meta: false,
                family: false,
                name: false,
                link: false,
                portrait: false,
            },
        },
    )
    .unwrap();
    assert!(updated.partial_failure.is_none());
    let after_raw = fs::read_to_string(&dst_abs).unwrap();
    assert!(after_raw.contains("Updated summary from book 1"));
    assert!(after_raw.contains("label: Lead"));
    assert!(after_raw.contains("status: Revised"));
    assert!(after_raw.contains("synopsis: Keep this synopsis"));
    assert!(after_raw.contains("target: 1200"));
    assert!(after_raw.contains("custom_ext: preserve-me"));
    assert!(after_raw.contains("keep-custom-alias-prop"));
    assert!(after_raw.contains("tint: custom_unknown_ink"));
    assert!(after_raw.contains("0.1234") && after_raw.contains("0.5678"));
    assert!(!after_raw.contains("tint: shu"));
    assert!(after_raw.ends_with("Original target body.\n"));

    let nested_dest = Path::new(&b1_snap.project.root)
        .join("manuscript")
        .join("NestedBook");
    let nested_err = series::create::create_series_book_staged(
        rec,
        &SeriesCreateBookRequest {
            series_id: ser_id.clone(),
            dest_path: nested_dest.to_string_lossy().into_owned(),
            title: "Nested".into(),
            book_number: Some("3".into()),
            lang: Some("en".into()),
            seed_from_project_id: None,
            seed_codex: false,
            seed_calendar: false,
        },
        &nested_dest,
    );
    assert!(nested_err.is_err());

    #[cfg(unix)]
    {
        let sym_dir = TempDir::new().unwrap();
        let sym_root = sym_dir.path().join("sym-book");
        std::os::unix::fs::symlink(&b1_snap.project.root, &sym_root).unwrap();
        let insp = series::scan::inspect_book_dir(&sym_root, Some(&b1_id), "Sym");
        assert_eq!(insp.status, crate::model::SeriesBookStatus::Unreadable);

        let sym_assets_target = TempDir::new().unwrap();
        let sym_assets = Path::new(&b2_snap.project.root).join("_assets");
        if sym_assets.exists() {
            fs::remove_dir_all(&sym_assets).unwrap();
        }
        std::os::unix::fs::symlink(sym_assets_target.path(), &sym_assets).unwrap();
        let png_bytes: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
            0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let (res, landed, _) = shared
            .lock_inner()
            .asset_add_for_pull("p.png", png_bytes, &|| true);
        assert!(res.is_err() && !landed);
        fs::remove_file(&sym_assets).unwrap();
    }

    let dup_reg_path = reg_dir.path().join("bad-series.json");
    fs::write(
        &dup_reg_path,
        r#"{"version":1,"series":[{"id":"ser_00000001","title":"A","books":[{"project_id":"dup1","path":"/a","last_known_title":"A"},{"project_id":"dup1","path":"/b","last_known_title":"B"}]}]}"#,
    )
    .unwrap();
    assert!(series::registry::load_registry(&dup_reg_path).is_err());

    #[cfg(feature = "sync")]
    {
        book2.set_open_binding(crate::model::OpenBinding::Mismatched, "k");
        assert!(book2.project_regenerate_id(&b2_inst).is_err());
    }
}
