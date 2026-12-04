use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use quick_xml::events::Event;
use typst::layout::{Frame, FrameItem, Point};
use typst_layout::PagedDocument;

use super::compile::fixture_book;
use crate::core::export::ir::{self, Book, Division};
use crate::core::export::{self, docx, epub, html, hyphen_id, md, pdf};
use crate::core::model::{CompileFormat, CompileParagraphs, CompilePreset, PageSize};

const HOSTILE: &str = "<tag> & \"double\" 'single' {braces} # $ * _ ` [square] @ // /* \\ {{title}} #set page(width: 1cm)";
const MODIFIED: &str = "2026-01-01T00:00:00Z";

fn squeeze(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{ad}')
        .collect()
}

#[derive(Default)]
pub(super) struct Xml {
    pub text: String,
    pub ids: Vec<String>,
    pub hrefs: Vec<String>,
    pub elements: Vec<(String, HashMap<String, String>)>,
}

pub(super) fn xml(xml: &str) -> Result<Xml, String> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut out = Xml::default();
    let (mut depth, mut roots) = (0i32, 0);
    loop {
        let ev = r
            .read_event()
            .map_err(|e| format!("{e} at {}", r.buffer_position()))?;
        let start = |e: &quick_xml::events::BytesStart, out: &mut Xml| -> Result<(), String> {
            let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
            let mut attrs = HashMap::new();
            for a in e.attributes() {
                let a = a.map_err(|e| e.to_string())?;
                let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                let value = a
                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map_err(|e| e.to_string())?
                    .into_owned();
                match key.as_str() {
                    "id" => out.ids.push(value.clone()),
                    "href" => out.hrefs.push(value.clone()),
                    _ => {}
                }
                attrs.insert(key, value);
            }
            out.elements.push((name, attrs));
            Ok(())
        };
        match ev {
            Event::Start(e) => {
                if depth == 0 {
                    roots += 1;
                }
                depth += 1;
                start(&e, &mut out)?;
            }
            Event::Empty(e) => {
                if depth == 0 {
                    roots += 1;
                }
                start(&e, &mut out)?;
            }
            Event::End(_) => depth -= 1,
            Event::Text(t) => out.text.push_str(&t.decode().map_err(|e| e.to_string())?),
            Event::CData(t) => out.text.push_str(&String::from_utf8_lossy(&t)),
            Event::GeneralRef(g) => {
                if g.is_char_ref() {
                    let c = g.resolve_char_ref().map_err(|e| e.to_string())?;
                    out.text.extend(c);
                } else {
                    let name = g.decode().map_err(|e| e.to_string())?;
                    out.text.push(match name.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        other => return Err(format!("unknown entity &{other};")),
                    });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 || roots != 1 {
        return Err(format!("unbalanced: depth {depth}, {roots} roots"));
    }
    let mut seen = HashSet::new();
    for id in &out.ids {
        if !seen.insert(id) {
            return Err(format!("duplicate id {id}"));
        }
    }
    Ok(out)
}

pub(super) fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>, zip::CompressionMethod)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("a zip");
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (f.name().to_string(), data, f.compression())
        })
        .collect()
}

pub(super) fn entry(files: &[(String, Vec<u8>, zip::CompressionMethod)], name: &str) -> String {
    let (_, data, _) = files
        .iter()
        .find(|(n, ..)| n == name)
        .unwrap_or_else(|| panic!("no {name}"));
    String::from_utf8(data.clone()).unwrap()
}

#[test]
fn markdown() {
    let (en, _) = fixture_book("en", CompileFormat::Md);
    let (id, _) = fixture_book("id", CompileFormat::Md);
    let out = String::from_utf8(md::render(&en, "book-images")).unwrap();
    insta::assert_snapshot!("compile_md_en", out);
    assert_eq!(
        out.as_bytes(),
        md::render(&id, "book-images"),
        "Markdown has no language"
    );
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
        bodies: HashMap::from([("md".to_string(), out.clone())]),
        paths: HashMap::new(),
        root: std::path::PathBuf::new(),
        suggestions: Default::default(),
        comments: Default::default(),
    };
    let back = ir::build(&input, false, &mut |_, _| {});
    let Division::Chapter(c) = &back.divisions[0] else {
        panic!()
    };
    let text = ir::blocks_text(&c.scenes[0].blocks);
    assert!(text.contains(HOSTILE), "{text}");
    assert_eq!(back.notes.len(), en.notes.len());
    assert_eq!(back.images, 3);
    assert_eq!(out.matches("](book-images/").count(), 3);
    let files = md::image_files(&en, "book-images");
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "book-images/harbour-84e91f59d0ab.png",
            "book-images/lantern-307fe4b1130c.jpg"
        ]
    );
}

#[test]
fn html_is_strict_xhtml_with_working_notes() {
    let data_uri = regex::Regex::new(r"(base64,[A-Za-z0-9+/]{16})[A-Za-z0-9+/=]*").unwrap();
    for lang in ["en", "id"] {
        let (book, preset) = fixture_book(lang, CompileFormat::Html);
        let out = String::from_utf8(html::render(&book, &preset)).unwrap();
        let short = data_uri.replace_all(&out, "$1…");
        insta::assert_snapshot!(format!("compile_html_{lang}"), short);
        assert!(out.starts_with("<!DOCTYPE html>\n"));
        let x = xml(&out).unwrap_or_else(|e| panic!("{lang}: {e}"));
        let root = &x.elements[0];
        assert_eq!(root.0, "html");
        assert_eq!(root.1["lang"], lang);
        assert_eq!(out.matches("<style>").count(), 1);
        assert_eq!(out.matches("<img ").count(), 3);
        assert_eq!(
            out.matches("src=").count(),
            out.matches("src=\"data:image/").count()
        );
        assert_eq!(out.matches("src=\"data:image/png;base64,").count(), 2);
        assert_eq!(out.matches("src=\"data:image/jpeg;base64,").count(), 1);
        assert!(out.contains("width=\"120\" height=\"80\""));
        assert!(out.contains("<figcaption>The harbour at dusk</figcaption>"));
        assert_eq!(
            out.matches("<figcaption>").count(),
            2,
            "none for an empty alt"
        );
        for banned in ["<script", "<link", "url(", "@import", "postcard"] {
            assert!(!out.contains(banned), "{banned}");
        }
        let ids: HashSet<&str> = x.ids.iter().map(String::as_str).collect();
        let local: Vec<&str> = x.hrefs.iter().filter_map(|h| h.strip_prefix('#')).collect();
        assert!(local.iter().filter(|h| h.starts_with("fn-")).count() >= 4);
        assert!(local.iter().filter(|h| h.starts_with("ref-")).count() >= 4);
        for h in local {
            assert!(ids.contains(h), "{lang}: #{h}");
        }
        assert!(
            squeeze(&x.text).contains(&squeeze(HOSTILE)),
            "{lang}: hostile text"
        );
        assert!(
            x.text.contains(HOSTILE),
            "{lang}: hostile text, spacing too"
        );
    }
}

#[test]
fn html_paragraph_styles() {
    let (book, mut preset) = fixture_book("en", CompileFormat::Html);
    preset.font = "EB \"Garamond\"".into();
    let book_css = html::css(&preset, true, false);
    assert!(book_css.contains("text-indent: 1.5em"));
    assert!(book_css.contains("font-family: \"EB \\22 Garamond\\22 \", serif"));
    preset.paragraphs = CompileParagraphs::Spaced;
    let out = String::from_utf8(html::render(&book, &preset)).unwrap();
    assert!(out.contains("p { margin: 0 0 1em; text-indent: 0; }"));
    assert!(out.contains("<hr class=\"scene-break\" />"));
}

fn normalised(xml: &str) -> String {
    let ids = regex::Regex::new(
        r#"(w14:paraId|w14:textId|w:rsid[A-Za-z]*)="[0-9A-Fa-f]+"|(r:id|r:embed)="rId(?:Hyperlink|Image)\d+""#,
    )
    .unwrap();
    ids.replace_all(xml, "$1$2=\"X\"")
        .replace("<w:p ", "\n<w:p ")
        .replace("<w:p>", "\n<w:p>")
}

type Para = (String, String, Option<String>, bool, Option<String>);

fn paragraphs(document: &str) -> Vec<Para> {
    let mut r = quick_xml::Reader::from_str(document);
    let mut out: Vec<Para> = Vec::new();
    let mut cur: Option<Para> = None;
    let mut in_t = false;
    let attr = |e: &quick_xml::events::BytesStart, key: &str| {
        e.attributes()
            .flatten()
            .find(|a| a.key.as_ref() == key.as_bytes())
            .map(|a| {
                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .unwrap()
                    .into_owned()
            })
    };
    loop {
        match r.read_event().unwrap() {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                b"w:p" => cur = Some(Default::default()),
                b"w:pStyle" => {
                    if let Some(p) = &mut cur {
                        p.0 = attr(&e, "w:val").unwrap_or_default();
                    }
                }
                b"w:ind" => {
                    if let Some(p) = &mut cur {
                        p.2 = attr(&e, "w:firstLine");
                    }
                }
                b"w:pageBreakBefore" => {
                    if let Some(p) = &mut cur {
                        p.3 = attr(&e, "w:val").is_none_or(|v| v != "false");
                    }
                }
                b"w:spacing" => {
                    if let Some(p) = &mut cur {
                        p.4 = attr(&e, "w:after").or(p.4.take());
                    }
                }
                b"w:t" => in_t = true,
                _ => {}
            },
            Event::Text(t) if in_t => {
                if let Some(p) = &mut cur {
                    p.1.push_str(&t.decode().unwrap());
                }
            }
            Event::GeneralRef(g) if in_t => {
                if let Some(p) = &mut cur {
                    p.1.push(match g.decode().unwrap().as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        _ => '\'',
                    });
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"w:t" => in_t = false,
                b"w:p" => out.extend(cur.take()),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

fn para<'a>(ps: &'a [Para], starts: &str) -> &'a Para {
    ps.iter()
        .find(|p| p.1.starts_with(starts))
        .unwrap_or_else(|| panic!("no paragraph starting {starts:?}"))
}

#[test]
fn docx_manuscript_format() {
    let (book, preset) = fixture_book("en", CompileFormat::Docx);
    let bytes = docx::render(&book, &preset).unwrap();
    assert!(bytes.starts_with(b"PK"));
    docx_rs::read_docx(&bytes).expect("docx-rs reads it back");
    let files = unzip(&bytes);
    let document = entry(&files, "word/document.xml");
    xml(&document).unwrap();
    insta::assert_snapshot!("compile_docx_document_en", normalised(&document));
    let styles = entry(&files, "word/styles.xml");
    let ids: Vec<&str> = styles
        .split("w:styleId=\"")
        .skip(1)
        .map(|s| &s[..s.find('"').unwrap()])
        .collect();
    assert_eq!(
        ids.len(),
        ids.iter().collect::<HashSet<_>>().len(),
        "unique style ids: {ids:?}"
    );
    for id in ["Title", "Heading1", "Heading2", "Heading3", "BodyText"] {
        let at = styles
            .find(&format!("w:styleId=\"{id}\""))
            .unwrap_or_else(|| panic!("style {id}"));
        let end = at + styles[at..].find("</w:style>").unwrap();
        assert!(
            styles[at..end].contains("w:ascii=\"Times New Roman\""),
            "{id}: {}",
            &styles[at..end]
        );
    }
    let ps = paragraphs(&document);
    assert_eq!(para(&ps, "The ferry left").2, None);
    assert_eq!(para(&ps, "She read the").2, None, "after a scene heading");
    assert_eq!(para(&ps, "Rain fell on").2.as_deref(), Some("720"));
    assert_eq!(para(&ps, "After the break").2, None, "after a scene break");
    assert_eq!(para(&ps, "Then she slept").2.as_deref(), Some("720"));
    assert!(ps.iter().any(|p| p.1 == "#"), "a # scene break");
    let breaks: Vec<&str> = ps.iter().filter(|p| p.3).map(|p| p.1.as_str()).collect();
    assert_eq!(
        breaks,
        [
            "Part One: Harbour",
            "The Ferry",
            "Pelabuhan",
            "Interlude",
            "Arrival",
            "Epilogue"
        ]
    );
    let notes = entry(&files, "word/footnotes.xml");
    let ids: Vec<i64> = regex::Regex::new(r#"<w:footnote w:id="(-?\d+)""#)
        .unwrap()
        .captures_iter(&notes)
        .map(|c| c[1].parse().unwrap())
        .filter(|n| *n >= 1)
        .collect();
    assert_eq!(ids, [1, 2, 3]);
    assert_eq!(document.matches("<w:footnoteReference").count(), 3);
    assert!(
        document.contains("<w:pgSz w:w=\"11906\" w:h=\"16838\""),
        "A4"
    );
    let header = files
        .iter()
        .filter(|(n, ..)| n.starts_with("word/header"))
        .map(|(_, d, _)| String::from_utf8_lossy(d).into_owned())
        .find(|h| h.contains("LANTERNS"))
        .expect("a header");
    assert!(
        header.contains("Lestari / LANTERNS ON THE WATER / "),
        "{header}"
    );
    assert!(header.contains("PAGE"));
    let text: String = ps
        .iter()
        .map(|p| p.1.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains(HOSTILE), "hostile text");
    let media: Vec<&(String, Vec<u8>, zip::CompressionMethod)> = files
        .iter()
        .filter(|(n, ..)| n.starts_with("word/media/") && !n.ends_with('/'))
        .collect();
    assert_eq!(
        media.len(),
        2,
        "{:?}",
        media.iter().map(|m| &m.0).collect::<Vec<_>>()
    );
    let jpg = std::fs::read(super::fixture_dir(
        "compile/_assets/lantern-307fe4b1130c.jpg",
    ))
    .unwrap();
    let png = std::fs::read(super::fixture_dir(
        "compile/_assets/harbour-84e91f59d0ab.png",
    ))
    .unwrap();
    assert!(media.iter().any(|m| m.0.ends_with(".jpeg") && m.1 == jpg));
    assert!(media.iter().any(|m| m.0.ends_with(".png") && m.1 == png));
    let rels = entry(&files, "word/_rels/document.xml.rels");
    for m in &media {
        let target = m.0.trim_start_matches("word/");
        assert!(rels.contains(&format!("Target=\"{target}\"")), "{target}");
    }
    assert_eq!(document.matches("<w:drawing>").count(), 3);
    assert!(
        document.contains("<wp:extent cx=\"731520\" cy=\"487680\""),
        "jpeg extent"
    );
    let text_w = docx::emu(docx::text_pt(PageSize::A4).0);
    assert_eq!(text_w, 5_731_510);
    assert!(
        document.contains(&format!("<wp:extent cx=\"{text_w}\" ")),
        "png extent"
    );
    assert!(ps.iter().any(|p| p.1 == "The harbour at dusk"), "a caption");
    let docx = docx_rs::read_docx(&bytes).unwrap();
    assert_eq!(docx.images.len(), 2, "read back");
}

#[test]
fn docx_spaced_paragraphs_page_sizes_and_numbers() {
    let (book, mut preset) = fixture_book("id", CompileFormat::Docx);
    preset.paragraphs = CompileParagraphs::Spaced;
    preset.running_heads = false;
    preset.page = PageSize::Letter;
    let bytes = docx::render(&book, &preset).unwrap();
    let files = unzip(&bytes);
    let document = entry(&files, "word/document.xml");
    let ps = paragraphs(&document);
    for start in ["The ferry left", "Rain fell on", "Then she slept"] {
        let p = para(&ps, start);
        assert_eq!(p.2, None, "{start}: no indent");
        assert_eq!(p.4.as_deref(), Some("240"), "{start}: 12 pt after");
    }
    assert!(
        document.contains("<w:pgSz w:w=\"12240\" w:h=\"15840\""),
        "Letter"
    );
    let footer = files
        .iter()
        .filter(|(n, ..)| n.starts_with("word/footer"))
        .map(|(_, d, _)| String::from_utf8_lossy(d).into_owned())
        .find(|f| f.contains("PAGE"))
        .expect("a page number footer");
    assert!(footer.contains("w:val=\"center\""));
    for (page, size) in [
        (PageSize::A5, (8391, 11906)),
        (PageSize::Trade, (8640, 12960)),
    ] {
        assert_eq!(docx::page_twips(page), size);
    }
}

pub(super) fn validate_epub(bytes: &[u8]) -> Vec<(String, Vec<u8>, zip::CompressionMethod)> {
    let files = unzip(bytes);
    assert_eq!(files[0].0, "mimetype", "mimetype first");
    assert_eq!(files[0].1, b"application/epub+zip");
    assert_eq!(
        files[0].2,
        zip::CompressionMethod::Stored,
        "mimetype stored"
    );
    let names: HashSet<&str> = files.iter().map(|(n, ..)| n.as_str()).collect();
    let container = entry(&files, "META-INF/container.xml");
    assert!(container.contains("full-path=\"OEBPS/content.opf\""));
    let opf = xml(&entry(&files, "OEBPS/content.opf")).unwrap();
    let mut manifest = HashMap::new();
    let mut spine = Vec::new();
    for (name, a) in &opf.elements {
        match name.as_str() {
            "item" => {
                assert!(
                    names.contains(format!("OEBPS/{}", a["href"]).as_str()),
                    "{}",
                    a["href"]
                );
                manifest.insert(a["id"].clone(), a["href"].clone());
            }
            "itemref" => spine.push(a["idref"].clone()),
            _ => {}
        }
    }
    for idref in &spine {
        assert!(manifest.contains_key(idref), "spine {idref}");
    }
    let mut ids: HashMap<String, HashSet<String>> = HashMap::new();
    let mut links = Vec::new();
    for href in manifest.values().filter(|h| h.ends_with(".xhtml")) {
        let x =
            xml(&entry(&files, &format!("OEBPS/{href}"))).unwrap_or_else(|e| panic!("{href}: {e}"));
        ids.insert(href.clone(), x.ids.into_iter().collect());
        links.extend(x.hrefs.into_iter().map(|l| (href.clone(), l)));
    }
    for (from, link) in links {
        if link.contains("://") || link.starts_with("mailto:") || link.ends_with(".css") {
            continue;
        }
        let (file, frag) = link.split_once('#').unwrap_or((link.as_str(), ""));
        let file = if file.is_empty() { from.as_str() } else { file };
        let there = ids
            .get(file)
            .unwrap_or_else(|| panic!("{from}: {link}: no file"));
        assert!(frag.is_empty() || there.contains(frag), "{from}: {link}");
    }
    files
}

#[test]
fn epub_structure_and_snapshots() {
    for lang in ["en", "id"] {
        let (book, preset) = fixture_book(lang, CompileFormat::Epub);
        let bytes = epub::render(&book, &preset, MODIFIED).unwrap();
        assert_eq!(
            bytes,
            epub::render(&book, &preset, MODIFIED).unwrap(),
            "deterministic"
        );
        let files = validate_epub(&bytes);
        let opf = entry(&files, "OEBPS/content.opf");
        assert!(opf.contains("<dc:title>Lanterns on the Water</dc:title>"));
        assert!(opf.contains("<dc:creator id=\"creator\">Ayu Lestari</dc:creator>"));
        assert!(opf.contains(&format!("<dc:language>{lang}</dc:language>")));
        assert!(opf.contains(&epub::identifier("cmpfix01")));
        insta::assert_snapshot!(format!("compile_epub_opf_{lang}"), opf);
        insta::assert_snapshot!(
            format!("compile_epub_nav_{lang}"),
            entry(&files, "OEBPS/nav.xhtml")
        );
        let chapter = entry(&files, "OEBPS/chapter-1.xhtml");
        insta::assert_snapshot!(format!("compile_epub_chapter1_{lang}"), chapter);
        let signs = xml(&entry(&files, "OEBPS/chapter-4.xhtml")).unwrap();
        assert!(signs.text.contains(HOSTILE), "{lang}: hostile text");
        let items: Vec<&str> = opf
            .lines()
            .filter(|l| l.contains("href=\"images/"))
            .collect();
        assert_eq!(items.len(), 2, "{items:?}");
        assert!(items[0].contains("media-type=\"image/png\""));
        assert!(items[1].contains("media-type=\"image/jpeg\""));
        assert_eq!(
            files
                .iter()
                .find(|(n, ..)| n == "OEBPS/images/lantern-307fe4b1130c.jpg")
                .unwrap()
                .1,
            std::fs::read(super::fixture_dir(
                "compile/_assets/lantern-307fe4b1130c.jpg"
            ))
            .unwrap()
        );
        let arrival = entry(&files, "OEBPS/chapter-4.xhtml");
        assert_eq!(arrival.matches("<img src=\"images/").count(), 3);
        assert!(arrival.contains("alt=\"\""));
        let pages: Vec<&str> = files
            .iter()
            .map(|(n, ..)| n.as_str())
            .filter(|n| n.ends_with(".xhtml"))
            .collect();
        assert_eq!(
            pages,
            [
                "OEBPS/nav.xhtml",
                "OEBPS/title.xhtml",
                "OEBPS/part-1.xhtml",
                "OEBPS/chapter-1.xhtml",
                "OEBPS/chapter-2.xhtml",
                "OEBPS/chapter-3.xhtml",
                "OEBPS/chapter-4.xhtml",
                "OEBPS/chapter-5.xhtml",
                "OEBPS/notes.xhtml"
            ]
        );
    }
}

fn runs(frame: &Frame, at: Point, out: &mut Vec<(f64, f64, String)>) {
    for (pos, item) in frame.items() {
        let p = at + *pos;
        match item {
            FrameItem::Group(g) => runs(
                &g.frame,
                p + Point::new(g.transform.tx, g.transform.ty),
                out,
            ),
            FrameItem::Text(t) => out.push((p.y.to_pt(), p.x.to_pt(), t.text.to_string())),
            _ => {}
        }
    }
}

pub(super) fn lines(doc: &PagedDocument) -> Vec<Vec<(f64, String)>> {
    doc.pages()
        .iter()
        .map(|page| {
            let mut r = Vec::new();
            runs(&page.frame, Point::zero(), &mut r);
            r.sort_by(|a, b| {
                (a.0.round() as i64, a.1 as i64).cmp(&(b.0.round() as i64, b.1 as i64))
            });
            let mut out: Vec<(f64, String)> = Vec::new();
            for (y, _, t) in r {
                match out.last_mut() {
                    Some((ly, lt)) if (*ly - y).abs() < 1.0 => lt.push_str(&t),
                    _ => out.push((y, t)),
                }
            }
            out
        })
        .collect()
}

pub(super) fn layout(book: &Book, preset: &CompilePreset) -> PagedDocument {
    pdf::layout(book, preset, pdf::bundled_fonts()).unwrap().0
}

#[test]
fn pdf_pages_fonts_and_input_are_stable() {
    let images = regex::Regex::new(r"/Subtype\s*/Image\b").unwrap();
    for lang in ["en", "id"] {
        let (book, preset) = fixture_book(lang, CompileFormat::Pdf);
        let (bytes, pages, warnings) = pdf::render(&book, &preset, pdf::bundled_fonts()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let (again, pages2, _) = pdf::render(&book, &preset, pdf::bundled_fonts()).unwrap();
        assert_eq!(pages, pages2, "{lang}: two compiles agree");
        assert_eq!(bytes, again, "{lang}: the same bytes");
        insta::assert_snapshot!(format!("compile_pdf_pages_{lang}"), pages.to_string());
        let data = pdf::book_json(&book, &preset, export::DEFAULT_FONT, pdf::bundled_fonts());
        insta::assert_snapshot!(
            format!("compile_pdf_input_{lang}"),
            format!(
                "{}\n---- /book.json ----\n{}",
                pdf::TEMPLATE,
                serde_json::to_string_pretty(&data).unwrap()
            )
        );
        let text = String::from_utf8_lossy(&bytes);
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(
            text.matches("/FontFile").count() >= 3,
            "{lang}: font programs"
        );
        for face in [
            "LibertinusSerif-Regular",
            "LibertinusSerif-Italic",
            "LibertinusSerif-Bold",
        ] {
            let subset = regex::Regex::new(&format!(r"/[A-Z]{{6}}\+{face}\b")).unwrap();
            assert!(subset.is_match(&text), "{lang}: {face} subset");
        }
        assert_eq!(images.find_iter(&text).count(), 2, "{lang}");
        let mut widths = Vec::new();
        fn walk(v: &serde_json::Value, out: &mut Vec<(String, f64)>) {
            match v {
                serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
                serde_json::Value::Object(o) => {
                    if o.get("t").and_then(|t| t.as_str()) == Some("image") {
                        out.push((
                            o["file"].as_str().unwrap().to_string(),
                            o["width_pt"].as_f64().unwrap(),
                        ));
                    }
                    o.values().for_each(|x| walk(x, out));
                }
                _ => {}
            }
        }
        walk(&data["divisions"], &mut widths);
        let text_w = (pdf::text_pt(PageSize::A5).0 * 100.0).round() / 100.0;
        assert_eq!(
            widths,
            [
                ("/assets/harbour-84e91f59d0ab.png".to_string(), text_w),
                ("/assets/lantern-307fe4b1130c.jpg".to_string(), 57.6),
                ("/assets/harbour-84e91f59d0ab.png".to_string(), text_w)
            ],
            "{lang}: the missing and the remote image aren't in the data"
        );
    }
}

#[test]
fn pdf_title_page_chapters_heads_and_numbers() {
    let (book, preset) = fixture_book("en", CompileFormat::Pdf);
    let doc = layout(&book, &preset);
    let pages = lines(&doc);
    let first: Vec<&str> = pages[0].iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(
        squeeze(&first.concat()),
        squeeze("Lanterns on the Water Ayu Lestari"),
        "{first:?}"
    );
    for title in [
        "Part One: Harbour",
        "The Ferry",
        "Pelabuhan",
        "Interlude",
        "Arrival",
        "Epilogue",
    ] {
        assert!(
            pages
                .iter()
                .skip(1)
                .any(|p| p.first().is_some_and(|(_, t)| t == title)),
            "{title} opens a page"
        );
    }
    let height = doc.pages()[1].frame.size().y.to_pt();
    for (i, p) in pages.iter().enumerate().skip(1) {
        let (y, t) = p.last().unwrap();
        assert!(*y > height - 60.0, "page {}: {t} at {y}", i + 1);
        assert_eq!(t, &(i + 1).to_string());
    }
}

#[test]
fn pdf_running_heads_title_even_chapter_odd() {
    let (mut book, preset) = fixture_book("en", CompileFormat::Pdf);
    let Division::Part { chapters, .. } = &mut book.divisions[0] else {
        panic!()
    };
    let blocks = chapters[0].scenes[0].blocks.clone();
    for _ in 0..12 {
        chapters[0].scenes[0].blocks.extend(blocks.clone());
    }
    let doc = layout(&book, &preset);
    let pages = lines(&doc);
    let mut checked = (0, 0);
    let opening = |p: &Vec<(f64, String)>| p.first().is_some_and(|(y, _)| *y > 50.0);
    for (i, p) in pages.iter().enumerate().skip(1) {
        if opening(p) {
            continue;
        }
        let n = i + 1;
        let (y, head) = &p[0];
        assert!(*y < 60.0, "page {n}: a head at the top ({head} at {y})");
        if n % 2 == 0 {
            assert_eq!(head, "Lanterns on the Water", "page {n}");
            checked.0 += 1;
        } else if n < 8 {
            assert_eq!(head, "The Ferry", "page {n}");
            checked.1 += 1;
        }
    }
    assert!(checked.0 >= 1 && checked.1 >= 1, "{checked:?}");
}

#[test]
fn pdf_page_sizes() {
    let (book, mut preset) = fixture_book("en", CompileFormat::Pdf);
    for (page, (w, h)) in [
        (PageSize::A5, (419.53, 595.28)),
        (PageSize::A4, (595.28, 841.89)),
        (PageSize::Letter, (612.0, 792.0)),
        (PageSize::Trade, (432.0, 648.0)),
    ] {
        preset.page = page;
        let doc = layout(&book, &preset);
        for p in doc.pages() {
            let s = p.frame.size();
            assert!(
                (s.x.to_pt() - w).abs() < 0.5 && (s.y.to_pt() - h).abs() < 0.5,
                "{page:?}: {s:?}"
            );
        }
    }
}

#[test]
fn pdf_hostile_text_and_a_missing_font() {
    for lang in ["en", "id"] {
        let (book, mut preset) = fixture_book(lang, CompileFormat::Pdf);
        preset.font = "No Such Family".into();
        let (doc, warnings) = pdf::layout(&book, &preset, pdf::bundled_fonts()).unwrap();
        assert_eq!(
            warnings,
            [crate::core::model::CompileWarning::FontMissing {
                font: "No Such Family".into()
            }]
        );
        let all: String = lines(&doc)
            .iter()
            .flatten()
            .map(|(_, t)| t.as_str())
            .collect();
        assert!(squeeze(&all).contains(&squeeze(HOSTILE)), "{lang}");
    }
}

fn narrow(lang: &str) -> Vec<Vec<(f64, String)>> {
    let (book, preset) = fixture_book(lang, CompileFormat::Pdf);
    let mut data = pdf::book_json(&book, &preset, export::DEFAULT_FONT, pdf::bundled_fonts());
    data["cfg"]["width"] = 62.0.into();
    data["cfg"]["x"] = 8.0.into();
    lines(&pdf::layout_data(&data, pdf::bundled_fonts(), &book).unwrap())
}

fn hyphenated(pages: &[Vec<(f64, String)>]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for p in pages {
        for w in p.windows(2) {
            let line = w[0].1.trim_end();
            if !line.ends_with(['\u{ad}', '-', '\u{2010}']) {
                continue;
            }
            let last = line.split_whitespace().last().unwrap_or("");
            let before: String = last.chars().filter(|c| c.is_alphanumeric()).collect();
            let next = w[1].1.split_whitespace().next().unwrap_or("");
            let after: String = next
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '\u{ad}')
                .filter(|c| c.is_alphanumeric())
                .collect();
            if !before.is_empty() && !after.is_empty() {
                out.push((before, after));
            }
        }
    }
    out
}

#[test]
fn pdf_hyphenates_english_and_indonesian() {
    let en = hyphenated(&narrow("en"));
    assert!(!en.is_empty(), "an English line ends with a hyphen");
    let id = hyphenated(&narrow("id"));
    assert!(!id.is_empty(), "an Indonesian line ends with a hyphen");
    for (before, after) in &id {
        let word = format!("{before}{after}");
        assert!(
            hyphen_id::hyphenation_breaks(&word).contains(&before.len()),
            "{before}-{after} is not a hyphen_id break"
        );
    }
    println!("en breaks: {en:?}\nid breaks: {id:?}");
}

#[test]
fn write_the_fixture_outputs() {
    let dir = std::env::var_os("KALEM_COMPILE_FIXTURES_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/compile-fixtures")
        });
    std::fs::create_dir_all(&dir).unwrap();
    for lang in ["en", "id"] {
        for format in CompileFormat::ALL {
            let (book, preset) = fixture_book(lang, format);
            let out =
                export::render(&book, &preset, pdf::bundled_fonts(), MODIFIED, "book").unwrap();
            let path = dir.join(format!("{lang}.{}", format.extension()));
            std::fs::write(&path, &out.bytes).unwrap();
            assert!(out.bytes.len() > 200, "{}", path.display());
        }
    }
}

#[test]
fn control_characters_make_well_formed_files() {
    let body = "Shift+Enter in Word\u{b}pasted here, a form feed\u{c}and a \u{1}bell.";
    let input = ir::Input {
        id: "p1".into(),
        title: "Ti\u{b}tle".into(),
        author: Some("Ayu\u{1} Lestari".into()),
        lang: "en".into(),
        plan: ir::Plan {
            items: vec![ir::PlanItem::Chapter(ir::PlanChapter {
                title: Some("Chap\u{c}ter".into()),
                docs: vec!["s1".into()],
            })],
            excluded: 0,
        },
        bodies: HashMap::from([("s1".to_string(), body.to_string())]),
        paths: HashMap::new(),
        root: std::path::PathBuf::new(),
        suggestions: Default::default(),
        comments: Default::default(),
    };
    let book = ir::build(&input, true, &mut |_, _| {});
    let controls = |s: &str| {
        s.chars().any(|c| {
            (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || c == '\u{fffe}' || c == '\u{ffff}'
        })
    };
    for format in [CompileFormat::Docx, CompileFormat::Epub] {
        let preset = export::default_preset(format);
        let out = export::render(&book, &preset, pdf::bundled_fonts(), MODIFIED, "book").unwrap();
        if format == CompileFormat::Docx {
            docx_rs::read_docx(&out.bytes).expect("docx-rs reads it back");
        }
        let files = unzip(&out.bytes);
        let mut all = String::new();
        for (name, data, _) in &files {
            if !(name.ends_with(".xml") || name.ends_with(".xhtml") || name.ends_with(".opf")) {
                continue;
            }
            let s = String::from_utf8(data.clone()).unwrap();
            assert!(!controls(&s), "{format:?} {name}: a control character");
            xml(&s).unwrap_or_else(|e| panic!("{format:?} {name}: {e}"));
            all.push_str(&s);
        }
        assert!(
            all.contains("pasted here, a form feed and a bell."),
            "{format:?}"
        );
        assert!(all.contains("Ayu Lestari"), "{format:?}");
    }
    let html = String::from_utf8(html::render(
        &book,
        &export::default_preset(CompileFormat::Html),
    ))
    .unwrap();
    assert!(!controls(&html));
    xml(&html).unwrap();
    let md = String::from_utf8(md::render(&book, "book-images")).unwrap();
    assert!(!controls(&md));
}
