use super::ir::{Block, Book, Inline, chapters};
use crate::assets::percent_encode;

pub fn images_dir(stem: &str) -> String {
    format!("{stem}-images")
}

pub fn image_files(book: &Book, images_dir: &str) -> Vec<(String, Vec<u8>)> {
    book.assets
        .values()
        .map(|d| (format!("{images_dir}/{}", d.file), d.bytes.clone()))
        .collect()
}

pub fn render(book: &Book, images_dir: &str) -> Vec<u8> {
    let w = W { book, images_dir };
    let mut out: Vec<String> = Vec::new();
    if book.title_page {
        out.push(format!("# {}", escape(&book.title, true)));
        if let Some(a) = &book.author {
            out.push(format!("*{}*", escape(a, false)));
        }
    }
    let level = usize::from(book.chapter_level);
    for (part, chapter) in chapters(book) {
        if let Some(p) = part {
            out.push(format!("# {}", escape(p, false)));
        }
        if let Some(t) = &chapter.title {
            out.push(format!("{} {}", "#".repeat(level), escape(t, false)));
        }
        for (i, scene) in chapter.scenes.iter().enumerate() {
            if i > 0 {
                out.push("* * *".into());
            }
            out.extend(w.blocks(&scene.blocks));
        }
    }
    for n in &book.notes {
        let body = w.blocks(&n.blocks);
        let mut first = true;
        let mut note = String::new();
        for b in body {
            if first {
                note = format!("[^{}]: {}", n.id, b);
                first = false;
            } else {
                note.push_str("\n\n");
                note.push_str(&indent(&b, "    "));
            }
        }
        if first {
            note = format!("[^{}]:", n.id);
        }
        out.push(note);
    }
    let mut s = out.join("\n\n");
    s.push('\n');
    s.into_bytes()
}

struct W<'a> {
    book: &'a Book,
    images_dir: &'a str,
}

impl W<'_> {
    fn blocks(&self, blocks: &[Block]) -> Vec<String> {
        blocks.iter().filter_map(|b| self.block(b)).collect()
    }

    fn block(&self, b: &Block) -> Option<String> {
        Some(match b {
            Block::Para { c } => inlines(c, true),
            Block::Heading { level, c } => {
                format!("{} {}", "#".repeat(usize::from(*level)), inlines(c, false))
            }
            Block::Quote { c } => indent_first(&self.blocks(c).join("\n\n"), "> ", "> "),
            Block::List {
                ordered,
                start,
                items,
            } => {
                let mut lines = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    let marker = if *ordered {
                        format!("{}. ", *start as usize + i)
                    } else {
                        "- ".to_string()
                    };
                    let pad = " ".repeat(marker.len());
                    let tight = item
                        .iter()
                        .filter(|b| matches!(b, Block::Para { .. }))
                        .count()
                        <= 1
                        && item
                            .iter()
                            .all(|b| matches!(b, Block::Para { .. } | Block::List { .. }));
                    let sep = if tight { "\n" } else { "\n\n" };
                    lines.push(indent_first(&self.blocks(item).join(sep), &marker, &pad));
                }
                lines.join("\n")
            }
            Block::CodeBlock { v } => {
                let fence = "`".repeat(longest_run(v, '`').max(2) + 1);
                format!("{fence}\n{v}\n{fence}")
            }
            Block::SceneBreak => "* * *".into(),
            Block::Image {
                alt, title, asset, ..
            } => {
                let file = &self.book.assets.get(asset.as_ref()?)?.file;
                let src = format!(
                    "{}/{}",
                    percent_encode(self.images_dir),
                    percent_encode(file)
                );
                let title = if title.is_empty() {
                    String::new()
                } else {
                    format!(" \"{}\"", title.replace('\\', "\\\\").replace('"', "\\\""))
                };
                format!("![{}]({}{title})", escape(alt, false), destination(&src))
            }
        })
    }
}

fn inlines(c: &[Inline], start: bool) -> String {
    let mut s = String::new();
    let mut line_start = start;
    let mut iter = c.iter().peekable();
    while let Some(i) = iter.next() {
        match i {
            Inline::Del { c: old, sub } => match iter.peek() {
                Some(Inline::Ins { c: new }) if *sub => {
                    s.push_str(&format!(
                        "{{~~{}~>{}~~}}",
                        inlines(old, false),
                        inlines(new, false)
                    ));
                    iter.next();
                }
                _ => s.push_str(&format!("{{--{}--}}", inlines(old, false))),
            },
            Inline::Ins { c } => s.push_str(&format!("{{++{}++}}", inlines(c, false))),
            Inline::Comment { text, c, .. } if c.is_empty() => {
                s.push_str(&format!("{{>>{text}<<}}"))
            }
            Inline::Comment { text, c, .. } => {
                s.push_str(&format!("{{=={}==}}{{>>{text}<<}}", inlines(c, false)))
            }
            Inline::Text { v } => s.push_str(&escape(v, line_start)),
            Inline::Ruby { base, reading } => {
                s.push('{');
                s.push_str(base);
                s.push('|');
                s.push_str(reading);
                s.push('}');
            }
            Inline::Emph { c } => s.push_str(&format!("*{}*", inlines(c, false))),
            Inline::Strong { c } => s.push_str(&format!("**{}**", inlines(c, false))),
            Inline::Strike { c } => s.push_str(&format!("~~{}~~", inlines(c, false))),
            Inline::Code { v } => {
                let ticks = "`".repeat(longest_run(v, '`') + 1);
                let pad = if v.starts_with('`') || v.ends_with('`') || v.starts_with(' ') {
                    " "
                } else {
                    ""
                };
                s.push_str(&format!("{ticks}{pad}{v}{pad}{ticks}"));
            }
            Inline::Link {
                url,
                title,
                auto: true,
                c,
            } if title.is_empty() => {
                if let Some(safe) = super::safe_url::normalize_safe_url(url) {
                    s.push_str(&format!("<{safe}>"));
                } else {
                    s.push_str(&inlines(c, false));
                }
            }
            Inline::Link { url, title, c, .. } => {
                if let Some(safe) = super::safe_url::normalize_safe_url(url) {
                    let title = if title.is_empty() {
                        String::new()
                    } else {
                        format!(" \"{}\"", title.replace('\\', "\\\\").replace('"', "\\\""))
                    };
                    s.push_str(&format!(
                        "[{}]({}{title})",
                        inlines(c, false),
                        destination(&safe)
                    ));
                } else {
                    s.push_str(&inlines(c, false));
                }
            }
            Inline::Br => {
                s.push_str("\\\n");
                line_start = true;
                continue;
            }
            Inline::Note { id, .. } => s.push_str(&format!("[^{id}]")),
        }
        line_start = false;
    }
    s
}

fn destination(url: &str) -> String {
    if url.is_empty() || url.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
    } else {
        url.to_string()
    }
}

fn escape(text: &str, line_start: bool) -> String {
    let mut s = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`'
                | '*'
                | '_'
                | '['
                | ']'
                | '<'
                | '>'
                | '#'
                | '!'
                | '&'
                | '{'
                | '}'
                | '~'
                | '|'
        ) {
            s.push('\\');
        }
        s.push(c);
    }
    if line_start {
        if s.starts_with(['-', '+', '=']) {
            s.insert(0, '\\');
        } else {
            let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits > 0 && s[digits..].starts_with(['.', ')']) {
                s.insert(digits, '\\');
            }
        }
    }
    s
}

fn longest_run(s: &str, ch: char) -> usize {
    let mut best = 0;
    let mut cur = 0;
    for c in s.chars() {
        if c == ch {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

fn indent(text: &str, pad: &str) -> String {
    indent_first(text, pad, pad)
}

fn indent_first(text: &str, first: &str, pad: &str) -> String {
    text.split('\n')
        .enumerate()
        .map(|(i, l)| {
            if i == 0 {
                format!("{first}{l}")
            } else if l.is_empty() {
                pad.trim_end().to_string()
            } else {
                format!("{pad}{l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_keeps_text_text() {
        assert_eq!(
            escape("a *b* [c] <d> & #e", false),
            "a \\*b\\* \\[c\\] \\<d\\> \\& \\#e"
        );
        assert_eq!(escape("- not a list", true), "\\- not a list");
        assert_eq!(escape("1. not a list", true), "1\\. not a list");
        assert_eq!(escape("{++x++}", false), "\\{++x++\\}");
    }
}
