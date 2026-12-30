use std::collections::HashSet;

use crate::critic::{self, CriticKind};
use crate::model::{CompileComments, CompileSuggestions};

pub const OPEN: char = '\u{FDD0}';
pub const CLOSE: char = '\u{FDD1}';
pub const POINT: char = '\u{FDD2}';
pub const END: char = '\u{FDD3}';
const DIGIT0: u32 = 0xFDE0;

pub fn is_sentinel(c: char) -> bool {
    ('\u{FDD0}'..='\u{FDEF}').contains(&c)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Ins,
    Del { sub: bool },
    Comment { n: u32, text: String },
}

#[derive(Debug, Default)]
pub struct Prepared {
    pub text: String,
    pub marks: Vec<Mark>,
}

pub fn accept(body: &str) -> String {
    prepare(
        body,
        CompileSuggestions::Accept,
        CompileComments::Drop,
        &HashSet::new(),
    )
    .text
}

pub fn prepare(
    body: &str,
    suggestions: CompileSuggestions,
    comments: CompileComments,
    plain: &HashSet<u32>,
) -> Prepared {
    let body: String = body.chars().filter(|c| !is_sentinel(*c)).collect();
    let spans = critic::spans(&body);
    let marked = suggestions == CompileSuggestions::Marked;
    let keep = comments == CompileComments::Keep;
    let reject = suggestions == CompileSuggestions::Reject;
    let mut marks: Vec<Mark> = Vec::new();
    let mut comment_n = 0;
    let text = critic::rewrite(&body, &spans, &mut |i, s, out| {
        let mut wrap = |mark: Mark, inner: &str, out: &mut String| {
            let id = marks.len() as u32;
            let text_too = !matches!(mark, Mark::Del { .. });
            marks.push(mark);
            if plain.contains(&id) {
                if text_too {
                    out.push_str(inner);
                }
            } else {
                sentinel(OPEN, id, out);
                out.push_str(inner);
                sentinel(CLOSE, id, out);
            }
        };
        match s.kind {
            CriticKind::Insert | CriticKind::Delete | CriticKind::Substitute if marked => {
                if s.kind != CriticKind::Insert {
                    wrap(
                        Mark::Del {
                            sub: s.kind == CriticKind::Substitute,
                        },
                        &body[s.old()],
                        out,
                    );
                }
                if s.kind != CriticKind::Delete {
                    wrap(Mark::Ins, &body[s.new_side()], out);
                }
            }
            CriticKind::Highlight
                if keep
                    && spans
                        .get(i + 1)
                        .is_some_and(|_| critic::anchored(&spans, i + 1)) =>
            {
                comment_n += 1;
                let c = &spans[i + 1];
                let mark = Mark::Comment {
                    n: comment_n,
                    text: one_line(&body[c.inner.clone()]),
                };
                wrap(mark, &body[s.inner.clone()], out);
            }
            CriticKind::Comment if keep && !critic::anchored(&spans, i) => {
                comment_n += 1;
                let id = marks.len() as u32;
                marks.push(Mark::Comment {
                    n: comment_n,
                    text: one_line(&body[s.inner.clone()]),
                });
                if !plain.contains(&id) {
                    sentinel(POINT, id, out);
                }
            }
            _ => out.push_str(&body[critic::kept(s, reject)]),
        }
    });
    Prepared { text, marks }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sentinel(kind: char, id: u32, out: &mut String) {
    out.push(kind);
    for d in format!("{id:x}").chars() {
        let v = d.to_digit(16).expect("hex digit");
        out.push(char::from_u32(DIGIT0 + v).expect("a noncharacter"));
    }
    out.push(END);
}

#[derive(Debug, PartialEq)]
pub enum Tok<'a> {
    Text(&'a str),
    Open(u32),
    Close(u32),
    Point(u32),
}

pub fn is_critic_marker_start(c: char) -> bool {
    matches!(c, OPEN | CLOSE | POINT)
}

pub fn tokens(s: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(at) = rest.find(is_critic_marker_start) {
        if at > 0 {
            out.push(Tok::Text(&rest[..at]));
        }
        let mut chars = rest[at..].char_indices();
        let (_, kind) = chars.next().expect("found");
        let mut id: Option<u32> = None;
        let mut used = kind.len_utf8();
        for (i, c) in chars {
            used = i + c.len_utf8();
            match c as u32 {
                v @ 0xFDE0..=0xFDEF => {
                    id = Some(
                        id.unwrap_or(0)
                            .saturating_mul(16)
                            .saturating_add(v - DIGIT0),
                    )
                }
                _ => break,
            }
        }
        match (kind, id) {
            (OPEN, Some(id)) => out.push(Tok::Open(id)),
            (CLOSE, Some(id)) => out.push(Tok::Close(id)),
            (POINT, Some(id)) => out.push(Tok::Point(id)),
            _ => {}
        }
        rest = &rest[at + used..];
    }
    if !rest.is_empty() {
        out.push(Tok::Text(rest));
    }
    out
}

pub fn ids(s: &str) -> Vec<u32> {
    tokens(s)
        .into_iter()
        .filter_map(|t| match t {
            Tok::Open(i) | Tok::Close(i) | Tok::Point(i) => Some(i),
            Tok::Text(_) => None,
        })
        .collect()
}

pub fn strip(s: &str) -> String {
    s.chars().filter(|c| !is_sentinel(*c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str, s: CompileSuggestions, c: CompileComments) -> (String, Vec<Mark>) {
        let p = prepare(body, s, c, &HashSet::new());
        let shown: String = tokens(&p.text)
            .into_iter()
            .map(|t| match t {
                Tok::Text(t) => t.to_string(),
                Tok::Open(i) => format!("<{i}>"),
                Tok::Close(i) => format!("</{i}>"),
                Tok::Point(i) => format!("<{i}/>"),
            })
            .collect();
        (shown, p.marks)
    }

    #[test]
    fn every_form() {
        assert_eq!(accept("a {++b++} c"), "a b c");
        assert_eq!(accept("a {--b--} c"), "a  c");
        assert_eq!(accept("a {~~b~>c~~} d"), "a c d");
        assert_eq!(accept("a {==b==}{>>note<<} c"), "a b c");
        assert_eq!(accept("a <!-- hidden\nlines --> b"), "a  b");
        assert_eq!(accept("open <!-- stays"), "open <!-- stays");
        assert_eq!(accept("{++ unclosed"), "{++ unclosed");
        assert_eq!(accept("x\u{FDD0}\u{FDE1}y"), "xy", "noncharacters go");
    }

    #[test]
    fn modes() {
        use CompileComments::*;
        use CompileSuggestions::*;
        let body = "a {++b++} {--c--} {~~d~>e~~} {==f==}{>>g<<} {>>h<<} i";
        assert_eq!(run(body, Reject, Drop).0, "a  c d f  i");
        let (t, m) = run(body, Marked, Drop);
        assert_eq!(t, "a <0>b</0> <1>c</1> <2>d</2><3>e</3> f  i");
        assert_eq!(
            m,
            [
                Mark::Ins,
                Mark::Del { sub: false },
                Mark::Del { sub: true },
                Mark::Ins
            ]
        );
        let (t, m) = run(body, Accept, Keep);
        assert_eq!(t, "a b  e <0>f</0> <1/> i");
        assert_eq!(
            m,
            [
                Mark::Comment {
                    n: 1,
                    text: "g".into()
                },
                Mark::Comment {
                    n: 2,
                    text: "h".into()
                }
            ]
        );
        let p = prepare(body, Marked, Keep, &HashSet::from([0, 1, 4]));
        assert_eq!(strip(&p.text), "a b  de f  i");
        assert_eq!(ids(&p.text), [2, 2, 3, 3, 5]);
    }
}
