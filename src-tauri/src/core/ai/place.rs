use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

use super::model::{AiPlaceItem, AiPlaceOutcome, AiRange};
use crate::core::critic::{self, CriticKind, CriticSpan};

pub const MARK: &str = "@ai:";

pub const TOKENS: [&str; 11] = [
    "{++", "{--", "{~~", "{==", "{>>", "++}", "--}", "~~}", "==}", "<<}", "~>",
];

pub fn has_token(s: &str) -> bool {
    TOKENS.iter().any(|t| s.contains(t))
}

pub fn has_blank_line(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\n' || (b[i] == b'\r' && b.get(i + 1) != Some(&b'\n')) {
            let mut j = i + 1;
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            if j < b.len() && (b[j] == b'\n' || b[j] == b'\r') {
                return true;
            }
        }
        i += 1;
    }
    false
}

pub fn comment_ranges(body: &str) -> Vec<Range<usize>> {
    let spans = critic::spans(body);
    let mut out = Vec::new();
    let mut pos = 0;
    let mut next = 0;
    let find_html = |from: usize| {
        body[from..].find("<!--").and_then(|c| {
            let at = from + c;
            body[at + 4..].find("-->").map(|e| (at, at + 4 + e + 3))
        })
    };
    let mut html = find_html(0);
    loop {
        while next < spans.len() && spans[next].from < pos {
            next += 1;
        }
        if html.is_some_and(|(c, _)| c < pos) {
            html = find_html(pos);
        }
        let span_at = spans.get(next).map(|s| s.from);
        match (span_at, html) {
            (Some(s), Some((c, e))) if c < s && e > s => pos = c + 1,
            (Some(s), Some((c, e))) if c < s => {
                out.push(c..e);
                pos = e;
            }
            (None, Some((c, e))) => {
                out.push(c..e);
                pos = e;
            }
            (Some(_), _) => {
                let s = &spans[next];
                if s.kind == CriticKind::Comment {
                    out.push(s.from..s.to);
                }
                pos = s.to;
                next += 1;
            }
            (None, None) => break,
        }
    }
    out
}

pub fn without_comments(body: &str) -> String {
    without_comments_in(body, 0..body.len())
}

pub fn without_comments_in(body: &str, range: Range<usize>) -> String {
    let mut out = String::with_capacity(range.len());
    let mut pos = range.start;
    for c in comment_ranges(body) {
        if c.end <= pos {
            continue;
        }
        if c.start >= range.end {
            break;
        }
        if c.start > pos {
            out.push_str(&body[pos..c.start]);
        }
        pos = c.end.min(range.end);
    }
    if pos < range.end {
        out.push_str(&body[pos..range.end]);
    }
    out
}

pub fn byte_at(s: &str, u: u32) -> usize {
    let mut n = 0u32;
    for (i, c) in s.char_indices() {
        if n >= u {
            return i;
        }
        n += c.len_utf16() as u32;
        if n > u {
            return i;
        }
    }
    s.len()
}

pub fn utf16_at(s: &str, b: usize) -> u32 {
    s[..b.min(s.len())].encode_utf16().count() as u32
}

pub struct Norm {
    pub text: String,
    units: Vec<(usize, Range<usize>)>,
}

fn joins(c: char) -> bool {
    canonical_combining_class(c) != 0 || ('\u{1160}'..='\u{11FF}').contains(&c)
}

pub fn norm(s: &str) -> Norm {
    let mut text = String::with_capacity(s.len());
    let mut units: Vec<(usize, Range<usize>)> = Vec::new();
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (start, c) = chars[i];
        let mut j = i + 1;
        if c.is_whitespace() {
            while j < chars.len() && chars[j].1.is_whitespace() {
                j += 1;
            }
        } else {
            while j < chars.len() && joins(chars[j].1) {
                j += 1;
            }
        }
        let end = chars.get(j).map_or(s.len(), |(b, _)| *b);
        units.push((text.len(), start..end));
        if c.is_whitespace() {
            text.push(' ');
        } else {
            text.extend(s[start..end].nfc());
        }
        i = j;
    }
    Norm { text, units }
}

pub fn norm_quote(q: &str) -> String {
    norm(q.trim()).text
}

impl Norm {
    fn unit_at(&self, at: usize) -> Option<usize> {
        self.units.binary_search_by_key(&at, |u| u.0).ok()
    }

    pub fn find_all(&self, q: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        if q.is_empty() {
            return out;
        }
        let mut from = 0;
        while let Some(i) = self.text[from..].find(q) {
            let at = from + i;
            let end = at + q.len();
            if let Some(a) = self.unit_at(at) {
                let last = if end == self.text.len() {
                    Some(self.units.len())
                } else {
                    self.unit_at(end)
                };
                if let Some(b) = last.filter(|&b| b > a) {
                    out.push(self.units[a].1.start..self.units[b - 1].1.end);
                }
            }
            from = at + self.text[at..].chars().next().map_or(1, char::len_utf8);
        }
        out
    }
}

pub fn find(body: &str, quote: &str, from: usize) -> Option<Range<usize>> {
    let all = norm(body).find_all(&norm_quote(quote));
    all.iter()
        .find(|r| r.start >= from)
        .or(all.first())
        .cloned()
}

pub fn note_text(text: &str) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    one.replace("<<}", "<< }")
}

fn comment(text: &str) -> String {
    let t = note_text(text);
    if t.is_empty() {
        format!("{{>>{MARK}<<}}")
    } else {
        format!("{{>>{MARK} {t}<<}}")
    }
}

#[derive(Debug, Clone)]
struct Piece {
    range: Range<usize>,
    rank: u8,
    text: String,
    spans: Vec<(CriticKind, usize, usize)>,
}

const HIGHLIGHT_OPEN: usize = usize::MAX;

#[derive(Debug, Clone)]
struct Placed {
    range: Range<usize>,
    pieces: Vec<Piece>,
}

fn render(body: &str, placed: &[Placed]) -> (String, Vec<(CriticKind, usize, usize)>) {
    let mut pieces: Vec<(usize, &Piece)> = placed
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.pieces.iter().map(move |x| (i, x)))
        .collect();
    pieces.sort_by_key(|(_, p)| (p.range.start, p.rank));
    let mut out = String::with_capacity(body.len() + 64 * pieces.len());
    let mut new_spans = Vec::new();
    let mut opened: Vec<Option<usize>> = vec![None; placed.len()];
    let mut pos = 0;
    for (owner, p) in pieces {
        out.push_str(&body[pos..p.range.start]);
        let base = out.len();
        if p.text == "{==" {
            opened[owner] = Some(base);
        }
        out.push_str(&p.text);
        for &(k, at, len) in &p.spans {
            if len == HIGHLIGHT_OPEN {
                let from = opened[owner].unwrap_or(base);
                new_spans.push((k, from, base + at - from));
            } else {
                new_spans.push((k, base + at, len));
            }
        }
        pos = p.range.end;
    }
    out.push_str(&body[pos..]);
    (out, new_spans)
}

fn spans_ok(body: &str, old: &[CriticSpan], placed: &[Placed]) -> bool {
    let (out, new_spans) = render(body, placed);
    let mut shifts: Vec<(usize, isize)> = placed
        .iter()
        .flat_map(|p| &p.pieces)
        .map(|p| (p.range.end, p.text.len() as isize - p.range.len() as isize))
        .collect();
    shifts.sort();
    let mut want: Vec<(CriticKind, usize, usize)> = old
        .iter()
        .map(|s| {
            let d: isize = shifts
                .iter()
                .filter(|(at, _)| *at <= s.from)
                .map(|(_, d)| d)
                .sum();
            (s.kind, (s.from as isize + d) as usize, s.to - s.from)
        })
        .collect();
    want.extend(new_spans);
    want.sort_by_key(|&(_, from, _)| from);
    let got: Vec<(CriticKind, usize, usize)> = critic::spans(&out)
        .into_iter()
        .map(|s| (s.kind, s.from, s.to - s.from))
        .collect();
    got == want
}

fn prose_at(body: &str, pos: usize) -> bool {
    const PROBE: &str = "{++Q++}";
    let t = format!("{}{PROBE}{}", &body[..pos], &body[pos..]);
    critic::spans(&t)
        .iter()
        .any(|s| s.from == pos && s.to == pos + PROBE.len() && s.kind == CriticKind::Insert)
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn ranged(body: &str, item: &AiPlaceItem, r: Range<usize>) -> Placed {
    match item {
        AiPlaceItem::Note { text, .. } => {
            let c = comment(text);
            Placed {
                range: r.clone(),
                pieces: vec![
                    Piece {
                        range: r.start..r.start,
                        rank: 2,
                        text: "{==".into(),
                        spans: Vec::new(),
                    },
                    Piece {
                        range: r.end..r.end,
                        rank: 0,
                        spans: vec![
                            (CriticKind::Highlight, 3, HIGHLIGHT_OPEN),
                            (CriticKind::Comment, 3, c.len()),
                        ],
                        text: format!("==}}{c}"),
                    },
                ],
            }
        }
        AiPlaceItem::Edit { new, why, .. } => {
            let sub = format!("{{~~{}~>{new}~~}}", &body[r.clone()]);
            let c = comment(why);
            let n = sub.len();
            Placed {
                range: r.clone(),
                pieces: vec![Piece {
                    range: r,
                    rank: 2,
                    text: format!("{sub}{c}"),
                    spans: vec![
                        (CriticKind::Substitute, 0, n),
                        (CriticKind::Comment, n, c.len()),
                    ],
                }],
            }
        }
    }
}

fn point(at: usize, text: &str) -> Placed {
    let c = comment(text);
    Placed {
        range: at..at,
        pieces: vec![Piece {
            range: at..at,
            rank: 1,
            spans: vec![(CriticKind::Comment, 0, c.len())],
            text: c,
        }],
    }
}

fn point_at(spans: &[CriticSpan], mut p: usize) -> Option<usize> {
    for _ in 0..=spans.len() * 2 + 1 {
        if let Some(s) = spans.iter().find(|s| s.from < p && p < s.to) {
            p = s.to;
            continue;
        }
        if spans
            .iter()
            .any(|s| s.to == p && s.kind != CriticKind::Comment)
        {
            let c = spans
                .iter()
                .find(|c| c.from == p && c.kind == CriticKind::Comment)?;
            p = c.to;
            continue;
        }
        return Some(p);
    }
    None
}

fn anchor_of(item: &AiPlaceItem) -> Option<&str> {
    match item {
        AiPlaceItem::Note { anchor, .. } => anchor.as_deref().filter(|a| !a.trim().is_empty()),
        AiPlaceItem::Edit { old, .. } => Some(old.as_str()),
    }
}

pub fn place(body: &str, items: &[AiPlaceItem]) -> (String, Vec<AiPlaceOutcome>) {
    place_in(body, items, None)
}

pub fn place_in(
    body: &str,
    items: &[AiPlaceItem],
    range: Option<&AiRange>,
) -> (String, Vec<AiPlaceOutcome>) {
    let (out, outcomes, _) = place_with_spans_in(body, items, range);
    (out, outcomes)
}

pub type Written = (CriticKind, Range<usize>);

pub fn place_with_spans(
    body: &str,
    items: &[AiPlaceItem],
) -> (String, Vec<AiPlaceOutcome>, Vec<Written>) {
    place_with_spans_in(body, items, None)
}

pub fn place_with_spans_in(
    body: &str,
    items: &[AiPlaceItem],
    range: Option<&AiRange>,
) -> (String, Vec<AiPlaceOutcome>, Vec<Written>) {
    let old = critic::spans(body);
    let n = norm(body);
    let mut placed: Vec<Placed> = Vec::new();
    let mut outcomes = Vec::with_capacity(items.len());
    let within = range.map(|r| byte_at(body, r.start)..byte_at(body, r.end));
    let mut cursor = within.as_ref().map_or(0, |w| w.start);
    for item in items {
        let outcome = place_one(
            body,
            &n,
            &old,
            item,
            &mut placed,
            &mut cursor,
            within.as_ref(),
        );
        outcomes.push(outcome);
    }
    if placed.is_empty() {
        return (body.to_string(), outcomes, Vec::new());
    }
    let (out, mut spans) = render(body, &placed);
    spans.sort_by_key(|s| s.1);
    let spans = spans
        .into_iter()
        .map(|(k, from, len)| (k, from..from + len))
        .collect();
    (out, outcomes, spans)
}

fn place_one(
    body: &str,
    n: &Norm,
    old: &[CriticSpan],
    item: &AiPlaceItem,
    placed: &mut Vec<Placed>,
    cursor: &mut usize,
    within: Option<&Range<usize>>,
) -> AiPlaceOutcome {
    let inside = |r: &Range<usize>| within.is_none_or(|w| w.start <= r.start && r.end <= w.end);
    let Some(anchor) = anchor_of(item) else {
        let AiPlaceItem::Note { text, at, .. } = item else {
            unreachable!("only notes have no anchor")
        };
        let mut p = byte_at(body, at.unwrap_or(u32::MAX));
        if !inside(&(p..p)) {
            return AiPlaceOutcome::Stale;
        }
        while p > 0 && matches!(body.as_bytes()[p - 1], b'\n' | b'\r') {
            p -= 1;
        }
        let Some(p) = point_at(old, p) else {
            return AiPlaceOutcome::InsideMarkup;
        };
        if placed.iter().any(|x| x.range.start < p && p < x.range.end) {
            return AiPlaceOutcome::Overlap;
        }
        if !prose_at(body, p) {
            return AiPlaceOutcome::InsideMarkup;
        }
        let cand = point(p, text);
        placed.push(cand);
        if spans_ok(body, old, placed) {
            return AiPlaceOutcome::Placed;
        }
        placed.pop();
        return AiPlaceOutcome::InsideMarkup;
    };
    if has_token(anchor) || has_blank_line(anchor) {
        return AiPlaceOutcome::UnsafeText;
    }
    if let AiPlaceItem::Edit { new, .. } = item
        && (has_token(new) || new.contains('\n') || new.contains('\r'))
    {
        return AiPlaceOutcome::UnsafeText;
    }
    let all: Vec<Range<usize>> = n
        .find_all(&norm_quote(anchor))
        .into_iter()
        .filter(|r| inside(r))
        .collect();
    if all.is_empty() {
        return AiPlaceOutcome::Stale;
    }
    let order = all
        .iter()
        .filter(|r| r.start >= *cursor)
        .chain(all.iter().filter(|r| r.start < *cursor));
    let mut first: Option<AiPlaceOutcome> = None;
    for r in order {
        let slice = &body[r.clone()];
        let why = if placed.iter().any(|x| overlaps(&x.range, r)) {
            Some(AiPlaceOutcome::Overlap)
        } else if has_blank_line(slice) || old.iter().any(|s| overlaps(&(s.from..s.to), r)) {
            Some(AiPlaceOutcome::Ambiguous)
        } else if has_token(slice) {
            Some(AiPlaceOutcome::UnsafeText)
        } else if !prose_at(body, r.start) || !prose_at(body, r.end) {
            Some(AiPlaceOutcome::InsideMarkup)
        } else {
            placed.push(ranged(body, item, r.clone()));
            if spans_ok(body, old, placed) {
                *cursor = r.end;
                return AiPlaceOutcome::Placed;
            }
            placed.pop();
            Some(AiPlaceOutcome::InsideMarkup)
        };
        first = first.or(why);
    }
    first.unwrap_or(AiPlaceOutcome::Stale)
}

pub fn is_marked(body: &str, s: &CriticSpan) -> bool {
    s.kind == CriticKind::Comment && body[s.inner.clone()].starts_with(MARK)
}

pub fn unmark(body: &str) -> (String, u32) {
    let spans = critic::spans(body);
    let mut cut: Vec<Range<usize>> = Vec::new();
    let mut removed = 0;
    for (i, s) in spans.iter().enumerate() {
        if !is_marked(body, s) {
            continue;
        }
        removed += 1;
        if critic::anchored(&spans, i) {
            let h = &spans[i - 1];
            cut.push(h.from..h.inner.start);
            cut.push(h.inner.end..h.to);
        }
        cut.push(s.from..s.to);
    }
    if cut.is_empty() {
        return (body.to_string(), 0);
    }
    cut.sort_by_key(|r| r.start);
    let mut out = String::with_capacity(body.len());
    let mut pos = 0;
    for r in cut {
        out.push_str(&body[pos..r.start]);
        pos = r.end;
    }
    out.push_str(&body[pos..]);
    (out, removed)
}

pub fn unplace(body: &str, placed: &[Written]) -> String {
    let spans = critic::spans(body);
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for (kind, r) in placed {
        let s = spans
            .iter()
            .find(|s| s.from == r.start && s.to == r.end && s.kind == *kind)
            .expect("a placed span is a span of the result");
        match kind {
            CriticKind::Highlight => {
                edits.push((s.from..s.inner.start, String::new()));
                edits.push((s.inner.end..s.to, String::new()));
            }
            CriticKind::Substitute => edits.push((s.from..s.to, body[s.old()].to_string())),
            _ => edits.push((s.from..s.to, String::new())),
        }
    }
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(body.len());
    let mut pos = 0;
    for (r, t) in edits {
        out.push_str(&body[pos..r.start]);
        out.push_str(&t);
        pos = r.end;
    }
    out.push_str(&body[pos..]);
    out
}
