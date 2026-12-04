use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use super::book::Book;
use super::model::SceneMemory;
use super::tokens::is_cjk;
use crate::core::model::CodexKind;

const K1: f64 = 1.2;
const B: f64 = 0.75;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Scene,
    Codex,
    Lore,
    Memory,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Scene => "scene",
            Kind::Codex => "codex",
            Kind::Lore => "lore",
            Kind::Memory => "memory",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        [Kind::Scene, Kind::Codex, Kind::Lore, Kind::Memory]
            .into_iter()
            .find(|k| k.name() == s)
    }
}

pub fn terms(text: &str) -> Vec<String> {
    let norm: String = if unicode_normalization::is_nfc(text) {
        text.to_lowercase()
    } else {
        text.nfc().collect::<String>().to_lowercase()
    };
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in norm.chars() {
        if is_cjk(c) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(c.to_string());
        } else if c.is_alphanumeric() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[derive(Debug, Clone)]
pub struct DocRef {
    pub kind: Kind,
    pub id: String,
    pub title: String,
    len: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub kind: Kind,
    pub id: String,
    pub title: String,
    pub score: f64,
}

#[derive(Default)]
pub struct Index {
    pub docs: Vec<DocRef>,
    postings: HashMap<String, Vec<(u32, u32)>>,
    avg_len: f64,
}

impl Index {
    fn add(&mut self, kind: Kind, id: &str, title: &str, fields: &[(&str, u32)]) {
        let doc = self.docs.len() as u32;
        let mut tf: HashMap<String, u32> = HashMap::new();
        let mut len = 0u32;
        for (text, weight) in fields {
            for t in terms(text) {
                *tf.entry(t).or_insert(0) += weight;
                len += weight;
            }
        }
        for (t, n) in tf {
            self.postings.entry(t).or_default().push((doc, n));
        }
        self.docs.push(DocRef {
            kind,
            id: id.to_string(),
            title: title.to_string(),
            len,
        });
    }

    pub fn build(book: &Book, memories: &[&SceneMemory]) -> Index {
        let mut ix = Index::default();
        for s in &book.scenes {
            ix.add(
                Kind::Scene,
                &s.id,
                &s.title,
                &[
                    (&s.title, 2),
                    (s.synopsis.as_deref().unwrap_or(""), 1),
                    (&s.body, 1),
                ],
            );
        }
        for e in &book.entries {
            let kind = match e.kind {
                CodexKind::Lore => Kind::Lore,
                _ => Kind::Codex,
            };
            let aliases = e.aliases.join(" ");
            ix.add(
                kind,
                &e.id,
                &e.title,
                &[
                    (&e.title, 2),
                    (&aliases, 2),
                    (e.summary.as_deref().unwrap_or(""), 1),
                    (&e.body, 1),
                ],
            );
        }
        let titles: HashMap<&str, &str> = book
            .scenes
            .iter()
            .map(|s| (s.id.as_str(), s.title.as_str()))
            .collect();
        for m in memories {
            let changes = m.changes.join("\n");
            ix.add(
                Kind::Memory,
                &m.id,
                titles.get(m.id.as_str()).copied().unwrap_or(""),
                &[
                    (&m.summary, 1),
                    (m.when.as_deref().unwrap_or(""), 1),
                    (&changes, 1),
                ],
            );
        }
        let total: u64 = ix.docs.iter().map(|d| d.len as u64).sum();
        ix.avg_len = if ix.docs.is_empty() {
            0.0
        } else {
            total as f64 / ix.docs.len() as f64
        };
        ix
    }

    pub fn search(&self, query: &str, kinds: Option<&[Kind]>, limit: usize) -> Vec<Hit> {
        let mut q = terms(query);
        q.sort();
        q.dedup();
        let n = self.docs.len() as f64;
        let mut scores: HashMap<u32, f64> = HashMap::new();
        for t in &q {
            let Some(list) = self.postings.get(t) else {
                continue;
            };
            let df = list.len() as f64;
            let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
            for &(doc, tf) in list {
                let dl = self.docs[doc as usize].len as f64;
                let tf = tf as f64;
                let norm = 1.0 - B + B * dl / self.avg_len.max(1.0);
                *scores.entry(doc).or_insert(0.0) += idf * tf * (K1 + 1.0) / (tf + K1 * norm);
            }
        }
        let mut hits: Vec<Hit> = scores
            .into_iter()
            .map(|(doc, score)| {
                let d = &self.docs[doc as usize];
                Hit {
                    kind: d.kind,
                    id: d.id.clone(),
                    title: d.title.clone(),
                    score,
                }
            })
            .filter(|h| kinds.is_none_or(|k| k.contains(&h.kind)))
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then(a.kind.cmp(&b.kind))
                .then(a.id.cmp(&b.id))
        });
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_rule() {
        assert_eq!(
            terms("Mara's café — CAFÉ 1998! 駅のホーム"),
            [
                "mara", "s", "café", "café", "1998", "駅", "の", "ホ", "ー", "ム"
            ]
        );
        assert_eq!(terms("cafe\u{301}"), ["café"]);
    }
}
