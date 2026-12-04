use std::sync::LazyLock;

use regex::Regex;

use super::model::AiCite;
use super::place::{comment_ranges, norm, norm_quote, utf16_at};

static MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\[S(\d{1,6})(?:\s*[:,]?\s*["“”«»„]([^"“”«»„\]\n]*)["“”«»„])?\]"#).unwrap()
});

pub type BodyOf<'a> = &'a dyn Fn(&str) -> Option<String>;

pub fn resolve(answer: &str, keys: &[String], body_of: BodyOf<'_>) -> (String, Vec<AiCite>) {
    let mut cites: Vec<AiCite> = Vec::new();
    let mut out = String::with_capacity(answer.len());
    let mut pos = 0;
    for m in MARKER.captures_iter(answer) {
        let whole = m.get(0).expect("a match");
        out.push_str(&answer[pos..whole.start()]);
        pos = whole.end();
        let n: usize = m[1].parse().unwrap_or(0);
        let Some(doc) = n.checked_sub(1).and_then(|i| keys.get(i)) else {
            trim_space_before(&mut out, &answer[pos..]);
            continue;
        };
        let quote = m.get(2).map_or("", |q| q.as_str()).trim().to_string();
        let cite = locate(doc, &quote, body_of);
        let k = match cites
            .iter()
            .position(|c| c.doc == cite.doc && c.quote == cite.quote)
        {
            Some(i) => i + 1,
            None => {
                cites.push(cite);
                cites.len()
            }
        };
        out.push_str(&format!("[{k}]"));
    }
    out.push_str(&answer[pos..]);
    (out.trim().to_string(), cites)
}

fn trim_space_before(out: &mut String, rest: &str) {
    if out.ends_with(' ') && (rest.starts_with(' ') || rest.starts_with(['.', ',', ';', ':'])) {
        out.pop();
    }
}

fn locate(doc: &str, quote: &str, body_of: BodyOf<'_>) -> AiCite {
    let none = AiCite {
        doc: doc.to_string(),
        start: 0,
        end: 0,
        quote: quote.to_string(),
        found: false,
    };
    if quote.is_empty() {
        return none;
    }
    let Some(body) = body_of(doc) else {
        return none;
    };
    let comments = comment_ranges(&body);
    let outside =
        |r: &std::ops::Range<usize>| !comments.iter().any(|c| c.start < r.end && r.start < c.end);
    match norm(&body)
        .find_all(&norm_quote(quote))
        .into_iter()
        .find(outside)
    {
        Some(r) => AiCite {
            start: utf16_at(&body, r.start),
            end: utf16_at(&body, r.end),
            found: true,
            ..none
        },
        None => none,
    }
}
