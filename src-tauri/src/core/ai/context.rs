use std::collections::{HashMap, HashSet};

use super::book::{Book, Entry, Scene};
use super::model::SceneMemory;
use super::place::without_comments;
use super::retrieve::{Index, Kind};
use super::tokens::tokens;

#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    pub text: String,
    pub tokens: u32,
    pub whole: bool,
    pub scenes: Vec<String>,
    pub keys: Vec<String>,
}

struct Fill {
    used: u32,
    budget: u32,
}

impl Fill {
    fn fits(&mut self, piece: &str) -> bool {
        let t = tokens(piece);
        if self.used + t > self.budget {
            return false;
        }
        self.used += t;
        true
    }
}

fn head(book: &Book) -> String {
    let mut s = format!("# {}\n\n", book.title);
    if let Some(l) = &book.logline {
        s.push_str(&format!("Logline: {l}\n"));
    }
    if let Some(sy) = &book.synopsis {
        s.push_str(&format!("Synopsis: {sy}\n"));
    }
    s.push('\n');
    s
}

fn entry_full(e: &Entry) -> String {
    let mut s = format!(
        "## {} ({}, {})\n",
        e.title,
        crate::core::codex::kind_label(e.kind, e.custom_kind.as_deref()),
        e.id
    );
    if !e.aliases.is_empty() {
        s.push_str(&format!("Aliases: {}\n", e.aliases.join("; ")));
    }
    if let Some(sum) = &e.summary {
        s.push_str(&format!("{sum}\n"));
    }
    let body = without_comments(&e.body);
    if !body.trim().is_empty() {
        s.push_str(&format!("\n{}\n", body.trim_end()));
    }
    s.push('\n');
    s
}

fn scene_full(key: &str, s: &Scene) -> String {
    format!(
        "## Scene {key}: {} ({})\n\n{}\n\n",
        s.title,
        s.id,
        without_comments(&s.body).trim_end()
    )
}

fn summary_line(key: &str, s: &Scene, m: &SceneMemory) -> String {
    format!("- {key} {}: {}\n", s.title, m.summary)
}

fn key(n: usize) -> String {
    format!("S{n}")
}

pub fn whole_book(book: &Book) -> String {
    let mut s = head(book);
    book.entries.iter().for_each(|e| s.push_str(&entry_full(e)));
    for (i, sc) in book.scenes.iter().enumerate() {
        s.push_str(&scene_full(&key(i + 1), sc));
    }
    s
}

enum Piece {
    Text(String),
    Summary(usize),
    Full(usize),
}

fn text(f: &mut Fill, pieces: &mut Vec<Piece>, s: String) -> bool {
    let ok = f.fits(&s);
    if ok {
        pieces.push(Piece::Text(s));
    }
    ok
}

pub fn assemble(
    book: &Book,
    memories: &HashMap<String, SceneMemory>,
    budget: u32,
    query: &str,
) -> Context {
    let whole = whole_book(book);
    let t = tokens(&whole);
    if t <= budget {
        return Context {
            text: whole,
            tokens: t,
            whole: true,
            scenes: book.scenes.iter().map(|s| s.id.clone()).collect(),
            keys: book.scenes.iter().map(|s| s.id.clone()).collect(),
        };
    }
    let wide = format!(
        "S{}",
        "9".repeat(book.scenes.len().max(1).to_string().len())
    );
    let mut f = Fill { used: 0, budget };
    let mut pieces: Vec<Piece> = Vec::new();
    text(&mut f, &mut pieces, head(book));
    if !book.entries.is_empty() && text(&mut f, &mut pieces, "## Entries\n".into()) {
        for e in &book.entries {
            let line = match &e.summary {
                Some(sum) => format!(
                    "- {} ({}): {sum}\n",
                    e.title,
                    crate::core::codex::kind_label(e.kind, e.custom_kind.as_deref())
                ),
                None => format!(
                    "- {} ({})\n",
                    e.title,
                    crate::core::codex::kind_label(e.kind, e.custom_kind.as_deref())
                ),
            };
            text(&mut f, &mut pieces, line);
        }
        text(&mut f, &mut pieces, "\n".into());
    }
    if text(&mut f, &mut pieces, "## Scene summaries\n".into()) {
        for (i, s) in book.scenes.iter().enumerate() {
            if let Some(m) = memories.get(&s.id)
                && f.fits(&summary_line(&wide, s, m))
            {
                pieces.push(Piece::Summary(i));
            }
        }
        text(&mut f, &mut pieces, "\n".into());
    }
    let mems: Vec<&SceneMemory> = book
        .scenes
        .iter()
        .filter_map(|s| memories.get(&s.id))
        .collect();
    let index = Index::build(book, &mems);
    let at: HashMap<&str, usize> = book
        .scenes
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();
    let mut seen = HashSet::new();
    let mut scenes = Vec::new();
    let limit = book.scenes.len() + mems.len();
    for hit in index.search(query, Some(&[Kind::Scene, Kind::Memory]), limit) {
        let Some(&i) = at.get(hit.id.as_str()) else {
            continue;
        };
        if !seen.insert(i) {
            continue;
        }
        if f.fits(&scene_full(&wide, &book.scenes[i])) {
            pieces.push(Piece::Full(i));
            scenes.push(book.scenes[i].id.clone());
        }
    }
    let mut included: Vec<usize> = pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Summary(i) | Piece::Full(i) => Some(*i),
            Piece::Text(_) => None,
        })
        .collect();
    included.sort();
    included.dedup();
    let n_of: HashMap<usize, usize> = included
        .iter()
        .enumerate()
        .map(|(n, &i)| (i, n + 1))
        .collect();
    let mut out = String::new();
    for p in &pieces {
        match p {
            Piece::Text(s) => out.push_str(s),
            Piece::Summary(i) => {
                let s = &book.scenes[*i];
                out.push_str(&summary_line(&key(n_of[i]), s, &memories[&s.id]));
            }
            Piece::Full(i) => out.push_str(&scene_full(&key(n_of[i]), &book.scenes[*i])),
        }
    }
    let tokens = tokens(&out);
    Context {
        text: out,
        tokens,
        whole: false,
        scenes,
        keys: included
            .iter()
            .map(|&i| book.scenes[i].id.clone())
            .collect(),
    }
}
