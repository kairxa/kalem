use std::borrow::Cow;
use std::ops::Range;

use std::sync::LazyLock;

use comrak::nodes::NodeValue;
use comrak::{Arena, Options, parse_document};
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CriticKind {
    Insert,
    Delete,
    Substitute,
    Highlight,
    Comment,
}

impl CriticKind {
    pub fn name(self) -> &'static str {
        match self {
            CriticKind::Insert => "insert",
            CriticKind::Delete => "delete",
            CriticKind::Substitute => "substitute",
            CriticKind::Highlight => "highlight",
            CriticKind::Comment => "comment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriticSpan {
    pub kind: CriticKind,
    pub from: usize,
    pub to: usize,
    pub inner: Range<usize>,
    pub arrow: Option<usize>,
}

impl CriticSpan {
    pub fn old(&self) -> Range<usize> {
        self.inner.start..self.arrow.unwrap_or(self.inner.end)
    }

    pub fn new_side(&self) -> Range<usize> {
        self.arrow.map_or(self.inner.start, |a| a + 2)..self.inner.end
    }
}

const FORMS: [(&str, &str, CriticKind); 5] = [
    ("{++", "++}", CriticKind::Insert),
    ("{--", "--}", CriticKind::Delete),
    ("{~~", "~~}", CriticKind::Substitute),
    ("{==", "==}", CriticKind::Highlight),
    ("{>>", "<<}", CriticKind::Comment),
];

pub fn spans(body: &str) -> Vec<CriticSpan> {
    spans_with(body, Rules::DIALECT)
}

pub fn anchored(spans: &[CriticSpan], i: usize) -> bool {
    i > 0
        && spans[i].kind == CriticKind::Comment
        && spans[i - 1].kind == CriticKind::Highlight
        && spans[i - 1].to == spans[i].from
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Rules {
    pub code: bool,
    pub blocks: bool,
    pub arrow: bool,
}

impl Rules {
    pub(crate) const DIALECT: Rules = Rules {
        code: true,
        blocks: true,
        arrow: true,
    };
}

pub(crate) fn spans_with(body: &str, rules: Rules) -> Vec<CriticSpan> {
    let mut out = Vec::new();
    if !FORMS.iter().any(|(open, ..)| body.contains(open)) {
        return out;
    }
    if rules.blocks {
        for r in prose_blocks(body) {
            scan(body, r, rules, &mut out);
        }
    } else {
        scan(body, 0..body.len(), rules, &mut out);
    }
    out
}

fn prose_blocks(body: &str) -> Vec<Range<usize>> {
    let mut o = Options::default();
    o.extension.footnotes = true;
    o.extension.table = true;
    o.parse.leave_footnote_definitions = true;
    let arena = Arena::new();
    let root = parse_document(&arena, body, &o);
    let starts = line_starts(body);
    let line_start = |line: usize| starts.get(line.wrapping_sub(1)).copied();
    let mut out: Vec<Range<usize>> = Vec::new();
    for n in root.descendants() {
        let d = n.data();
        if matches!(d.value, NodeValue::TableCell) {
            let (sp, ep) = (d.sourcepos.start, d.sourcepos.end);
            if let (Some(a), Some(b)) = (line_start(sp.line), line_start(ep.line)) {
                let (from, to) = (a + sp.column.saturating_sub(1), b + ep.column);
                if from < to
                    && to <= body.len()
                    && body.is_char_boundary(from)
                    && body.is_char_boundary(to)
                {
                    out.push(from..to);
                }
            }
            continue;
        }
        if !matches!(d.value, NodeValue::Paragraph | NodeValue::Heading(_)) {
            continue;
        }
        let (Some(from), Some(last)) = (
            line_start(d.sourcepos.start.line),
            line_start(d.sourcepos.end.line),
        ) else {
            continue;
        };
        let to = line_start(d.sourcepos.end.line + 1).unwrap_or(body.len());
        let to = to.max(last);
        out.push(from..to);
    }
    out.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(out.len());
    for r in out {
        match merged.last() {
            Some(prev) if r.start < prev.end => {}
            _ => merged.push(r),
        }
    }
    merged
}

fn line_starts(s: &str) -> Vec<usize> {
    let b = s.as_bytes();
    let mut out = vec![0];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\n' => out.push(i + 1),
            b'\r' if b.get(i + 1) != Some(&b'\n') => out.push(i + 1),
            _ => {}
        }
        i += 1;
    }
    out
}

struct LinkStart {
    image: bool,
    active: bool,
}

fn scan(body: &str, r: Range<usize>, rules: Rules, out: &mut Vec<CriticSpan>) {
    let b = body.as_bytes();
    let end = r.end;
    let mut i = r.start;
    let mut links: Vec<LinkStart> = Vec::new();
    let emails = body[r.clone()].contains('@');
    while i < end {
        let word_start = i == r.start || !b[i - 1].is_ascii_alphanumeric() && b[i - 1] != b'_';
        if rules.code
            && word_start
            && let Some(e) = bare_link_end(body, i, end, emails, links.iter().any(|l| l.active))
        {
            i = e;
            continue;
        }
        match b[i] {
            b'\\' => {
                i += if b.get(i + 1).is_some_and(|c| c.is_ascii_punctuation()) && i + 1 < end {
                    2
                } else {
                    1
                }
            }
            b'`' if rules.code => {
                let n = run(b, i, end, b'`');
                i = match next_run(b, i + n, end, n) {
                    Some(j) => j + n,
                    None => i + n,
                };
            }
            b'<' => {
                i = match inline_html_end(body, i, end, rules) {
                    Some(e) => e,
                    None => i + 1,
                };
            }
            b'[' if rules.code => {
                if let Some(m) = FOOTNOTE_REF.find(&body[i..end]) {
                    i += m.end();
                    continue;
                }
                links.push(LinkStart {
                    image: false,
                    active: true,
                });
                i += 1;
            }
            b'!' if rules.code && b.get(i + 1) == Some(&b'[') && i + 1 < end => {
                links.push(LinkStart {
                    image: true,
                    active: true,
                });
                i += 2;
            }
            b']' if rules.code => {
                i += 1;
                let Some(start) = links.pop() else { continue };
                if !start.active {
                    continue;
                }
                if !start.image {
                    links
                        .iter_mut()
                        .filter(|l| !l.image)
                        .for_each(|l| l.active = false);
                }
                if let Some(e) = link_tail_end(body, i, end) {
                    i = e;
                }
            }
            b'{' => match open_at(body, i, end, rules) {
                Some(s) => {
                    i = s.to;
                    out.push(s);
                }
                None => i += 1,
            },
            _ => i += 1,
        }
    }
}

static FOOTNOTE_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[\^[\p{L}\p{N}_-]+\]").unwrap());
static AUTOLINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[a-z][-\w+.]+:[^\s>]+|[a-z\d.!#$%&'*+/=?^_`{|}~-]+@[a-z\d](?:[a-z\d-]{0,61}[a-z\d])?(?:\.[a-z\d](?:[a-z\d-]{0,61}[a-z\d])?)*)>").unwrap()
});
static HTML_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^!--(?:-?>|(?s:.)*?-->)").unwrap());
static HTML_PI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\?(?s:.)*?\?>").unwrap());
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(?:![A-Z](?s:.)*?>|!\[CDATA\[(?s:.)*?\]\]>|/[a-zA-Z][\w-]*\s*>|[a-zA-Z][\w-]*(\s+[a-zA-Z:_][\w\-.:]*(?:\s*=\s*(?:[^\s"'=<>`]+|'[^']*'|"[^"]*"))?)*\s*/?>)"#).unwrap()
});

fn inline_html_end(body: &str, i: usize, end: usize, rules: Rules) -> Option<usize> {
    let after = &body[i + 1..end];
    if let Some(m) = HTML_COMMENT.find(after) {
        return Some(i + 1 + m.end());
    }
    if !rules.code {
        return None;
    }
    [&*AUTOLINK, &*HTML_PI, &*HTML_TAG]
        .iter()
        .find_map(|re| re.find(after))
        .map(|m| i + 1 + m.end())
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r')
}

fn skip_space(b: &[u8], mut i: usize, end: usize) -> usize {
    while i < end && is_space(b[i]) {
        i += 1;
    }
    i
}

fn link_tail_end(body: &str, i: usize, end: usize) -> Option<usize> {
    let b = body.as_bytes();
    match b.get(i) {
        Some(b'(') if i < end => {
            let mut pos = skip_space(b, i + 1, end);
            if let Some(dest) = link_dest_end(b, pos, end) {
                pos = skip_space(b, dest, end);
                if pos != dest
                    && let Some(t) = link_title_end(b, pos, end)
                {
                    pos = skip_space(b, t, end);
                }
            }
            (pos < end && b[pos] == b')').then_some(pos + 1)
        }
        Some(b'[') if i < end => {
            let mut esc = false;
            for (k, &c) in b.iter().enumerate().take(end.min(i + 1 + 999)).skip(i + 1) {
                if esc {
                    esc = false;
                } else if c == b']' {
                    return Some(k + 1);
                } else if c == b'[' {
                    return None;
                } else if c == b'\\' {
                    esc = true;
                }
            }
            None
        }
        _ => None,
    }
}

fn link_dest_end(b: &[u8], start: usize, end: usize) -> Option<usize> {
    if start < end && b[start] == b'<' {
        let mut esc = false;
        for (k, &c) in b.iter().enumerate().take(end).skip(start + 1) {
            if c == b'>' && !esc {
                return Some(k + 1);
            }
            if (c == b'<' && !esc) || c == b'\n' {
                return None;
            }
            esc = c == b'\\';
        }
        return None;
    }
    let (mut depth, mut pos, mut esc) = (0usize, start, false);
    while pos < end {
        let c = b[pos];
        if is_space(c) {
            break;
        } else if esc {
            esc = false;
        } else if c == b'(' {
            depth += 1;
        } else if c == b')' {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else if c == b'\\' {
            esc = true;
        }
        pos += 1;
    }
    (pos > start).then_some(pos)
}

fn link_title_end(b: &[u8], start: usize, end: usize) -> Option<usize> {
    let close = match b.get(start) {
        Some(b'"') => b'"',
        Some(b'\'') => b'\'',
        Some(b'(') => b')',
        _ => return None,
    };
    let mut esc = false;
    for (k, &c) in b.iter().enumerate().take(end).skip(start + 1) {
        if esc {
            esc = false;
        } else if c == close {
            return Some(k + 1);
        } else if c == b'\\' {
            esc = true;
        }
    }
    None
}

static BARE_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(www\.)|(https?://)|([A-Za-z0-9_.+-]{1,100}@)|(mailto:|xmpp:))").unwrap()
});
static BARE_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)+(?::\d+)?(?:/[^\s<]*)?").unwrap()
});
static LAST_TWO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+(?:$|[/:])").unwrap());
static BARE_EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9_.+-]+@[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_.-]+)+").unwrap()
});
static XMPP_RESOURCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^/[a-zA-Z\d@.]+").unwrap());
static ENTITY_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"&(?:#\d+|#x[a-f\d]+|\w+);$").unwrap());

fn bare_link_end(body: &str, i: usize, end: usize, emails: bool, open_link: bool) -> Option<usize> {
    let c = body.as_bytes()[i];
    if !(matches!(c, b'w' | b'h' | b'm' | b'x')
        || emails && (c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'+' | b'-')))
    {
        return None;
    }
    let text = &body[i..end];
    let m = BARE_START.captures(text)?;
    let prefix = m.get(0)?.end();
    let e = if m.get(1).is_some() || m.get(2).is_some() {
        let u = BARE_URL.find(&text[prefix..])?;
        let mut e = prefix + u.end();
        let domain = LAST_TWO.find(&text[prefix..e])?;
        if domain.as_str().contains('_') {
            return None;
        }
        loop {
            let s = &text[..e];
            let last = s.as_bytes()[e - 1];
            if b"?!.,:*_~".contains(&last)
                || last == b')' && s.matches(')').count() > s.matches('(').count()
            {
                e -= 1;
            } else if last == b';' {
                match ENTITY_END.find(s) {
                    Some(en) => e = en.start(),
                    None => break,
                }
            } else {
                break;
            }
            if e == 0 {
                return None;
            }
        }
        if open_link {
            let t = &text.as_bytes()[..e];
            let mut k = 0;
            while k < t.len() {
                match t[k] {
                    b']' => break,
                    b'[' => match t[k + 1..].iter().position(|&x| x == b']') {
                        Some(j) => k += j + 2,
                        None => break,
                    },
                    _ => k += 1,
                }
            }
            e = k;
        }
        e
    } else if m.get(3).is_some() {
        email_end(text, 0)?
    } else {
        let mut e = email_end(text, prefix)?;
        if m.get(4).map(|x| x.as_str()) == Some("xmpp:")
            && let Some(r) = XMPP_RESOURCE.find(&text[e..])
        {
            e += r.end();
        }
        e
    };
    (e > 0 && text[..e].contains('{')).then_some(i + e)
}

fn email_end(text: &str, from: usize) -> Option<usize> {
    let m = BARE_EMAIL.find(&text[from..])?;
    let s = m.as_str();
    match s.as_bytes()[s.len() - 1] {
        b'_' | b'-' => None,
        b'.' => Some(from + s.len() - 1),
        _ => Some(from + s.len()),
    }
}

fn run(b: &[u8], i: usize, end: usize, c: u8) -> usize {
    b[i..end].iter().take_while(|&&x| x == c).count()
}

fn next_run(b: &[u8], from: usize, end: usize, n: usize) -> Option<usize> {
    let mut i = from;
    while i < end {
        if b[i] == b'`' {
            let len = run(b, i, end, b'`');
            if len == n {
                return Some(i);
            }
            i += len;
        } else {
            i += 1;
        }
    }
    None
}

fn open_at(body: &str, i: usize, end: usize, rules: Rules) -> Option<CriticSpan> {
    let &(_, close, kind) = FORMS
        .iter()
        .find(|(open, ..)| body[i..end].starts_with(open))?;
    let inner_from = i + 3;
    let inner_to = inner_from + body[inner_from..end].find(close)?;
    let arrow = match kind {
        CriticKind::Substitute => match body[inner_from..inner_to].find("~>") {
            Some(a) => Some(inner_from + a),
            None if rules.arrow => return None,
            None => None,
        },
        _ => None,
    };
    Some(CriticSpan {
        kind,
        from: i,
        to: inner_to + 3,
        inner: inner_from..inner_to,
        arrow,
    })
}

pub fn rewrite(
    body: &str,
    spans: &[CriticSpan],
    f: &mut dyn FnMut(usize, &CriticSpan, &mut String),
) -> String {
    let mut out = String::with_capacity(body.len());
    let mut pos = 0;
    let mut next = 0;
    let find_comment = |from: usize| {
        body[from..].find("<!--").and_then(|c| {
            let at = from + c;
            body[at + 4..].find("-->").map(|e| (at, at + 4 + e + 3))
        })
    };
    let mut comment = find_comment(0);
    loop {
        while next < spans.len() && spans[next].from < pos {
            next += 1;
        }
        if comment.is_some_and(|(c, _)| c < pos) {
            comment = find_comment(pos);
        }
        let span_at = spans.get(next).map(|s| s.from);
        match (span_at, comment) {
            (Some(s), Some((c, e))) if c < s && e > s => {
                out.push_str(&body[pos..c + 1]);
                pos = c + 1;
            }
            (Some(s), Some((c, e))) if c < s => {
                out.push_str(&body[pos..c]);
                pos = e;
            }
            (None, Some((c, e))) => {
                out.push_str(&body[pos..c]);
                pos = e;
            }
            (Some(_), _) => {
                let s = &spans[next];
                out.push_str(&body[pos..s.from]);
                f(next, s, &mut out);
                pos = s.to;
                next += 1;
            }
            (None, None) => break,
        }
    }
    out.push_str(&body[pos..]);
    out
}

pub fn resolve(body: &str, reject: bool) -> String {
    let spans = spans(body);
    rewrite(body, &spans, &mut |_, s, out| {
        out.push_str(&body[kept(s, reject)]);
    })
}

pub fn kept(s: &CriticSpan, reject: bool) -> Range<usize> {
    let none = s.inner.start..s.inner.start;
    match (s.kind, reject) {
        (CriticKind::Insert, false) | (CriticKind::Delete, true) | (CriticKind::Highlight, _) => {
            s.inner.clone()
        }
        (CriticKind::Insert, true) | (CriticKind::Delete, false) | (CriticKind::Comment, _) => none,
        (CriticKind::Substitute, false) => s.new_side(),
        (CriticKind::Substitute, true) => s.old(),
    }
}

pub fn mask(body: &str) -> Cow<'_, str> {
    let spans = spans(body);
    let blanked: Vec<Range<usize>> = spans
        .iter()
        .filter_map(|s| match s.kind {
            CriticKind::Comment | CriticKind::Delete => Some(s.inner.clone()),
            CriticKind::Substitute => Some(s.old()),
            _ => None,
        })
        .filter(|r| !r.is_empty())
        .collect();
    if blanked.is_empty() {
        return Cow::Borrowed(body);
    }
    let mut out = String::with_capacity(body.len());
    let mut pos = 0;
    for r in blanked {
        out.push_str(&body[pos..r.start]);
        for c in body[r.clone()].chars() {
            match c {
                '\n' | '\r' => out.push(c),
                c => (0..c.len_utf16()).for_each(|_| out.push(' ')),
            }
        }
        pos = r.end;
    }
    out.push_str(&body[pos..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(body: &str) -> Vec<(&'static str, &str)> {
        spans(body)
            .into_iter()
            .map(|s| (s.kind.name(), &body[s.from..s.to]))
            .collect()
    }

    #[test]
    fn the_five_forms_and_their_sides() {
        let body = "a {++b++} c {--d--} e {~~f~>g~~} h {==i==}{>>j<<} k";
        let s = spans(body);
        assert_eq!(s.len(), 5);
        assert_eq!(&body[s[2].old()], "f");
        assert_eq!(&body[s[2].new_side()], "g");
        assert!(anchored(&s, 4));
        assert_eq!(resolve(body, false), "a b c  e g h i k");
        assert_eq!(resolve(body, true), "a  c d e f h i k");
    }

    #[test]
    fn blocks_code_and_comments() {
        assert_eq!(kinds("`{++x++}` {--y--}"), [("delete", "{--y--}")]);
        assert_eq!(kinds("a {++b\n\nc++}"), []);
        assert_eq!(kinds("> a {++b\n> c++}"), [("insert", "{++b\n> c++}")]);
        assert_eq!(kinds("```\n{++x++}\n```\n"), []);
        assert_eq!(kinds("x <!-- {++a++} --> {--b--}"), [("delete", "{--b--}")]);
        assert_eq!(kinds("[^1]: a {--b--}\n\nx[^1]"), [("delete", "{--b--}")]);
        assert_eq!(kinds("# T {++a\nb++}"), []);
        assert_eq!(kinds("- a\n\n  b {++c++}"), [("insert", "{++c++}")]);
        assert_eq!(kinds(">\tq {++r++}"), [("insert", "{++r++}")]);
        assert_eq!(
            kinds("ü {++é++}\r\nnext {--x--}"),
            [("insert", "{++é++}"), ("delete", "{--x--}")]
        );
    }

    #[test]
    fn html_comments_go_and_unclosed_ones_stay() {
        assert_eq!(resolve("a <!-- x\n\ny --> b", false), "a  b");
        assert_eq!(resolve("open <!-- stays", false), "open <!-- stays");
        assert_eq!(
            resolve("a <!-- c\n\n{--x--} -->", false),
            "a <!-- c\n\n -->"
        );
        assert_eq!(resolve("{++ unclosed", false), "{++ unclosed");
        assert_eq!(resolve("`{--x--}`", false), "`{--x--}`");
    }

    #[test]
    fn mask_keeps_utf16_offsets() {
        let body = "Kai {--Kai--} {~~Kai~>Mara~~} {>>Kai 😀<<} {++Kai++}";
        let m = mask(body);
        assert_eq!(m.encode_utf16().count(), body.encode_utf16().count());
        assert_eq!(m, "Kai {--   --} {~~   ~>Mara~~} {>>      <<} {++Kai++}");
        assert!(matches!(mask("plain"), Cow::Borrowed(_)));
    }
}
