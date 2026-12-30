use super::super::critic;
use super::{Block, Book, Chapter, Division, Inline};
use crate::counts;
use crate::model::Counts;

pub(super) fn scrub_blocks(blocks: &mut [Block]) {
    fn s(v: &mut String) {
        if v.contains(critic::is_sentinel) {
            *v = critic::strip(v);
        }
    }
    fn inl(c: &mut [Inline]) {
        for i in c {
            match i {
                Inline::Text { v } | Inline::Code { v } => s(v),
                Inline::Emph { c } | Inline::Strong { c } | Inline::Strike { c } => inl(c),
                Inline::Ins { c } | Inline::Del { c, .. } => inl(c),
                Inline::Link { url, title, c, .. } => {
                    s(url);
                    s(title);
                    inl(c);
                }
                Inline::Comment { text, c, .. } => {
                    s(text);
                    inl(c);
                }
                Inline::Ruby { base, reading } => {
                    s(base);
                    s(reading);
                }
                Inline::Br | Inline::Note { .. } => {}
            }
        }
    }
    for b in blocks {
        match b {
            Block::Para { c } | Block::Heading { c, .. } => inl(c),
            Block::Quote { c } => scrub_blocks(c),
            Block::List { items, .. } => items.iter_mut().for_each(|i| scrub_blocks(i)),
            Block::CodeBlock { v } => s(v),
            Block::Image {
                src, alt, title, ..
            } => {
                s(src);
                s(alt);
                s(title);
            }
            Block::SceneBreak => {}
        }
    }
}

pub fn clean(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{b}' | '\u{c}' => Some(' '),
            '\t' | '\n' | '\r' => Some(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => None,
            c => Some(c),
        })
        .collect()
}

pub(super) fn html_block_text(literal: &str) -> String {
    let mut out = Vec::new();
    for line in literal.lines() {
        if line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut rest = line.trim_start();
        while let Some(end) = leading_tag(rest) {
            rest = rest[end..].trim_start();
        }
        if rest.is_empty() {
            continue;
        }
        out.push(if rest.starts_with('<') {
            format!("\\{rest}")
        } else {
            rest.to_string()
        });
    }
    out.join("\n")
}

fn leading_tag(s: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    if chars.next()?.1 != '<' {
        return None;
    }
    let (_, first) = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '/') {
        return None;
    }
    for (i, c) in s.char_indices().skip(1) {
        match c {
            '>' => return Some(i + 1),
            '<' => return None,
            _ => {}
        }
    }
    None
}

pub(super) fn trim_inlines(mut c: Vec<Inline>) -> Vec<Inline> {
    collapse_spaces(&mut c);
    if let Some(Inline::Text { v }) = c.first_mut() {
        *v = v.trim_start().to_string();
    }
    if let Some(Inline::Text { v }) = c.last_mut() {
        *v = v.trim_end().to_string();
    }
    c.retain(|i| !matches!(i, Inline::Text { v } if v.is_empty()));
    c
}

fn collapse_spaces(c: &mut [Inline]) {
    for i in c {
        match i {
            Inline::Text { v } if v.contains("  ") => {
                let mut out = String::with_capacity(v.len());
                for ch in v.chars() {
                    if !(ch == ' ' && out.ends_with(' ')) {
                        out.push(ch);
                    }
                }
                *v = out;
            }
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Ins { c }
            | Inline::Del { c, .. }
            | Inline::Comment { c, .. }
            | Inline::Link { c, .. } => collapse_spaces(c),
            _ => {}
        }
    }
}

pub fn inlines_text(c: &[Inline], counted: bool) -> String {
    let mut s = String::new();
    for i in c {
        match i {
            Inline::Text { v } | Inline::Code { v } => s.push_str(v),
            Inline::Emph { c } | Inline::Strong { c } | Inline::Strike { c } => {
                s.push_str(&inlines_text(c, counted))
            }
            Inline::Link { auto: true, .. } if counted => {}
            Inline::Link { c, .. } => s.push_str(&inlines_text(c, counted)),
            Inline::Br => s.push('\n'),
            Inline::Note { .. } => {}
            Inline::Ins { c } | Inline::Comment { c, .. } => s.push_str(&inlines_text(c, counted)),
            Inline::Del { .. } => {}
            Inline::Ruby { base, .. } => s.push_str(base),
        }
    }
    s
}

pub fn blocks_text(blocks: &[Block]) -> String {
    let mut s = String::new();
    for b in blocks {
        match b {
            Block::Para { c } | Block::Heading { c, .. } => s.push_str(&inlines_text(c, true)),
            Block::Quote { c } => s.push_str(&blocks_text(c)),
            Block::List { items, .. } => {
                for item in items {
                    s.push_str(&blocks_text(item));
                    s.push('\n');
                }
            }
            Block::CodeBlock { v } => s.push_str(v),
            Block::SceneBreak | Block::Image { .. } => {}
        }
        s.push('\n');
    }
    s
}

pub fn counted(book: &Book) -> Counts {
    let mut s = String::new();
    for d in &book.divisions {
        let chapters = match d {
            Division::Part { chapters, .. } => chapters.as_slice(),
            Division::Chapter(c) => std::slice::from_ref(c),
        };
        for c in chapters {
            for scene in &c.scenes {
                s.push_str(&blocks_text(&scene.blocks));
            }
        }
    }
    for n in &book.notes {
        s.push_str(&blocks_text(&n.blocks));
    }
    counts::count_plain(&s)
}

pub fn has_changes(book: &Book) -> bool {
    fn inl(c: &[Inline]) -> bool {
        c.iter().any(|i| match i {
            Inline::Ins { .. } | Inline::Del { .. } => true,
            Inline::Emph { c }
            | Inline::Strong { c }
            | Inline::Strike { c }
            | Inline::Link { c, .. }
            | Inline::Comment { c, .. } => inl(c),
            _ => false,
        })
    }
    fn blocks(b: &[Block]) -> bool {
        b.iter().any(|b| match b {
            Block::Para { c } | Block::Heading { c, .. } => inl(c),
            Block::Quote { c } => blocks(c),
            Block::List { items, .. } => items.iter().any(|i| blocks(i)),
            _ => false,
        })
    }
    chapters(book)
        .iter()
        .any(|(_, c)| c.scenes.iter().any(|s| blocks(&s.blocks)))
        || book.notes.iter().any(|n| blocks(&n.blocks))
}

pub fn comments_in_notes(book: &Book) -> u32 {
    fn inl(c: &[Inline]) -> u32 {
        c.iter()
            .map(|i| match i {
                Inline::Comment { c, .. } => 1 + inl(c),
                Inline::Emph { c }
                | Inline::Strong { c }
                | Inline::Strike { c }
                | Inline::Link { c, .. }
                | Inline::Ins { c }
                | Inline::Del { c, .. } => inl(c),
                _ => 0,
            })
            .sum()
    }
    fn blocks(b: &[Block]) -> u32 {
        b.iter()
            .map(|b| match b {
                Block::Para { c } | Block::Heading { c, .. } => inl(c),
                Block::Quote { c } => blocks(c),
                Block::List { items, .. } => items.iter().map(|i| blocks(i)).sum(),
                _ => 0,
            })
            .sum()
    }
    book.notes.iter().map(|n| blocks(&n.blocks)).sum()
}

pub fn chapters(book: &Book) -> Vec<(Option<&str>, &Chapter)> {
    let mut out = Vec::new();
    for d in &book.divisions {
        match d {
            Division::Part { title, chapters } => {
                for (i, c) in chapters.iter().enumerate() {
                    out.push(((i == 0).then_some(title.as_str()), c));
                }
            }
            Division::Chapter(c) => out.push((None, c)),
        }
    }
    out
}
