use crate::model::{ImportIssueKind, ImportKind, ImportReport};

pub const REPORT_PATH: &str = ".kalem/import-report.md";

const MAX_PER_KIND: usize = 50;

pub const KINDS: [ImportIssueKind; 10] = [
    ImportIssueKind::Skipped,
    ImportIssueKind::Unreadable,
    ImportIssueKind::Malformed,
    ImportIssueKind::Encoding,
    ImportIssueKind::ImageMissing,
    ImportIssueKind::ImageUnsupported,
    ImportIssueKind::TooLarge,
    ImportIssueKind::TextWithChildren,
    ImportIssueKind::WikiLinks,
    ImportIssueKind::Unsupported,
];

pub const FEATURES: [(&str, &str, &str); 14] = [
    ("custom_metadata", "Custom metadata", "Metadata khusus"),
    (
        "custom_metadata_partial",
        "Some custom fields",
        "Sebagian kolom khusus",
    ),
    ("project_targets", "Project targets", "Target proyek"),
    (
        "session_target_unit",
        "Session target unit",
        "Satuan target sesi",
    ),
    ("collections", "Collections", "Koleksi"),
    (
        "saved_search_collections",
        "Saved-search collections",
        "Koleksi hasil pencarian",
    ),
    ("snapshots", "Snapshots", "Snapshot"),
    ("bookmarks", "Bookmarks", "Bookmark"),
    (
        "tables",
        "Tables (imported as plain paragraphs)",
        "Tabel (diimpor sebagai paragraf biasa)",
    ),
    (
        "headers_footers",
        "Headers and footers",
        "Header dan footer",
    ),
    (
        "text_boxes_or_objects",
        "Text boxes, charts, or embedded objects",
        "Kotak teks, grafik, atau objek tertanam",
    ),
    (
        "underline_as_italic",
        "Underlined text (imported as italic)",
        "Teks bergaris bawah (diimpor sebagai miring)",
    ),
    (
        "resolved_comments",
        "Resolved comments (not imported)",
        "Komentar terselesaikan (nggak diimpor)",
    ),
    (
        "no_headings",
        "No Heading 1/2 styles found — imported as one scene; apply Heading 1 to chapter titles in Word to split automatically",
        "Gaya Heading 1/2 nggak ditemukan — diimpor jadi satu adegan; pakai Heading 1 di judul bab Word agar otomatis terpisah",
    ),
];

pub fn feature_name(lang: &str, code: &str) -> Option<&'static str> {
    FEATURES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, en, id)| if lang == "id" { *id } else { *en })
}

struct Words {
    title: &'static str,
    source: &'static str,
    scrivener: &'static str,
    markdown: &'static str,
    docx: &'static str,
    project: &'static str,
    counts: &'static str,
    issues: &'static str,
    no_issues: &'static str,
}

const EN: Words = Words {
    title: "Import report",
    source: "Imported from",
    scrivener: "Scrivener 3 project",
    markdown: "Markdown folder",
    docx: "Word document (.docx)",
    project: "New project",
    counts: "What came across",
    issues: "What needs a look",
    no_issues: "Everything came across.",
};

const ID: Words = Words {
    title: "Laporan impor",
    source: "Diimpor dari",
    scrivener: "Proyek Scrivener 3",
    markdown: "Folder Markdown",
    docx: "Dokumen Word (.docx)",
    project: "Proyek baru",
    counts: "Yang terbawa",
    issues: "Yang perlu diperiksa",
    no_issues: "Semuanya terbawa utuh.",
};

pub fn kind_title(lang: &str, kind: ImportIssueKind) -> &'static str {
    use ImportIssueKind::*;
    let id = lang == "id";
    match (kind, id) {
        (Skipped, false) => "Files not imported",
        (Skipped, true) => "File yang nggak diimpor",
        (Unreadable, false) => "Files that couldn't be read",
        (Unreadable, true) => "File yang nggak bisa dibaca",
        (Malformed, false) => "Text read only in part",
        (Malformed, true) => "Teks yang hanya terbaca sebagian",
        (Encoding, false) => "Text in another encoding (converted)",
        (Encoding, true) => "Teks dengan pengodean lain (sudah dikonversi)",
        (ImageMissing, false) => "Images not found",
        (ImageMissing, true) => "Gambar yang nggak ditemukan",
        (ImageUnsupported, false) => "Images Kalem can't use",
        (ImageUnsupported, true) => "Gambar yang nggak bisa dipakai Kalem",
        (TooLarge, false) => "Files too large to import",
        (TooLarge, true) => "File yang terlalu besar untuk diimpor",
        (TextWithChildren, false) => "Texts with sub-documents (now a folder and a scene)",
        (TextWithChildren, true) => "Teks dengan subdokumen (sekarang jadi folder dan adegan)",
        (WikiLinks, false) => "Wiki links kept as text",
        (WikiLinks, true) => "Link wiki yang dibiarkan sebagai teks",
        (Unsupported, false) => "Features Kalem doesn't carry over",
        (Unsupported, true) => "Fitur yang nggak dibawa Kalem",
    }
}

fn counted(lang: &str, n: u32, one: &str, many: &str, id: &str) -> String {
    match (lang, n) {
        ("id", _) => format!("{n} {id}"),
        (_, 1) => format!("{n} {one}"),
        _ => format!("{n} {many}"),
    }
}

fn more(lang: &str, n: usize) -> String {
    if lang == "id" {
        format!("dan {n} lainnya")
    } else {
        format!("and {n} more")
    }
}

pub fn render(r: &ImportReport, lang: &str) -> String {
    let lang = if lang == "id" { "id" } else { "en" };
    let w = if lang == "id" { &ID } else { &EN };
    let kind = match r.kind {
        ImportKind::Scrivener => w.scrivener,
        ImportKind::Markdown => w.markdown,
        ImportKind::Docx => w.docx,
    };
    let mut s = format!(
        "# {}\n\n- {}: {} ({kind})\n- {}: {}\n\n## {}\n\n",
        w.title, w.source, r.source, w.project, r.title, w.counts
    );
    let lines = [
        counted(lang, r.docs, "scene", "scenes", "adegan"),
        counted(lang, r.folders, "folder", "folders", "folder"),
        counted(lang, r.images, "image", "images", "gambar"),
        counted(lang, r.trashed, "in the trash", "in the trash", "di Sampah"),
        counted(
            lang,
            r.research_files,
            "research file",
            "research files",
            "file riset",
        ),
    ];
    for l in lines {
        s.push_str(&format!("- {l}\n"));
    }
    if r.collections > 0 {
        s.push_str(&format!(
            "- {}\n",
            counted(lang, r.collections, "collection", "collections", "koleksi")
        ));
    }
    if r.custom_fields > 0 {
        s.push_str(&format!(
            "- {}\n",
            counted(
                lang,
                r.custom_fields,
                "custom field",
                "custom fields",
                "kolom khusus"
            )
        ));
    }
    if r.snapshots > 0 {
        s.push_str(&format!(
            "- {}\n",
            counted(
                lang,
                r.snapshots,
                "Scrivener version",
                "Scrivener versions",
                "versi Scrivener"
            )
        ));
    }
    s.push_str(&format!("\n## {}\n\n", w.issues));
    if r.issues.is_empty() {
        s.push_str(w.no_issues);
        s.push('\n');
        return s;
    }
    for kind in KINDS {
        let list: Vec<_> = r.issues.iter().filter(|i| i.kind == kind).collect();
        if list.is_empty() {
            continue;
        }
        s.push_str(&format!(
            "### {} ({})\n\n",
            kind_title(lang, kind),
            list.len()
        ));
        for i in list.iter().take(MAX_PER_KIND) {
            let item = match kind {
                ImportIssueKind::Unsupported => feature_name(lang, &i.item).unwrap_or(&i.item),
                _ => &i.item,
            };
            match &i.detail {
                Some(d) => s.push_str(&format!("- {item}: {d}\n")),
                None => s.push_str(&format!("- {item}\n")),
            }
        }
        if list.len() > MAX_PER_KIND {
            s.push_str(&format!("- {}\n", more(lang, list.len() - MAX_PER_KIND)));
        }
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ImportIssue;

    #[test]
    fn every_kind_has_words_in_both_languages() {
        for kind in KINDS {
            let (en, id) = (kind_title("en", kind), kind_title("id", kind));
            assert!(!en.is_empty() && !id.is_empty());
            assert_ne!(en, id, "{kind:?}");
        }
        let names: std::collections::BTreeSet<String> = KINDS
            .iter()
            .map(|k| {
                serde_json::to_value(k)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(names.len(), 10);
        let mut seen = std::collections::BTreeSet::new();
        for (code, _, _) in FEATURES {
            let (en, id) = (
                feature_name("en", code).unwrap(),
                feature_name("id", code).unwrap(),
            );
            assert!(!en.is_empty() && !id.is_empty(), "{code}");
            assert_ne!(en, id, "{code}");
            assert!(seen.insert(en) && seen.insert(id), "{code}");
        }
        assert_eq!(feature_name("en", "nope"), None);
    }

    #[test]
    fn grouped_capped_and_translated() {
        let mut issues = vec![
            ImportIssue {
                kind: ImportIssueKind::Unsupported,
                item: "custom_metadata".into(),
                detail: None,
            },
            ImportIssue {
                kind: ImportIssueKind::Unsupported,
                item: "a_future_feature".into(),
                detail: None,
            },
        ];
        for i in 0..53 {
            issues.push(ImportIssue {
                kind: ImportIssueKind::Skipped,
                item: format!("file{i}.txt"),
                detail: None,
            });
        }
        let r = ImportReport {
            kind: ImportKind::Markdown,
            source: "/src/Hujan".into(),
            title: "Hujan".into(),
            docs: 1,
            folders: 2,
            images: 1,
            trashed: 0,
            research_files: 0,
            collections: 0,
            custom_fields: 0,
            snapshots: 0,
            issues,
            saved_to: REPORT_PATH.into(),
        };
        let en = render(&r, "en");
        assert!(en.contains("- 1 scene\n- 2 folders\n- 1 image\n- 0 in the trash\n"));
        assert!(en.contains("### Files not imported (53)"));
        assert!(en.contains("- and 3 more\n"));
        assert!(en.find("Files not imported") < en.find("Features Kalem doesn't carry over"));
        assert!(en.contains("(2)\n\n- Custom metadata\n- a_future_feature\n"));
        let id = render(&r, "id");
        assert!(id.starts_with("# Laporan impor\n"));
        assert!(id.contains("- 2 folder\n"));
        assert!(id.contains("- dan 3 lainnya\n"));
        assert!(id.contains("- Metadata khusus\n"));
        assert_eq!(render(&r, "fr"), en, "anything else is English");
    }
}
