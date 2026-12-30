use std::collections::HashMap;

use base64::Engine;

use super::ir::{Block, Book, Chapter, Inline, chapters};
use crate::model::{CompileParagraphs, CompilePreset};

pub fn render(book: &Book, preset: &CompilePreset) -> Vec<u8> {
    let lang = lang(&book.lang);
    let mut refs = Refs::new(Target::Html).with_images(book);
    let mut body = String::new();
    if book.title_page {
        body.push_str(&title_page(book, false));
    }
    for (i, (part, chapter)) in chapters(book).into_iter().enumerate() {
        if let Some(p) = part {
            body.push_str(&part_section(p, false));
        }
        body.push_str(&chapter_section(book, chapter, i + 1, "", &mut refs));
    }
    if !book.notes.is_empty() {
        body.push_str(&notes_section(book, &refs, ""));
    }
    let doc = format!(
        "<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"{lang}\" xml:lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\" />\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n<title>{}</title>\n<style>\n{}</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        esc(&book.title),
        css(preset, true, super::ir::has_changes(book)),
    );
    doc.into_bytes()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    Html,
    Epub,
}

pub struct Refs {
    target: Target,
    pub by_note: HashMap<u32, Vec<(String, String)>>,
    file: String,
    book_lang: String,
    images: HashMap<String, (String, u32, u32)>,
}

impl Refs {
    pub fn new(target: Target) -> Self {
        Refs {
            target,
            by_note: HashMap::new(),
            file: String::new(),
            book_lang: "en".to_string(),
            images: HashMap::new(),
        }
    }

    pub fn with_images(mut self, book: &Book) -> Self {
        self.book_lang = book.lang.clone();
        for (path, d) in &book.assets {
            let src = match self.target {
                Target::Html => format!(
                    "data:{};base64,{}",
                    d.mime,
                    base64::engine::general_purpose::STANDARD.encode(&d.bytes)
                ),
                Target::Epub => format!("images/{}", d.file),
            };
            self.images.insert(path.clone(), (src, d.width, d.height));
        }
        self
    }

    pub fn set_file(&mut self, file: &str) {
        self.file = file.to_string();
    }
}

pub fn css(preset: &CompilePreset, page: bool, changes: bool) -> String {
    let font = css_string(&preset.font);
    let mut s = format!(
        "body {{ font-family: {font}, serif; line-height: 1.5; }}\n\
         h1, h2, h3, h4, h5, h6 {{ font-weight: normal; line-height: 1.25; page-break-after: avoid; break-after: avoid; }}\n\
         h1, h2 {{ text-align: center; margin: 2em 0 1.5em; }}\n\
         .title-page {{ text-align: center; margin: 4em 0; }}\n\
         .title-page .title {{ font-size: 2em; }}\n\
         .title-page .author {{ font-size: 1.2em; text-indent: 0; }}\n\
         .part {{ text-align: center; margin: 4em 0; }}\n\
         hr.scene-break {{ border: 0; height: 1.5em; margin: 1em 0; text-align: center; }}\n\
         hr.scene-break::after {{ content: \"\\2042\"; }}\n\
         blockquote {{ margin: 1em 2em; }}\n\
         pre {{ white-space: pre-wrap; overflow-wrap: break-word; font-size: 0.9em; page-break-inside: avoid; break-inside: avoid; }}\n\
         sup {{ line-height: 0; }}\n\
         figure.image {{ margin: 1.5em 0; text-align: center; page-break-inside: avoid; break-inside: avoid; }}\n\
         figure.image img {{ max-width: 100%; height: auto; }}\n\
         figcaption {{ font-size: 0.9em; font-style: italic; margin-top: 0.5em; text-indent: 0; }}\n\
         ruby {{ ruby-position: over; ruby-align: center; }}\n\
         rt {{ font-size: 0.55em; line-height: 1; }}\n\
         .notes {{ font-size: 0.9em; }}\n"
    );
    match preset.paragraphs {
        CompileParagraphs::Book => s.push_str(
            "p { margin: 0; text-indent: 1.5em; }\n\
             h1 + p, h2 + p, h3 + p, h4 + p, h5 + p, h6 + p, hr + p, blockquote + p, pre + p,\n\
             ul + p, ol + p, figure + p, section > p:first-child, blockquote p, li p, .notes p { text-indent: 0; }\n",
        ),
        CompileParagraphs::Spaced => s.push_str("p { margin: 0 0 1em; text-indent: 0; }\n"),
    }
    if page {
        s.push_str("body { max-width: 36em; margin: 0 auto; padding: 2em 1.25em; }\n");
    }
    if changes {
        s.push_str(
            "ins { text-decoration: underline; text-decoration-thickness: 1px; background: rgba(46, 125, 50, 0.12); }\n\
             del { text-decoration: line-through; color: #8a3324; }\n",
        );
    }
    s
}

pub fn epub_css(preset: &CompilePreset, changes: bool, has_cover: bool) -> String {
    let mut s = css(preset, false, changes);
    s.push_str(
        "nav#toc ol { list-style-type: none; padding-left: 0; }\n\
         nav#toc ol ol { padding-left: 1.3em; margin: 0.35em 0 0.8em; }\n\
         nav#toc li { margin: 0.3em 0; }\n\
         nav#toc a { text-decoration: none; }\n",
    );
    if has_cover {
        s.push_str(
            ".cover-page { margin: 0; padding: 0; text-align: center; }\n\
             .cover-page img { max-width: 100%; max-height: 98vh; height: auto; display: block; margin: 0 auto; }\n",
        );
    }
    s
}

pub fn title_page(book: &Book, epub: bool) -> String {
    let kind = if epub { " epub:type=\"titlepage\"" } else { "" };
    let mut s = format!(
        "<section class=\"title-page\"{kind}>\n<h1 class=\"title\">{}</h1>\n",
        esc(&book.title)
    );
    if let Some(a) = &book.author {
        s.push_str(&format!("<p class=\"author\">{}</p>\n", esc(a)));
    }
    s.push_str("</section>\n");
    s
}

pub fn part_section(title: &str, epub: bool) -> String {
    let kind = if epub {
        " epub:type=\"part\" role=\"doc-part\""
    } else {
        ""
    };
    format!(
        "<section class=\"part\"{kind}>\n<h1>{}</h1>\n</section>\n",
        esc(title)
    )
}

fn chapter_epub_kind(title: Option<&str>) -> &'static str {
    let Some(raw) = title.map(str::trim).filter(|s| !s.is_empty()) else {
        return "chapter";
    };
    let lower = raw.to_ascii_lowercase();
    let matches_prefix = |prefixes: &[&str]| {
        prefixes.iter().any(|p| {
            lower.strip_prefix(p).is_some_and(|rest| {
                let rem = rest.trim_start();
                rem.is_empty() || rem.starts_with([':', '-', '\u{2013}', '\u{2014}'])
            })
        })
    };
    if matches_prefix(&["prologue", "prolog"]) {
        "prologue"
    } else if matches_prefix(&["epilogue", "epilog"]) {
        "epilogue"
    } else {
        "chapter"
    }
}

pub fn chapter_section(
    book: &Book,
    chapter: &Chapter,
    n: usize,
    notes: &str,
    refs: &mut Refs,
) -> String {
    let attrs = if refs.target == Target::Epub {
        let kind = chapter_epub_kind(chapter.title.as_deref());
        format!(" epub:type=\"{kind}\" role=\"doc-{kind}\"")
    } else {
        String::new()
    };
    let mut s = format!("<section class=\"chapter\" id=\"ch-{n}\"{attrs}>\n");
    if let Some(t) = &chapter.title {
        let l = book.chapter_level;
        s.push_str(&format!("<h{l}>{}</h{l}>\n", esc(t)));
    }
    for (i, scene) in chapter.scenes.iter().enumerate() {
        if i > 0 {
            s.push_str("<hr class=\"scene-break\" />\n");
        }
        blocks(&scene.blocks, notes, refs, &mut s);
    }
    s.push_str("</section>\n");
    s
}

pub fn notes_section(book: &Book, refs: &Refs, _here: &str) -> String {
    let epub = refs.target == Target::Epub;
    let mut s = String::from(if epub {
        "<section class=\"notes\" epub:type=\"endnotes\" role=\"doc-endnotes\">\n"
    } else {
        "<section class=\"notes\" role=\"doc-endnotes\">\n<hr />\n"
    });
    s.push_str("<ol>\n");
    for note in &book.notes {
        let kind = if epub { " epub:type=\"endnote\"" } else { "" };
        s.push_str(&format!("<li id=\"fn-{}\"{kind}>", note.n));
        let mut inner = String::new();
        let mut scratch = Refs::new(refs.target);
        scratch.book_lang = refs.book_lang.clone();
        scratch.images = refs.images.clone();
        blocks(&note.blocks, "", &mut scratch, &mut inner);
        let back: Vec<String> = refs
            .by_note
            .get(&note.n)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, (file, id))| {
                let mark = if i == 0 {
                    "\u{21a9}\u{fe0e}".to_string()
                } else {
                    format!("\u{21a9}\u{fe0e}{}", i + 1)
                };
                format!(" <a href=\"{file}#{id}\" role=\"doc-backlink\" title=\"Back\">{mark}</a>")
            })
            .collect();
        match inner.rfind("</p>") {
            Some(at) if inner[at..].trim() == "</p>" => {
                inner.insert_str(at, &back.concat());
            }
            _ => inner.push_str(&format!("<p>{}</p>\n", back.concat().trim_start())),
        }
        s.push_str(&inner);
        s.push_str("</li>\n");
    }
    s.push_str("</ol>\n</section>\n");
    s
}

fn blocks(blocks: &[Block], notes: &str, refs: &mut Refs, s: &mut String) {
    for b in blocks {
        match b {
            Block::Para { c } => {
                s.push_str("<p>");
                inlines(c, notes, refs, s);
                s.push_str("</p>\n");
            }
            Block::Heading { level, c } => {
                s.push_str(&format!("<h{level}>"));
                inlines(c, notes, refs, s);
                s.push_str(&format!("</h{level}>\n"));
            }
            Block::Quote { c } => {
                s.push_str("<blockquote>\n");
                self::blocks(c, notes, refs, s);
                s.push_str("</blockquote>\n");
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                let open = match (ordered, start) {
                    (true, 1) => "<ol>".to_string(),
                    (true, n) => format!("<ol start=\"{n}\">"),
                    (false, _) => "<ul>".to_string(),
                };
                s.push_str(&open);
                s.push('\n');
                for item in items {
                    s.push_str("<li>");
                    self::blocks(item, notes, refs, s);
                    s.push_str("</li>\n");
                }
                s.push_str(if *ordered { "</ol>\n" } else { "</ul>\n" });
            }
            Block::CodeBlock { v } => {
                s.push_str(&format!("<pre><code>{}</code></pre>\n", esc(v)));
            }
            Block::SceneBreak => s.push_str("<hr class=\"scene-break\" />\n"),
            Block::Image {
                alt,
                asset: Some(a),
                ..
            } => {
                let Some((src, w, h)) = refs.images.get(a) else {
                    continue;
                };
                s.push_str(&format!(
                    "<figure class=\"image\"><img src=\"{}\" alt=\"{}\" width=\"{w}\" height=\"{h}\" style=\"max-width: 100%; height: auto;\" />",
                    esc(src),
                    esc(alt)
                ));
                if !alt.is_empty() {
                    s.push_str(&format!("<figcaption>{}</figcaption>", esc(alt)));
                }
                s.push_str("</figure>\n");
            }
            Block::Image { .. } => {}
        }
    }
}

fn inlines(c: &[Inline], notes: &str, refs: &mut Refs, s: &mut String) {
    for i in c {
        match i {
            Inline::Text { v } => s.push_str(&esc(v)),
            Inline::Ruby { base, reading } => {
                let (rl, tl) = crate::furigana::html_lang_attrs(base, reading, &refs.book_lang);
                s.push_str(&format!(
                    "<ruby{rl}>{}<rp>(</rp><rt{tl}>{}</rt><rp>)</rp></ruby>",
                    esc(base),
                    esc(reading)
                ));
            }
            Inline::Emph { c } => wrap("em", c, notes, refs, s),
            Inline::Strong { c } => wrap("strong", c, notes, refs, s),
            Inline::Strike { c } => wrap("s", c, notes, refs, s),
            Inline::Code { v } => s.push_str(&format!("<code>{}</code>", esc(v))),
            Inline::Link { url, title, c, .. } => {
                let Some(safe) = super::safe_url::normalize_safe_url(url) else {
                    inlines(c, notes, refs, s);
                    continue;
                };
                let title = if title.is_empty() {
                    String::new()
                } else {
                    format!(" title=\"{}\"", esc(title))
                };
                s.push_str(&format!("<a href=\"{}\"{title}>", esc(&safe)));
                inlines(c, notes, refs, s);
                s.push_str("</a>");
            }
            Inline::Br => s.push_str("<br />\n"),
            Inline::Ins { c } => wrap("ins", c, notes, refs, s),
            Inline::Del { c, .. } => wrap("del", c, notes, refs, s),
            Inline::Comment { c, .. } => inlines(c, notes, refs, s),
            Inline::Note { n, .. } => {
                let list = refs.by_note.entry(*n).or_default();
                let id = match list.len() {
                    0 => format!("ref-{n}"),
                    k => format!("ref-{n}-{}", k + 1),
                };
                list.push((refs.file.clone(), id.clone()));
                let kind = if refs.target == Target::Epub {
                    " epub:type=\"noteref\""
                } else {
                    ""
                };
                s.push_str(&format!(
                    "<sup><a id=\"{id}\" href=\"{notes}#fn-{n}\"{kind} role=\"doc-noteref\">{n}</a></sup>"
                ));
            }
        }
    }
}

fn wrap(tag: &str, c: &[Inline], notes: &str, refs: &mut Refs, s: &mut String) {
    s.push_str(&format!("<{tag}>"));
    inlines(c, notes, refs, s);
    s.push_str(&format!("</{tag}>"));
}

#[cfg(test)]
fn safe_url(url: &str) -> bool {
    super::safe_url::is_safe_url(url)
}

pub fn esc(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\t' | '\n' | '\r' => s.push(c),
            c if (c as u32) < 0x20 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => s.push(c),
        }
    }
    s
}

pub fn lang(l: &str) -> String {
    let ok =
        !l.is_empty() && l.len() <= 35 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok { l.to_string() } else { "en".to_string() }
}

fn css_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' | '<' | '>' | '&' => out.push_str(&format!("\\{:x} ", c as u32)),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes() {
        assert_eq!(esc("a<b>&\"c\u{1}"), "a&lt;b&gt;&amp;&quot;c");
        assert_eq!(
            css_string("A \"B\" </style>"),
            "\"A \\22 B\\22  \\3c /style\\3e \""
        );
        assert_eq!(lang("id"), "id");
        assert_eq!(lang("x y"), "en");
        assert!(!safe_url("JavaScript:alert(1)"));
        assert!(safe_url("mailto:a@b.example"));
    }
}
