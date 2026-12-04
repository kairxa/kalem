use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use super::codex::manuscript_docs;
use super::history::Slot;
use super::{EventSource, Inner, Project, Shared, frontmatter, ids};
use crate::core::diff::diff;
use crate::core::fs::TMP_SUFFIX;
use crate::core::model::{
    CheckpointReason, Diff, DiffGranularity, NodeKind, RevisionEnded, RevisionMarks, RevisionRound,
    RevisionStatus, VersionKind,
};
use crate::core::revision::{
    MAX_ROUNDS, Prepared, REVISIONS_DIR, ROUND_FILE, RoundInput, marks, parse_round, round_dir,
    round_number, round_yaml,
};
use crate::core::stats::iso;
use crate::core::watch::CoreEvent;
use crate::core::{Error, Result, log};

pub(super) struct RoundData {
    n: u32,
    docs: HashMap<String, Prepared>,
    moved: HashSet<String>,
}

#[derive(Default)]
pub(super) struct RevisionCache {
    rounds: Vec<(u32, Vec<u8>, Arc<RoundData>)>,
}

fn baseline_id(name: &str) -> Option<&str> {
    let id = name.strip_suffix(".md")?;
    (ids::is_valid(id) && crate::core::conflicts::by_name(name).is_none()).then_some(id)
}

impl Inner {
    fn rounds_on_disk(&self) -> Result<Vec<(RevisionRound, Vec<u8>)>> {
        if !self.disk.stat(REVISIONS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for e in self.disk.list(REVISIONS_DIR)? {
            let Some(n) = round_number(&e.name).filter(|_| e.is_dir) else {
                continue;
            };
            let Some(raw) = self
                .disk
                .read_opt(&format!("{}/{ROUND_FILE}", round_dir(n)))?
            else {
                continue;
            };
            if let Some(round) = parse_round(n, &raw) {
                out.push((round, raw));
            }
        }
        out.sort_by_key(|(r, _)| r.n);
        Ok(out)
    }

    pub(super) fn revision_status(&self) -> Result<RevisionStatus> {
        let rounds: Vec<RevisionRound> =
            self.rounds_on_disk()?.into_iter().map(|(r, _)| r).collect();
        Ok(RevisionStatus {
            current: rounds.last().map(|r| r.n),
            rounds,
        })
    }

    fn revision_rounds(&mut self) -> Result<Vec<Arc<RoundData>>> {
        let disk = self.rounds_on_disk()?;
        let newest = &disk[disk.len().saturating_sub(MAX_ROUNDS)..];
        let mut next = Vec::with_capacity(newest.len());
        for (round, raw) in newest {
            let cached = self
                .revisions
                .rounds
                .iter()
                .find(|(n, r, _)| *n == round.n && r == raw)
                .map(|(.., d)| d.clone());
            let data = match cached {
                Some(d) => d,
                None => Arc::new(self.read_round(round.n)?),
            };
            next.push((round.n, raw.clone(), data));
        }
        self.revisions.rounds = next;
        Ok(self
            .revisions
            .rounds
            .iter()
            .map(|(.., d)| d.clone())
            .collect())
    }

    fn read_round(&self, n: u32) -> Result<RoundData> {
        let dir = round_dir(n);
        let mut docs = HashMap::new();
        let mut moved = HashSet::new();
        for e in self.disk.list(&dir)? {
            if !e.is_file || e.name.starts_with('.') || e.name.ends_with(TMP_SUFFIX) {
                continue;
            }
            let Some(id) = baseline_id(&e.name) else {
                continue;
            };
            let Some(bytes) = self.disk.read_opt(&format!("{dir}/{}", e.name))? else {
                continue;
            };
            let p = Prepared::new(&String::from_utf8_lossy(&bytes));
            moved.extend(p.trimmed().map(str::to_string));
            docs.insert(id.to_string(), p);
        }
        Ok(RoundData { n, docs, moved })
    }

    fn remove_round(&mut self, dir: &str) -> Result<()> {
        let yaml = format!("{dir}/{ROUND_FILE}");
        if self.disk.stat(&yaml)?.is_some() {
            self.disk.remove_file(&yaml)?;
        }
        self.remove_all(dir)
    }

    fn remove_all(&mut self, rel: &str) -> Result<()> {
        assert!(
            rel.starts_with(&format!("{REVISIONS_DIR}/")) && !rel.split('/').any(|s| s == ".."),
            "revision removal outside .kalem/revisions/: {rel}"
        );
        if self.disk.is_link(rel)? {
            return self.disk.remove_link(rel);
        }
        match self.disk.stat(rel)? {
            None => Ok(()),
            Some(e) if !e.is_dir => self.disk.remove_file(rel),
            Some(_) => {
                for e in self.disk.list(rel)? {
                    self.remove_all(&format!("{rel}/{}", e.name))?;
                }
                self.disk.remove_dir(rel)
            }
        }
    }

    pub(super) fn revision_events(
        &mut self,
        paths: &[PathBuf],
        source: EventSource,
    ) -> Option<CoreEvent> {
        let root = self.disk.root.clone();
        let dir = root.join(REVISIONS_DIR);
        let fs = self.disk.fs.clone();
        let sync = source == EventSource::SyncApply;
        let theirs = paths.iter().any(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            p.starts_with(&dir)
                && !name.as_deref().is_some_and(|n| {
                    n.ends_with(TMP_SUFFIX) || crate::core::conflicts::by_name(n).is_some()
                })
                && !fs.stat(p).is_ok_and(|s| s.is_some_and(|s| s.is_dir))
                && (sync || !self.disk.writes.is_ours(fs.as_ref(), p))
        });
        if !theirs {
            return None;
        }
        self.disk.changed();
        self.revisions = RevisionCache::default();
        match self.revision_status() {
            Ok(s) => Some(CoreEvent::Revisions(s)),
            Err(e) => {
                log(&format!(
                    "revisions not listed: {}",
                    self.disk.shown_err(&e)
                ));
                None
            }
        }
    }
}

fn body_of(bytes: &[u8]) -> &[u8] {
    frontmatter::split_doc(bytes).body
}

impl Shared {
    pub fn revision_status(&self) -> Result<RevisionStatus> {
        self.inner().revision_status()
    }

    pub fn revision_start(&self) -> Result<RevisionStatus> {
        let mut g = self.inner();
        let n = g.revision_status()?.current.map_or(1, |c| c + 1);
        let dir = round_dir(n);
        let mut baselines = Vec::new();
        for id in manuscript_docs(&g.store) {
            let path = g.store.get(id)?.path.clone();
            let bytes = g.disk.read(&path)?;
            baselines.push((format!("{id}.md"), body_of(&bytes).to_vec()));
        }
        if g.disk.stat(REVISIONS_DIR)?.is_none() {
            g.disk.mkdir(REVISIONS_DIR)?;
        }
        match g.disk.stat(&dir)? {
            Some(_) => {
                let keep: HashSet<&str> = baselines.iter().map(|(n, _)| n.as_str()).collect();
                for e in g.disk.list(&dir)? {
                    if !keep.contains(e.name.as_str()) {
                        let rel = format!("{dir}/{}", e.name);
                        g.remove_all(&rel)?;
                    }
                }
            }
            None => g.disk.mkdir(&dir)?,
        }
        g.revisions = RevisionCache::default();
        for (name, body) in &baselines {
            g.disk.write(&format!("{dir}/{name}"), body)?;
        }
        let started = iso((g.clock)());
        let yaml = round_yaml(n, &started, baselines.len() as u32);
        g.disk
            .write(&format!("{dir}/{ROUND_FILE}"), yaml.as_bytes())?;
        log(&format!(
            "revision {n} started ({} baselines)",
            baselines.len()
        ));
        g.revision_status()
    }

    pub fn revision_end(&self) -> Result<RevisionEnded> {
        let mut slot = self.store();
        let status = self.inner().revision_status()?;
        if status.rounds.is_empty() {
            return Ok(RevisionEnded {
                checkpoint: None,
                status,
            });
        }
        let checkpoint = match &*slot {
            Slot::Off(_) => None,
            Slot::On(_) => {
                self.inner().flush_past_rows();
                self.commit_locked(
                    &mut slot,
                    VersionKind::Checkpoint,
                    Some(CheckpointReason::BeforeRevisionEnd),
                    None,
                    true,
                )?
            }
        };
        let mut g = self.inner();
        g.revisions = RevisionCache::default();
        for r in g.revision_status()?.rounds {
            g.remove_round(&round_dir(r.n))?;
        }
        log("revising finished: every round removed");
        Ok(RevisionEnded {
            checkpoint,
            status: g.revision_status()?,
        })
    }

    pub fn revision_marks(&self, id: &str, body: &str) -> Result<RevisionMarks> {
        let none = || RevisionMarks {
            id: id.to_string(),
            rounds: Vec::new(),
            marks: Vec::new(),
        };
        let rounds = {
            let mut g = self.inner();
            let node = g.store.get(id)?;
            let manuscript = g.store.manuscript.clone();
            if node.kind() != NodeKind::Doc || !g.store.is_within(id, &manuscript) {
                return Ok(none());
            }
            g.revision_rounds()?
        };
        if rounds.is_empty() {
            return Ok(none());
        }
        let inputs: Vec<RoundInput> = rounds
            .iter()
            .map(|r| RoundInput {
                n: r.n,
                this: r.docs.get(id),
                moved: &r.moved,
            })
            .collect();
        Ok(RevisionMarks {
            id: id.to_string(),
            rounds: rounds.iter().map(|r| r.n).collect(),
            marks: marks(body, &inputs),
        })
    }

    pub fn revision_compare(
        &self,
        id: &str,
        round: u32,
        granularity: DiffGranularity,
    ) -> Result<Diff> {
        let g = self.inner();
        if !g.revision_status()?.rounds.iter().any(|r| r.n == round) {
            return Err(Error::NotFound(format!("revision {round}")));
        }
        let node = g.store.get(id)?;
        if node.kind() != NodeKind::Doc {
            return Err(Error::Invalid(format!("{id} is a folder")));
        }
        let base = g
            .disk
            .read_opt(&format!("{}/{id}.md", round_dir(round)))?
            .unwrap_or_default();
        let file = g
            .disk
            .read_opt(&node.path)?
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        Ok(diff(&text(&base), &text(body_of(&file)), granularity))
    }
}

impl Project {
    pub fn revision_status(&self) -> Result<RevisionStatus> {
        self.shared.revision_status()
    }

    pub fn revision_start(&mut self) -> Result<RevisionStatus> {
        self.shared.revision_start()
    }

    pub fn revision_end(&mut self) -> Result<RevisionEnded> {
        self.shared.revision_end()
    }

    pub fn revision_marks(&self, id: &str, body: &str) -> Result<RevisionMarks> {
        self.shared.revision_marks(id, body)
    }

    pub fn revision_compare(
        &self,
        id: &str,
        round: u32,
        granularity: DiffGranularity,
    ) -> Result<Diff> {
        self.shared.revision_compare(id, round, granularity)
    }
}
