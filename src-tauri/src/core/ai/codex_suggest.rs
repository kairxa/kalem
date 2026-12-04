use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::book::Book;
use super::model::{AiCodexCandidate, SceneMemory};
use super::place::without_comments;
use super::reply::name_key;
use crate::core::Result;
use crate::core::fs::{ProjectFs, io_err};

pub const TOP: usize = 30;
pub const SNIPPET: usize = 160;
pub const BEFORE: usize = 60;

pub fn dismissed_path(root: &Path) -> PathBuf {
    root.join(".kalem").join("ai").join(super::memory::KEEP)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Dismissed {
    v: u32,
    names: Vec<String>,
}

pub fn dismissed(fs: &dyn ProjectFs, root: &Path) -> BTreeSet<String> {
    fs.read(&dismissed_path(root))
        .ok()
        .and_then(|b| serde_json::from_slice::<Dismissed>(&b).ok())
        .map(|d| d.names.iter().map(|n| name_key(n)).collect())
        .unwrap_or_default()
}

pub fn dismiss(fs: &dyn ProjectFs, root: &Path, names: &[String]) -> Result<()> {
    let mut all = dismissed(fs, root);
    all.extend(names.iter().map(|n| name_key(n)).filter(|n| !n.is_empty()));
    let file = Dismissed {
        v: 1,
        names: all.into_iter().collect(),
    };
    let path = dismissed_path(root);
    let dir = path.parent().expect("a folder").to_path_buf();
    fs.create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
    let mut json = serde_json::to_string_pretty(&file).expect("plain data");
    json.push('\n');
    fs.write_atomic(&path, json.as_bytes())
}

pub fn snippet(body: &str, name: &str) -> String {
    let flat: Vec<char> = body
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    let lower: Vec<String> = flat.iter().map(|c| c.to_lowercase().collect()).collect();
    let want: Vec<String> = name.chars().map(|c| c.to_lowercase().collect()).collect();
    let found = (!want.is_empty())
        .then(|| {
            (0..lower.len().saturating_sub(want.len() - 1))
                .find(|&i| lower[i..i + want.len()] == want[..])
        })
        .flatten();
    let at = found.unwrap_or(0);
    let name_end = found.map_or(0, |i| i + want.len());
    let mut start = at.saturating_sub(BEFORE);
    let mut end = (start + SNIPPET).min(flat.len());
    let cut_start = start > 0;
    let cut_end = end < flat.len();
    if cut_start && let Some(p) = flat[start..at].iter().position(|c| *c == ' ') {
        start += p + 1;
    }
    let from = name_end.max(start);
    if cut_end && let Some(p) = flat[from..end].iter().rposition(|c| *c == ' ') {
        end = from + p;
    }
    let text: String = flat[start..end].iter().collect();
    let mut out = String::new();
    if cut_start {
        out.push('…');
    }
    out.push_str(text.trim());
    if cut_end {
        out.push('…');
    }
    out
}

pub fn candidates(
    book: &Book,
    memories: &HashMap<String, SceneMemory>,
    dismissed: &BTreeSet<String>,
) -> Vec<AiCodexCandidate> {
    let mut known: HashSet<String> = HashSet::new();
    for e in &book.entries {
        for n in std::iter::once(&e.title)
            .chain(&e.aliases)
            .chain(&e.disabled)
        {
            known.insert(name_key(n));
        }
    }
    struct Seen {
        scenes: Vec<usize>,
        spellings: Vec<(String, u32)>,
    }
    let mut by_key: HashMap<String, Seen> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (i, s) in book.scenes.iter().enumerate() {
        let Some(m) = memories.get(&s.id) else {
            continue;
        };
        for r in m.who.iter().chain(&m.place) {
            let Some(name) = r.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
                continue;
            };
            let k = name_key(name);
            if known.contains(&k) || dismissed.contains(&k) {
                continue;
            }
            let seen = by_key.entry(k.clone()).or_insert_with(|| {
                order.push(k.clone());
                Seen {
                    scenes: Vec::new(),
                    spellings: Vec::new(),
                }
            });
            if seen.scenes.last() != Some(&i) {
                seen.scenes.push(i);
            }
            let spelled: String = name.nfc().collect();
            match seen.spellings.iter_mut().find(|(n, _)| *n == spelled) {
                Some((_, c)) => *c += 1,
                None => seen.spellings.push((spelled, 1)),
            }
        }
    }
    let mut out: Vec<(String, AiCodexCandidate)> = order
        .into_iter()
        .filter_map(|k| {
            let seen = by_key.remove(&k)?;
            if seen.scenes.len() < 2 {
                return None;
            }
            let mut best = &seen.spellings[0];
            for sp in &seen.spellings[1..] {
                if sp.1 > best.1 {
                    best = sp;
                }
            }
            let first = &book.scenes[seen.scenes[0]];
            Some((
                k,
                AiCodexCandidate {
                    name: best.0.clone(),
                    scenes: seen.scenes.len() as u32,
                    snippet: snippet(&without_comments(&first.body), &best.0),
                },
            ))
        })
        .collect();
    out.sort_by(|a, b| b.1.scenes.cmp(&a.1.scenes).then(a.0.cmp(&b.0)));
    out.truncate(TOP);
    out.into_iter().map(|(_, c)| c).collect()
}
