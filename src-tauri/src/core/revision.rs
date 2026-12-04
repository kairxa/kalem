use std::collections::HashSet;
use std::ops::Range;

use serde::Deserialize;
use similar::{Algorithm, DiffOp as Op, capture_diff_slices};

use crate::core::critic::{self, CriticKind};
use crate::core::diff::diff_ops;
use crate::core::model::{DiffGranularity, DiffOpKind, RevisionMark, RevisionRound};

pub const REVISIONS_DIR: &str = ".kalem/revisions";
pub const ROUND_FILE: &str = "round.yaml";
pub const MAX_ROUNDS: usize = 4;

pub fn round_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix('r')?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

pub fn round_dir(n: u32) -> String {
    format!("{REVISIONS_DIR}/r{n}")
}

#[derive(Deserialize)]
struct RoundYaml {
    round: u32,
    started: String,
    docs: u32,
}

pub fn round_yaml(n: u32, started: &str, docs: u32) -> String {
    format!("round: {n}\nstarted: {started}\ndocs: {docs}\n")
}

pub fn parse_round(n: u32, bytes: &[u8]) -> Option<RevisionRound> {
    let y: RoundYaml = crate::core::project::format::from_yaml(bytes).ok()?;
    (y.round == n && !y.started.trim().is_empty()).then(|| RevisionRound {
        n,
        started: y.started.trim().to_string(),
        docs: y.docs,
    })
}

#[derive(Debug, Clone, Default)]
pub struct Stripped {
    pub text: String,
    pieces: Vec<(usize, usize)>,
    cuts: Vec<usize>,
}

impl Stripped {
    fn original(&self, p: usize) -> usize {
        let i = self
            .pieces
            .partition_point(|&(s, _)| s <= p)
            .saturating_sub(1);
        match self.pieces.get(i) {
            Some(&(s, o)) => o + (p - s),
            None => p,
        }
    }
}

pub fn strip_comments(body: &str, on: bool) -> Stripped {
    let identity = || Stripped {
        text: body.to_string(),
        pieces: vec![(0, 0)],
        cuts: Vec::new(),
    };
    if !on || !(body.contains("{>>") || body.contains("{==")) {
        return identity();
    }
    let mut comments: Vec<Range<usize>> = Vec::new();
    for s in critic::spans(body) {
        match s.kind {
            CriticKind::Comment => comments.push(s.from..s.to),
            CriticKind::Highlight => {
                comments.push(s.from..s.inner.start);
                comments.push(s.inner.end..s.to);
            }
            _ => {}
        }
    }
    if comments.is_empty() {
        return identity();
    }
    let mut out = Stripped {
        text: String::with_capacity(body.len()),
        ..Default::default()
    };
    let mut pos = 0;
    for c in comments {
        out.pieces.push((out.text.len(), pos));
        out.text.push_str(&body[pos..c.start]);
        out.cuts.push(out.text.len());
        pos = c.end;
    }
    out.pieces.push((out.text.len(), pos));
    out.text.push_str(&body[pos..]);
    out
}

pub fn paragraphs(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut open: Option<Range<usize>> = None;
    let mut start = 0;
    let bytes = text.as_bytes();
    while start <= text.len() {
        let nl = bytes[start..].iter().position(|&b| b == b'\n');
        let (end, next) = match nl {
            Some(i) => (start + i, start + i + 1),
            None => (text.len(), text.len() + 1),
        };
        let content_end = if nl.is_some() && end > start && bytes[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        let blank = bytes[start..content_end]
            .iter()
            .all(|&b| b == b' ' || b == b'\t');
        if blank {
            out.extend(open.take());
        } else {
            match &mut open {
                Some(p) => p.end = content_end,
                None => open = Some(start..content_end),
            }
        }
        start = next;
    }
    out.extend(open);
    out
}

#[derive(Debug, Clone, Default)]
pub struct Prepared {
    pub stripped: Stripped,
    pub paras: Vec<Range<usize>>,
}

impl Prepared {
    pub fn new(raw: &str) -> Self {
        Self::with(raw, true)
    }

    fn with(raw: &str, strip: bool) -> Self {
        let stripped = strip_comments(raw, strip);
        let paras = paragraphs(&stripped.text);
        Prepared { stripped, paras }
    }

    pub fn para(&self, i: usize) -> &str {
        &self.stripped.text[self.paras[i].clone()]
    }

    pub fn trimmed(&self) -> impl Iterator<Item = &str> {
        (0..self.paras.len()).map(|i| self.para(i).trim())
    }
}

pub struct RoundInput<'a> {
    pub n: u32,
    pub this: Option<&'a Prepared>,
    pub moved: &'a HashSet<String>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Rules {
    pub moved: bool,
    pub strip: bool,
    pub newest: bool,
}

impl Rules {
    pub const CONTRACT: Rules = Rules {
        moved: true,
        strip: true,
        newest: true,
    };
}

pub fn marks(body: &str, rounds: &[RoundInput]) -> Vec<RevisionMark> {
    marks_with(body, rounds, Rules::CONTRACT)
}

pub(crate) fn marks_with(body: &str, rounds: &[RoundInput], rules: Rules) -> Vec<RevisionMark> {
    if rounds.is_empty() {
        return Vec::new();
    }
    let cur = Prepared::with(body, rules.strip);
    let text = &cur.stripped.text;
    let mut owner = vec![0u32; text.len()];
    let mut order: Vec<&RoundInput> = rounds.iter().collect();
    order.sort_by_key(|r| r.n);
    if !rules.newest {
        order.reverse();
    }
    for round in order {
        for r in added(&cur, round, rules) {
            owner[r].fill(round.n);
        }
    }
    let mut cuts = cur.stripped.cuts.iter().copied().peekable();
    let mut runs: Vec<(Range<usize>, u32)> = Vec::new();
    let mut i = 0;
    while i < owner.len() {
        let n = owner[i];
        let mut j = i + 1;
        while j < owner.len() && owner[j] == n {
            j += 1;
        }
        let mut from = i;
        while let Some(&c) = cuts.peek() {
            if c <= from {
                cuts.next();
            } else if c < j {
                if n != 0 {
                    runs.push((from..c, n));
                }
                from = c;
                cuts.next();
            } else {
                break;
            }
        }
        if n != 0 && from < j {
            runs.push((from..j, n));
        }
        i = j;
    }
    let mut conv = Utf16::new(body);
    runs.into_iter()
        .map(|(r, round)| {
            let start = cur.stripped.original(r.start);
            let end = start + r.len();
            RevisionMark {
                from: conv.at(start),
                to: conv.at(end),
                round,
            }
        })
        .collect()
}

fn added(cur: &Prepared, round: &RoundInput, rules: Rules) -> Vec<Range<usize>> {
    let empty = Prepared::default();
    let base = round.this.unwrap_or(&empty);
    let old: Vec<&str> = (0..base.paras.len()).map(|i| base.para(i)).collect();
    let new: Vec<&str> = (0..cur.paras.len()).map(|i| cur.para(i)).collect();
    let mut out = Vec::new();
    let (mut del, mut ins) = (Vec::new(), Vec::new());
    let mut flush = |del: &mut Vec<usize>, ins: &mut Vec<usize>| {
        let kept: Vec<usize> = ins
            .drain(..)
            .filter(|&i| !(rules.moved && round.moved.contains(cur.para(i).trim())))
            .collect();
        region(cur, base, &std::mem::take(del), &kept, &mut out);
    };
    for op in capture_diff_slices(Algorithm::Myers, &old, &new) {
        match op {
            Op::Equal { .. } => flush(&mut del, &mut ins),
            Op::Delete {
                old_index, old_len, ..
            } => del.extend(old_index..old_index + old_len),
            Op::Insert {
                new_index, new_len, ..
            } => ins.extend(new_index..new_index + new_len),
            Op::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                del.extend(old_index..old_index + old_len);
                ins.extend(new_index..new_index + new_len);
            }
        }
    }
    flush(&mut del, &mut ins);
    out
}

fn region(
    cur: &Prepared,
    base: &Prepared,
    del: &[usize],
    ins: &[usize],
    out: &mut Vec<Range<usize>>,
) {
    if ins.is_empty() {
        return;
    }
    if del.is_empty() {
        out.extend(ins.iter().map(|&i| cur.paras[i].clone()));
        return;
    }
    let old = del
        .iter()
        .map(|&i| base.para(i))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut new = String::new();
    let mut at = Vec::with_capacity(ins.len());
    for (k, &i) in ins.iter().enumerate() {
        if k > 0 {
            new.push_str("\n\n");
        }
        at.push((new.len(), cur.paras[i].clone()));
        new.push_str(cur.para(i));
    }
    let cut = shared_cut(&old, &new);
    let mut pos = cut;
    for op in diff_ops(&old[cut..], &new[cut..], DiffGranularity::Char) {
        match op.kind {
            DiffOpKind::Equal => pos += op.text.len(),
            DiffOpKind::Delete => {}
            DiffOpKind::Insert => {
                let r = pos..pos + op.text.len();
                pos = r.end;
                for (start, para) in &at {
                    let (s, e) = (r.start.max(*start), r.end.min(start + para.len()));
                    if s < e {
                        out.push(para.start + (s - start)..para.start + (e - start));
                    }
                }
            }
        }
    }
}

fn shared_cut(a: &str, b: &str) -> usize {
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let common = x.iter().zip(y).take_while(|(p, q)| p == q).count();
    let mut i = common
        .min(x.len().saturating_sub(1))
        .min(y.len().saturating_sub(1));
    while i > 0 {
        let (prev, next) = (x[i - 1], x[i]);
        let crlf = prev == b'\r' && (next == b'\n' || y[i] == b'\n');
        if prev.is_ascii() && next.is_ascii() && y[i].is_ascii() && !crlf {
            return i;
        }
        i -= 1;
    }
    0
}

struct Utf16<'a> {
    text: &'a str,
    byte: usize,
    units: u32,
}

impl<'a> Utf16<'a> {
    fn new(text: &'a str) -> Self {
        Utf16 {
            text,
            byte: 0,
            units: 0,
        }
    }

    fn at(&mut self, byte: usize) -> u32 {
        if byte < self.byte {
            self.byte = 0;
            self.units = 0;
        }
        let n: usize = self.text[self.byte..byte]
            .chars()
            .map(char::len_utf16)
            .sum();
        self.units += n as u32;
        self.byte = byte;
        self.units
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_names() {
        assert_eq!(round_number("r1"), Some(1));
        assert_eq!(round_number("r12"), Some(12));
        for bad in ["r0", "r02", "rX", "r", "1", "R1", "r1a", "r-1"] {
            assert_eq!(round_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn round_yaml_reads_back() {
        let y = round_yaml(3, "2026-10-01T21:00:00+07:00", 12);
        let r = parse_round(3, y.as_bytes()).unwrap();
        assert_eq!(r.started, "2026-10-01T21:00:00+07:00");
        assert_eq!(r.docs, 12);
        assert!(
            parse_round(2, y.as_bytes()).is_none(),
            "another round's file"
        );
        assert!(parse_round(3, b"round: 3\n").is_none());
        assert!(parse_round(3, b"not: [yaml").is_none());
    }

    #[test]
    fn paragraphs_and_separators() {
        let t = "One\ntwo\n\n  \t\nThree\r\n\r\nFour";
        let p: Vec<&str> = paragraphs(t).into_iter().map(|r| &t[r]).collect();
        assert_eq!(p, ["One\ntwo", "Three", "Four"]);
        assert!(paragraphs("").is_empty());
        assert!(paragraphs("\n\n  \n").is_empty());
        let t = "a\r\nb\r\n";
        assert_eq!(paragraphs(t), vec![0..4usize]);
    }

    #[test]
    fn comments_are_stripped_with_a_map_back() {
        let s = strip_comments("Hi {>>note<<}there {>>x<<}.", true);
        assert_eq!(s.text, "Hi there .");
        assert_eq!(s.cuts, [3, 9]);
        assert_eq!(s.original(3), 13);
        assert_eq!(s.original(9), 26);
        assert_eq!(s.original(0), 0);
        let same = strip_comments("Hi {>>note<<}", false);
        assert_eq!(same.text, "Hi {>>note<<}");
    }

    #[test]
    fn highlight_marks_are_stripped_with_the_comment() {
        let s = strip_comments("The {==lamp==}{>>check<<}.", true);
        assert_eq!(s.text, "The lamp.");
        assert_eq!(s.cuts, [4, 8, 8]);
        assert_eq!(s.original(4), 7);
        assert_eq!(s.original(8), 25);
        assert_eq!(
            strip_comments("a {==b==} {++c++}", true).text,
            "a b {++c++}"
        );
    }
}
