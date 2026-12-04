use std::io::{Cursor, Write};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use super::html::{self, Refs, Target, esc};
use super::ir::{Book, Division};
use crate::core::model::CompilePreset;
use crate::core::{Error, Result};

const XHTML: &str = "application/xhtml+xml";

pub fn render(book: &Book, preset: &CompilePreset, modified: &str) -> Result<Vec<u8>> {
    let lang = html::lang(&book.lang);
    let title = if book.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        book.title.clone()
    };
    let uid = identifier(&book.id);
    let has_notes = !book.notes.is_empty();
    let notes_href = if has_notes { "notes.xhtml" } else { "" };

    let mut pages: Vec<(String, String, Option<String>, u8, String)> = Vec::new();
    let mut refs = Refs::new(Target::Epub).with_images(book);
    if book.title_page {
        pages.push((
            "title.xhtml".into(),
            "title".into(),
            None,
            0,
            xhtml(&lang, &title, &html::title_page(book)),
        ));
    }
    let (mut parts, mut n) = (0, 0);
    for d in &book.divisions {
        let (part, list, depth) = match d {
            Division::Part { title, chapters } => (Some(title), chapters.as_slice(), 2),
            Division::Chapter(c) => (None, std::slice::from_ref(c), 1),
        };
        if let Some(p) = part {
            parts += 1;
            pages.push((
                format!("part-{parts}.xhtml"),
                format!("part-{parts}"),
                Some(p.to_string()),
                1,
                xhtml(&lang, p, &html::part_section(p)),
            ));
        }
        for chapter in list {
            n += 1;
            let href = format!("chapter-{n}.xhtml");
            refs.set_file(&href);
            let body = html::chapter_section(book, chapter, n, notes_href, &mut refs);
            let label = chapter.title.clone().unwrap_or_else(|| title.clone());
            pages.push((
                href,
                format!("chapter-{n}"),
                Some(label.clone()),
                depth,
                xhtml(&lang, &label, &body),
            ));
        }
    }
    if has_notes {
        let label = notes_title(&lang);
        let body = html::notes_section(book, &refs, "notes.xhtml");
        pages.push((
            "notes.xhtml".into(),
            "notes".into(),
            None,
            0,
            xhtml(&lang, label, &body),
        ));
    }

    let item = |id: &str, href: &str, media: &str, props: &str| {
        format!("    <item id=\"{id}\" href=\"{href}\" media-type=\"{media}\"{props}/>\n")
    };
    let mut manifest = item("nav", "nav.xhtml", XHTML, " properties=\"nav\"");
    manifest.push_str(&item("ncx", "toc.ncx", "application/x-dtbncx+xml", ""));
    manifest.push_str(&item("css", "style.css", "text/css", ""));
    let mut spine = String::new();
    for (href, id, ..) in &pages {
        manifest.push_str(&item(id, href, XHTML, ""));
        spine.push_str(&format!("    <itemref idref=\"{id}\"/>\n"));
    }
    for (i, d) in book.assets.values().enumerate() {
        let href = format!("images/{}", d.file);
        manifest.push_str(&item(&format!("img-{}", i + 1), &esc(&href), d.mime, ""));
    }
    let creator = book
        .author
        .as_ref()
        .map(|a| format!("    <dc:creator id=\"creator\">{}</dc:creator>\n", esc(a)))
        .unwrap_or_default();
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book-id\" xml:lang=\"{lang}\">\n\
         \x20 <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
         \x20   <dc:identifier id=\"book-id\">{uid}</dc:identifier>\n\
         \x20   <dc:title>{}</dc:title>\n\
         {creator}\
         \x20   <dc:language>{lang}</dc:language>\n\
         \x20   <meta property=\"dcterms:modified\">{modified}</meta>\n\
         \x20 </metadata>\n\
         \x20 <manifest>\n{manifest}  </manifest>\n\
         \x20 <spine toc=\"ncx\">\n{spine}  </spine>\n\
         </package>\n",
        esc(&title)
    );

    let listed: Vec<_> = pages
        .iter()
        .filter_map(|(href, _, label, depth, _)| label.as_ref().map(|l| (href, l, *depth)))
        .collect();
    let mut nav_list = String::from("<ol>\n");
    let mut open_part = false;
    for (href, label, depth) in &listed {
        if *depth <= 1 && open_part {
            nav_list.push_str("</ol></li>\n");
            open_part = false;
        }
        let a = format!("<a href=\"{href}\">{}</a>", esc(label));
        if href.starts_with("part-") {
            nav_list.push_str(&format!("<li>{a}<ol>\n"));
            open_part = true;
        } else {
            nav_list.push_str(&format!("<li>{a}</li>\n"));
        }
    }
    if open_part {
        nav_list.push_str("</ol></li>\n");
    }
    nav_list.push_str("</ol>\n");
    let toc_title = toc_title(&lang);
    let nav = xhtml(
        &lang,
        toc_title,
        &format!(
            "<nav epub:type=\"toc\" id=\"toc\" role=\"doc-toc\">\n<h1>{}</h1>\n{nav_list}</nav>\n",
            esc(toc_title)
        ),
    );
    let mut points = String::new();
    let mut depth_max = 1;
    let mut open = false;
    for (i, (href, label, depth)) in listed.iter().enumerate() {
        if *depth <= 1 && open {
            points.push_str("</navPoint>\n");
            open = false;
        }
        depth_max = depth_max.max(*depth);
        points.push_str(&format!(
            "<navPoint id=\"np-{}\" playOrder=\"{}\"><navLabel><text>{}</text></navLabel><content src=\"{href}\"/>",
            i + 1,
            i + 1,
            esc(label)
        ));
        if href.starts_with("part-") {
            points.push('\n');
            open = true;
        } else {
            points.push_str("</navPoint>\n");
        }
    }
    if open {
        points.push_str("</navPoint>\n");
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
            html::css(preset, false, super::ir::has_changes(book)).into_bytes(),
        ),
    ];
    for (href, _, _, _, x) in pages {
        files.push((format!("OEBPS/{href}"), x.into_bytes()));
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

fn toc_title(lang: &str) -> &'static str {
    if lang.starts_with("id") {
        "Daftar Isi"
    } else {
        "Contents"
    }
}

fn notes_title(lang: &str) -> &'static str {
    if lang.starts_with("id") {
        "Catatan"
    } else {
        "Notes"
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
