use std::sync::OnceLock;
use std::time::Instant;

use regex::Regex;
use similar::{Algorithm, DiffOp as Op, capture_diff_slices, capture_diff_slices_deadline};
use unicode_segmentation::UnicodeSegmentation;

use crate::counts::{count, is_cjk};
use crate::model::{Counts, Diff, DiffGranularity, DiffOp, DiffOpKind};

pub fn diff(old: &str, new: &str, granularity: DiffGranularity) -> Diff {
    let ops = diff_ops(old, new, granularity);
    summarize_ops(ops)
}

pub fn diff_bounded(
    old: &str,
    new: &str,
    granularity: DiffGranularity,
    max_bytes: usize,
    max_tokens: usize,
    max_ops: usize,
    deadline: Instant,
) -> Option<Diff> {
    if old.len() > max_bytes || new.len() > max_bytes || Instant::now() > deadline {
        return None;
    }
    let a = tokens_bounded(old, granularity, max_tokens, deadline)?;
    let b = tokens_bounded(new, granularity, max_tokens, deadline)?;
    let mut s = script_bounded(&a, &b, deadline)?;
    slide_bounded(&mut s, &a, &b, deadline)?;
    let s = join_spaces_bounded(s, &a, deadline)?;
    let ops = render_bounded(&s, &a, &b, max_ops, deadline)?;
    Some(summarize_ops(ops))
}

fn summarize_ops(ops: Vec<DiffOp>) -> Diff {
    let mut inserted = Counts::default();
    let mut deleted = Counts::default();
    for op in &ops {
        let c = count(&op.text);
        let sum = match op.kind {
            DiffOpKind::Insert => &mut inserted,
            DiffOpKind::Delete => &mut deleted,
            DiffOpKind::Equal => continue,
        };
        sum.words += c.words;
        sum.chars += c.chars;
    }
    Diff {
        ops,
        inserted,
        deleted,
    }
}

fn tokens_bounded(
    text: &str,
    granularity: DiffGranularity,
    max_tokens: usize,
    deadline: Instant,
) -> Option<Vec<&str>> {
    if Instant::now() >= deadline {
        return None;
    }
    match granularity {
        DiffGranularity::Char if text.is_ascii() => {
            ascii_graphemes_bounded(text, max_tokens, deadline)
        }
        DiffGranularity::Char => {
            let mut out = Vec::new();
            for (idx, g) in text.graphemes(true).enumerate() {
                if idx & 255 == 0 && Instant::now() >= deadline {
                    return None;
                }
                if out.len() >= max_tokens {
                    return None;
                }
                out.push(g);
            }
            Some(out)
        }
        DiffGranularity::Word => word_tokens_bounded(text, max_tokens, deadline),
    }
}

fn ascii_graphemes_bounded(text: &str, max_tokens: usize, deadline: Instant) -> Option<Vec<&str>> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len().min(max_tokens));
    let mut i = 0;
    while i < b.len() {
        if out.len() & 255 == 0 && Instant::now() >= deadline {
            return None;
        }
        if out.len() >= max_tokens {
            return None;
        }
        let n = if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
            2
        } else {
            1
        };
        out.push(&text[i..i + n]);
        i += n;
    }
    Some(out)
}

fn word_tokens_bounded(text: &str, max_tokens: usize, deadline: Instant) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((start, c)) = iter.next() {
        if out.len() & 255 == 0 && Instant::now() >= deadline {
            return None;
        }
        if out.len() >= max_tokens {
            return None;
        }
        if c.is_whitespace() {
            while iter.peek().is_some_and(|&(_, ch)| ch.is_whitespace()) {
                iter.next();
            }
        } else if !is_cjk(c) && is_word_char(c) {
            loop {
                match iter.peek().copied() {
                    Some((_, n)) if is_word_char(n) => {
                        iter.next();
                    }
                    Some((j_idx, n)) if is_joiner(n) => {
                        let rest = &text[j_idx + n.len_utf8()..];
                        if rest.chars().next().is_some_and(is_word_char) {
                            iter.next();
                            iter.next();
                        } else {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        }
        let end = iter.peek().map_or(text.len(), |&(b, _)| b);
        out.push(&text[start..end]);
    }
    Some(out)
}

fn script_bounded(a: &[&str], b: &[&str], deadline: Instant) -> Option<Vec<Step>> {
    if Instant::now() >= deadline {
        return None;
    }
    let raw = capture_diff_slices_deadline(Algorithm::Myers, a, b, Some(deadline));
    if Instant::now() >= deadline {
        return None;
    }
    let mut out = Vec::with_capacity(a.len().max(b.len()));
    for (idx, op) in raw.into_iter().enumerate() {
        if idx & 1023 == 0 && Instant::now() >= deadline {
            return None;
        }
        let (old, new) = (op.old_range(), op.new_range());
        match op {
            Op::Equal { .. } => out.extend(old.zip(new).map(|(o, n)| Step::Eq(o, n))),
            _ => {
                out.extend(old.map(Step::Del));
                out.extend(new.map(Step::Ins));
            }
        }
    }
    Some(out)
}

fn slide_bounded(s: &mut [Step], a: &[&str], b: &[&str], deadline: Instant) -> Option<()> {
    let mut i = 0;
    let mut checks = 0usize;
    while i < s.len() {
        checks += 1;
        if checks & 511 == 0 && Instant::now() > deadline {
            return None;
        }
        if matches!(s[i], Step::Eq(..)) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < s.len() && !matches!(s[j], Step::Eq(..)) {
            j += 1;
        }
        let all_ins = s[i..j].iter().all(|x| matches!(x, Step::Ins(_)));
        let all_del = s[i..j].iter().all(|x| matches!(x, Step::Del(_)));
        while j < s.len() {
            checks += 1;
            if checks & 511 == 0 && Instant::now() > deadline {
                return None;
            }
            let Step::Eq(o, n) = s[j] else { break };
            match s[i] {
                Step::Ins(first) if all_ins && b[first] == b[n] => {
                    s[i] = Step::Eq(o, first);
                    for (k, step) in s[i + 1..=j].iter_mut().enumerate() {
                        *step = Step::Ins(first + 1 + k);
                    }
                }
                Step::Del(first) if all_del && a[first] == a[o] => {
                    s[i] = Step::Eq(first, n);
                    for (k, step) in s[i + 1..=j].iter_mut().enumerate() {
                        *step = Step::Del(first + 1 + k);
                    }
                }
                _ => break,
            }
            i += 1;
            j += 1;
        }
        i = j;
    }
    Some(())
}

fn join_spaces_bounded(s: Vec<Step>, a: &[&str], deadline: Instant) -> Option<Vec<Step>> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if i & 1023 == 0 && Instant::now() > deadline {
            return None;
        }
        if !matches!(s[i], Step::Eq(..)) {
            out.push(s[i]);
            i += 1;
            continue;
        }
        let mut j = i;
        while j < s.len() && matches!(s[j], Step::Eq(..)) {
            j += 1;
        }
        let between = i > 0 && j < s.len();
        let blank = s[i..j].iter().all(|x| match x {
            Step::Eq(o, _) => a[*o].chars().all(char::is_whitespace),
            _ => false,
        });
        for step in &s[i..j] {
            match *step {
                Step::Eq(o, n) if between && blank => out.extend([Step::Del(o), Step::Ins(n)]),
                other => out.push(other),
            }
        }
        i = j;
    }
    Some(out)
}

fn render_bounded(
    s: &[Step],
    a: &[&str],
    b: &[&str],
    max_ops: usize,
    deadline: Instant,
) -> Option<Vec<DiffOp>> {
    let mut ops: Vec<DiffOp> = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if i & 1023 == 0 && Instant::now() > deadline {
            return None;
        }
        if let Step::Eq(o, _) = s[i] {
            push_op(&mut ops, DiffOpKind::Equal, a[o].to_string());
            if ops.len() > max_ops {
                return None;
            }
            i += 1;
            continue;
        }
        let mut del = String::new();
        let mut ins = String::new();
        while i < s.len() && !matches!(s[i], Step::Eq(..)) {
            match s[i] {
                Step::Del(o) => del.push_str(a[o]),
                Step::Ins(n) => ins.push_str(b[n]),
                Step::Eq(..) => unreachable!(),
            }
            i += 1;
        }
        push_op(&mut ops, DiffOpKind::Delete, del);
        push_op(&mut ops, DiffOpKind::Insert, ins);
        if ops.len() > max_ops {
            return None;
        }
    }
    Some(ops)
}

fn push_op(ops: &mut Vec<DiffOp>, kind: DiffOpKind, text: String) {
    if text.is_empty() {
        return;
    }
    match ops.last_mut() {
        Some(last) if last.kind == kind && kind == DiffOpKind::Equal => last.text.push_str(&text),
        _ => ops.push(DiffOp { kind, text }),
    }
}

pub fn diff_ops(old: &str, new: &str, granularity: DiffGranularity) -> Vec<DiffOp> {
    let (a, b) = (tokens(old, granularity), tokens(new, granularity));
    let mut script = script(&a, &b);
    slide(&mut script, &a, &b);
    let script = join_spaces(script, &a);
    render(&script, &a, &b)
}

pub fn tokens(text: &str, granularity: DiffGranularity) -> Vec<&str> {
    match granularity {
        DiffGranularity::Char if text.is_ascii() => ascii_graphemes(text),
        DiffGranularity::Char => text.graphemes(true).collect(),
        DiffGranularity::Word => word_tokens(text),
    }
}

fn ascii_graphemes(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let n = if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
            2
        } else {
            1
        };
        out.push(&text[i..i + n]);
        i += n;
    }
    out
}

fn is_word_char(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^[\p{L}\p{N}\p{M}]$").expect("valid class"));
    !is_cjk(c) && re.is_match(c.encode_utf8(&mut [0; 4]))
}

fn is_joiner(c: char) -> bool {
    matches!(c, '\'' | '’' | '-')
}

fn word_tokens(text: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|&(_, c)| c);
    let byte = |i: usize| chars.get(i).map_or(text.len(), |&(b, _)| b);
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        let start = i;
        i += 1;
        if c.is_whitespace() {
            while at(i).is_some_and(char::is_whitespace) {
                i += 1;
            }
        } else if !is_cjk(c) && is_word_char(c) {
            loop {
                match at(i) {
                    Some(n) if is_word_char(n) => i += 1,
                    Some(n) if is_joiner(n) && at(i + 1).is_some_and(is_word_char) => i += 2,
                    _ => break,
                }
            }
        }
        out.push(&text[byte(start)..byte(i)]);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Eq(usize, usize),
    Del(usize),
    Ins(usize),
}

fn script(a: &[&str], b: &[&str]) -> Vec<Step> {
    let mut out = Vec::with_capacity(a.len().max(b.len()));
    for op in capture_diff_slices(Algorithm::Myers, a, b) {
        let (old, new) = (op.old_range(), op.new_range());
        match op {
            Op::Equal { .. } => out.extend(old.zip(new).map(|(o, n)| Step::Eq(o, n))),
            _ => {
                out.extend(old.map(Step::Del));
                out.extend(new.map(Step::Ins));
            }
        }
    }
    out
}

fn slide(s: &mut [Step], a: &[&str], b: &[&str]) {
    let mut i = 0;
    while i < s.len() {
        if matches!(s[i], Step::Eq(..)) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < s.len() && !matches!(s[j], Step::Eq(..)) {
            j += 1;
        }
        let all_ins = s[i..j].iter().all(|x| matches!(x, Step::Ins(_)));
        let all_del = s[i..j].iter().all(|x| matches!(x, Step::Del(_)));
        while j < s.len() {
            let Step::Eq(o, n) = s[j] else { break };
            match s[i] {
                Step::Ins(first) if all_ins && b[first] == b[n] => {
                    s[i] = Step::Eq(o, first);
                    for (k, step) in s[i + 1..=j].iter_mut().enumerate() {
                        *step = Step::Ins(first + 1 + k);
                    }
                }
                Step::Del(first) if all_del && a[first] == a[o] => {
                    s[i] = Step::Eq(first, n);
                    for (k, step) in s[i + 1..=j].iter_mut().enumerate() {
                        *step = Step::Del(first + 1 + k);
                    }
                }
                _ => break,
            }
            i += 1;
            j += 1;
        }
        i = j;
    }
}

fn join_spaces(s: Vec<Step>, a: &[&str]) -> Vec<Step> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if !matches!(s[i], Step::Eq(..)) {
            out.push(s[i]);
            i += 1;
            continue;
        }
        let mut j = i;
        while j < s.len() && matches!(s[j], Step::Eq(..)) {
            j += 1;
        }
        let between = i > 0 && j < s.len();
        let blank = s[i..j].iter().all(|x| match x {
            Step::Eq(o, _) => a[*o].chars().all(char::is_whitespace),
            _ => false,
        });
        for step in &s[i..j] {
            match *step {
                Step::Eq(o, n) if between && blank => out.extend([Step::Del(o), Step::Ins(n)]),
                other => out.push(other),
            }
        }
        i = j;
    }
    out
}

fn render(s: &[Step], a: &[&str], b: &[&str]) -> Vec<DiffOp> {
    let mut ops: Vec<DiffOp> = Vec::new();
    let mut push = |kind: DiffOpKind, text: String| {
        if text.is_empty() {
            return;
        }
        match ops.last_mut() {
            Some(last) if last.kind == kind && kind == DiffOpKind::Equal => {
                last.text.push_str(&text)
            }
            _ => ops.push(DiffOp { kind, text }),
        }
    };
    let mut i = 0;
    while i < s.len() {
        if let Step::Eq(o, _) = s[i] {
            push(DiffOpKind::Equal, a[o].to_string());
            i += 1;
            continue;
        }
        let mut del = String::new();
        let mut ins = String::new();
        while i < s.len() && !matches!(s[i], Step::Eq(..)) {
            match s[i] {
                Step::Del(o) => del.push_str(a[o]),
                Step::Ins(n) => ins.push_str(b[n]),
                Step::Eq(..) => unreachable!(),
            }
            i += 1;
        }
        push(DiffOpKind::Delete, del);
        push(DiffOpKind::Insert, ins);
    }
    ops
}

#[cfg(test)]
mod ascii_tests {
    use unicode_segmentation::UnicodeSegmentation;

    #[test]
    fn the_ascii_fast_path_is_the_grapheme_split() {
        let all: String = (0u8..128).map(char::from).collect();
        for t in [
            all.as_str(),
            "a\r\nb\n\rc\r\r\n\n",
            "",
            "plain words, and \t tabs\r\n",
        ] {
            let want: Vec<&str> = t.graphemes(true).collect();
            assert_eq!(super::ascii_graphemes(t), want, "{t:?}");
        }
    }
}
