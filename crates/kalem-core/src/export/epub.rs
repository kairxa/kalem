use std::io::{Cursor, Write};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use super::html::{self, Refs, Target, esc};
use super::ir::{Book, Division};
use crate::model::CompilePreset;
use crate::{Error, Result};

const XHTML: &str = "application/xhtml+xml";

struct Page {
    href: String,
    id: String,
    label: Option<String>,
    depth: u8,
    has_children: bool,
    linear: bool,
    is_body: bool,
    xhtml: String,
}

struct Labels {
    toc: &'static str,
    notes: &'static str,
    landmarks: &'static str,
    cover: &'static str,
    title_page: &'static str,
    start_reading: &'static str,
    beginning: &'static str,
}

pub fn render(book: &Book, preset: &CompilePreset, modified: &str) -> Result<Vec<u8>> {
    let lang = html::lang(&book.lang);
    let labels = labels_for(&lang);
    let title = if book.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        book.title.clone()
    };
    let uid = identifier(&book.id);
    let has_notes = !book.notes.is_empty();
    let notes_href = if has_notes { "notes.xhtml" } else { "" };

    let cover_info = book.cover.as_ref().map(|c| {
        if let Some((idx, (_, asset))) = book.assets.iter().enumerate().find(|(_, (p, asset))| {
            p.as_str() == c.path.as_str()
                && asset.file == c.image.file
                && asset.mime == c.image.mime
        }) {
            (format!("img-{}", idx + 1), asset.file.as_str(), true)
        } else {
            ("cover-img".to_string(), c.image.file.as_str(), false)
        }
    });

    let mut pages: Vec<Page> = Vec::new();
    let mut refs = Refs::new(Target::Epub).with_images(book);
    if let Some((_, file, _)) = &cover_info {
        let body = format!(
            "<section class=\"cover-page\" epub:type=\"cover\">\n<img src=\"images/{}\" alt=\"{}\" />\n</section>\n",
            esc(file),
            esc(&title)
        );
        pages.push(Page {
            href: "cover.xhtml".into(),
            id: "cover".into(),
            label: None,
            depth: 0,
            has_children: false,
            linear: false,
            is_body: false,
            xhtml: xhtml(&lang, &title, &body),
        });
    }
    if book.title_page {
        pages.push(Page {
            href: "title.xhtml".into(),
            id: "title".into(),
            label: None,
            depth: 0,
            has_children: false,
            linear: true,
            is_body: false,
            xhtml: xhtml(&lang, &title, &html::title_page(book, true)),
        });
    }
    let (mut parts, mut n) = (0, 0);
    for d in &book.divisions {
        let (part, list, depth) = match d {
            Division::Part { title, chapters } => (Some(title), chapters.as_slice(), 2),
            Division::Chapter(c) => (None, std::slice::from_ref(c), 1),
        };
        if let Some(p) = part {
            parts += 1;
            let part_label = if p.trim().is_empty() {
                "\u{2014}"
            } else {
                p.as_str()
            };
            pages.push(Page {
                href: format!("part-{parts}.xhtml"),
                id: format!("part-{parts}"),
                label: Some(part_label.to_string()),
                depth: 1,
                has_children: !list.is_empty(),
                linear: true,
                is_body: true,
                xhtml: xhtml(&lang, part_label, &html::part_section(p, true)),
            });
        }
        for chapter in list {
            n += 1;
            let href = format!("chapter-{n}.xhtml");
            refs.set_file(&href);
            let body = html::chapter_section(book, chapter, n, notes_href, &mut refs);
            let label = chapter
                .title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&title)
                .to_string();
            pages.push(Page {
                href,
                id: format!("chapter-{n}"),
                label: Some(label.clone()),
                depth,
                has_children: false,
                linear: true,
                is_body: true,
                xhtml: xhtml(&lang, &label, &body),
            });
        }
    }
    if has_notes {
        let body = html::notes_section(book, &refs, "notes.xhtml");
        pages.push(Page {
            href: "notes.xhtml".into(),
            id: "notes".into(),
            label: None,
            depth: 0,
            has_children: false,
            linear: true,
            is_body: false,
            xhtml: xhtml(&lang, labels.notes, &body),
        });
    }

    let first_body_href = pages.iter().find(|p| p.is_body).map(|p| p.href.as_str());

    let item = |id: &str, href: &str, media: &str, props: &str| {
        format!("    <item id=\"{id}\" href=\"{href}\" media-type=\"{media}\"{props}/>\n")
    };
    let mut manifest = item("nav", "nav.xhtml", XHTML, " properties=\"nav\"");
    manifest.push_str(&item("ncx", "toc.ncx", "application/x-dtbncx+xml", ""));
    manifest.push_str(&item("css", "style.css", "text/css", ""));
    if let (Some(cover), Some((id, file, false))) = (&book.cover, &cover_info) {
        let href = format!("images/{file}");
        manifest.push_str(&item(
            id,
            &esc(&href),
            cover.image.mime,
            " properties=\"cover-image\"",
        ));
    }
    let mut spine = String::new();
    let mut nav_inserted = false;
    for p in &pages {
        if p.is_body && !nav_inserted {
            spine.push_str("    <itemref idref=\"nav\" linear=\"no\"/>\n");
            nav_inserted = true;
        }
        manifest.push_str(&item(&p.id, &p.href, XHTML, ""));
        if p.linear {
            spine.push_str(&format!("    <itemref idref=\"{}\"/>\n", p.id));
        } else {
            spine.push_str(&format!(
                "    <itemref idref=\"{}\" linear=\"no\"/>\n",
                p.id
            ));
        }
    }
    if !nav_inserted {
        spine.push_str("    <itemref idref=\"nav\" linear=\"no\"/>\n");
    }
    let cover_path = book.cover.as_ref().map(|c| c.path.as_str());
    for (i, (path, d)) in book.assets.iter().enumerate() {
        let href = format!("images/{}", d.file);
        let props = if cover_info.as_ref().is_some_and(|(_, _, dedup)| *dedup)
            && Some(path.as_str()) == cover_path
        {
            " properties=\"cover-image\""
        } else {
            ""
        };
        manifest.push_str(&item(&format!("img-{}", i + 1), &esc(&href), d.mime, props));
    }

    let creator = book
        .author
        .as_ref()
        .map(|a| format!("    <dc:creator id=\"creator\">{}</dc:creator>\n", esc(a)))
        .unwrap_or_default();
    let description = book
        .description
        .as_ref()
        .map(|d| format!("    <dc:description>{}</dc:description>\n", esc(d)))
        .unwrap_or_default();
    let mut extra_meta = String::new();
    if let Some(series) = &book.series {
        extra_meta.push_str(&format!(
            "    <meta property=\"belongs-to-collection\" id=\"series\">{}</meta>\n\
             \x20   <meta refines=\"#series\" property=\"collection-type\">series</meta>\n",
            esc(series)
        ));
        if let Some(num) = &book.series_number {
            extra_meta.push_str(&format!(
                "    <meta refines=\"#series\" property=\"group-position\">{}</meta>\n",
                esc(num)
            ));
        }
    }
    if let Some((id, ..)) = &cover_info {
        extra_meta.push_str(&format!("    <meta name=\"cover\" content=\"{id}\"/>\n"));
    }

    let mut guide = String::new();
    if cover_info.is_some() {
        guide.push_str(&format!(
            "    <reference type=\"cover\" title=\"{}\" href=\"cover.xhtml\"/>\n",
            esc(labels.cover)
        ));
    }
    if book.title_page {
        guide.push_str(&format!(
            "    <reference type=\"title-page\" title=\"{}\" href=\"title.xhtml\"/>\n",
            esc(labels.title_page)
        ));
    }
    guide.push_str(&format!(
        "    <reference type=\"toc\" title=\"{}\" href=\"nav.xhtml\"/>\n",
        esc(labels.toc)
    ));
    if let Some(href) = first_body_href {
        guide.push_str(&format!(
            "    <reference type=\"text\" title=\"{}\" href=\"{href}\"/>\n",
            esc(labels.beginning)
        ));
    }
    if has_notes {
        guide.push_str(&format!(
            "    <reference type=\"notes\" title=\"{}\" href=\"notes.xhtml\"/>\n",
            esc(labels.notes)
        ));
    }

    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book-id\" xml:lang=\"{lang}\">\n\
         \x20 <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
         \x20   <dc:identifier id=\"book-id\">{uid}</dc:identifier>\n\
         \x20   <dc:title>{}</dc:title>\n\
         {creator}\
         \x20   <dc:language>{lang}</dc:language>\n\
         {description}\
         \x20   <meta property=\"dcterms:modified\">{modified}</meta>\n\
         {extra_meta}\
         \x20 </metadata>\n\
         \x20 <manifest>\n{manifest}  </manifest>\n\
         \x20 <spine toc=\"ncx\">\n{spine}  </spine>\n\
         \x20 <guide>\n{guide}  </guide>\n\
         </package>\n",
        esc(&title)
    );

    let listed: Vec<_> = pages
        .iter()
        .filter_map(|p| {
            p.label
                .as_ref()
                .map(|l| (p.href.as_str(), l.as_str(), p.depth, p.has_children))
        })
        .collect();
    let mut nav_list = String::from("<ol>\n");
    let mut open_part = false;
    for &(href, label, depth, has_children) in &listed {
        if depth <= 1 && open_part {
            nav_list.push_str("</ol></li>\n");
            open_part = false;
        }
        let a = format!("<a href=\"{href}\">{}</a>", esc(label));
        if has_children {
            nav_list.push_str(&format!("<li>{a}<ol>\n"));
            open_part = true;
        } else {
            nav_list.push_str(&format!("<li>{a}</li>\n"));
        }
    }
    if open_part {
        nav_list.push_str("</ol></li>\n");
    }
    if listed.is_empty()
        && let Some(first) = pages.first()
    {
        nav_list.push_str(&format!(
            "<li><a href=\"{}\">{}</a></li>\n",
            first.href,
            esc(&title)
        ));
    }
    nav_list.push_str("</ol>\n");

    let mut landmarks = String::from("<ol>\n");
    if cover_info.is_some() {
        landmarks.push_str(&format!(
            "<li><a epub:type=\"cover\" href=\"cover.xhtml\">{}</a></li>\n",
            esc(labels.cover)
        ));
    }
    if book.title_page {
        landmarks.push_str(&format!(
            "<li><a epub:type=\"titlepage\" href=\"title.xhtml\">{}</a></li>\n",
            esc(labels.title_page)
        ));
    }
    landmarks.push_str(&format!(
        "<li><a epub:type=\"toc\" href=\"nav.xhtml\">{}</a></li>\n",
        esc(labels.toc)
    ));
    if let Some(href) = first_body_href {
        landmarks.push_str(&format!(
            "<li><a epub:type=\"bodymatter\" href=\"{href}\">{}</a></li>\n",
            esc(labels.start_reading)
        ));
    }
    if has_notes {
        landmarks.push_str(&format!(
            "<li><a epub:type=\"endnotes\" href=\"notes.xhtml\">{}</a></li>\n",
            esc(labels.notes)
        ));
    }
    landmarks.push_str("</ol>\n");

    let nav = xhtml(
        &lang,
        labels.toc,
        &format!(
            "<nav epub:type=\"toc\" id=\"toc\" role=\"doc-toc\">\n<h1>{}</h1>\n{nav_list}</nav>\n\
             <nav epub:type=\"landmarks\" id=\"landmarks\" hidden=\"\">\n<h2>{}</h2>\n{landmarks}</nav>\n",
            esc(labels.toc),
            esc(labels.landmarks)
        ),
    );
    let mut points = String::new();
    let mut depth_max = 1;
    let mut open = false;
    for (i, &(href, label, depth, has_children)) in listed.iter().enumerate() {
        if depth <= 1 && open {
            points.push_str("</navPoint>\n");
            open = false;
        }
        depth_max = depth_max.max(depth);
        points.push_str(&format!(
            "<navPoint id=\"np-{}\" playOrder=\"{}\"><navLabel><text>{}</text></navLabel><content src=\"{href}\"/>",
            i + 1,
            i + 1,
            esc(label)
        ));
        if has_children {
            points.push('\n');
            open = true;
        } else {
            points.push_str("</navPoint>\n");
        }
    }
    if open {
        points.push_str("</navPoint>\n");
    }
    if listed.is_empty()
        && let Some(first) = pages.first()
    {
        points.push_str(&format!(
            "<navPoint id=\"np-1\" playOrder=\"1\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/></navPoint>\n",
            esc(&title),
            first.href
        ));
    }
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n\
<head>\n<meta name=\"dtb:uid\" content=\"{uid}\"/>\n<meta name=\"dtb:depth\" content=\"{depth_max}\"/>\n\
<meta name=\"dtb:totalPageCount\" content=\"0\"/>\n<meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n</head>\n\
<docTitle><text>{}</text></docTitle>\n<navMap>\n{points}</navMap>\n</ncx>\n",
        esc(&title)
    );

    let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
  <rootfiles>\n    <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n  </rootfiles>\n\
</container>\n";

    let mut files: Vec<(String, Vec<u8>)> = vec![
        (
            "META-INF/container.xml".into(),
            container.as_bytes().to_vec(),
        ),
        ("OEBPS/content.opf".into(), opf.into_bytes()),
        ("OEBPS/nav.xhtml".into(), nav.into_bytes()),
        ("OEBPS/toc.ncx".into(), ncx.into_bytes()),
        (
            "OEBPS/style.css".into(),
            html::epub_css(preset, super::ir::has_changes(book), cover_info.is_some()).into_bytes(),
        ),
    ];
    for p in pages {
        files.push((format!("OEBPS/{}", p.href), p.xhtml.into_bytes()));
    }
    if let (Some(cover), Some((_, _, false))) = (&book.cover, &cover_info) {
        files.push((
            format!("OEBPS/images/{}", cover.image.file),
            cover.image.bytes.clone(),
        ));
    }
    for d in book.assets.values() {
        files.push((format!("OEBPS/images/{}", d.file), d.bytes.clone()));
    }
    zip_epub(&files).map_err(|e| Error::Invalid(format!("EPUB not written: {e}")))
}

fn zip_epub(files: &[(String, Vec<u8>)]) -> zip::result::ZipResult<Vec<u8>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    z.start_file("mimetype", stored)?;
    z.write_all(b"application/epub+zip")?;
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in files {
        z.start_file(name.as_str(), deflated)?;
        z.write_all(bytes)?;
    }
    Ok(z.finish()?.into_inner())
}

fn xhtml(lang: &str, title: &str, body: &str) -> String {
    let title = if title.trim().is_empty() {
        "\u{2014}"
    } else {
        title
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n\
<head>\n<meta charset=\"utf-8\" />\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\" />\n</head>\n\
<body>\n{body}</body>\n</html>\n",
        esc(title)
    )
}

pub fn identifier(project_id: &str) -> String {
    let h = blake3::hash(format!("kalem-epub:{project_id}").as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&h.as_bytes()[..16]);
    b[6] = (b[6] & 0x0f) | 0x50;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn is_indonesian(lang: &str) -> bool {
    let lower = lang.to_ascii_lowercase();
    lower == "id" || lower.starts_with("id-")
}

fn labels_for(lang: &str) -> Labels {
    if is_indonesian(lang) {
        Labels {
            toc: "Daftar Isi",
            notes: "Catatan",
            landmarks: "Penanda",
            cover: "Sampul",
            title_page: "Halaman Judul",
            start_reading: "Mulai Membaca",
            beginning: "Awal",
        }
    } else {
        Labels {
            toc: "Contents",
            notes: "Notes",
            landmarks: "Landmarks",
            cover: "Cover",
            title_page: "Title Page",
            start_reading: "Start of Reading",
            beginning: "Beginning",
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn identifiers_are_stable_uuids() {
        let a = super::identifier("p3x8c1qe");
        assert_eq!(a, super::identifier("p3x8c1qe"));
        assert_ne!(a, super::identifier("other"));
        assert_eq!(a.len(), "urn:uuid:".len() + 36);
        assert_eq!(&a["urn:uuid:".len() + 14..][..1], "5");
    }
}
