use std::collections::{BTreeMap, BTreeSet};

use git2::{Oid, Time};
use kalem_sync_engine::hist::{Coverage, Omission};
use kalem_sync_engine::model::IdentOf;
use kalem_sync_engine::paths::{file_name, never_sync};

use super::reader::{Park, RawEntry, TreeScan, TreeTurn, capture_path};
use crate::core::conflicts::{file_kind, needs_same_id, onedrive_candidates};
use crate::core::git::MAX_FILE;
use crate::core::git::checkpoint::{CheckpointFacts, OmissionKind};
use crate::core::model::ConflictFileKind;
use crate::core::project::conflicts::bytes_id;
use crate::core::project::syncapply::{ident_of, in_scope};

const ROWS_PER_TURN: usize = 32;

pub(in crate::sync) struct EligibleBlob {
    pub oid: Oid,
    pub size: u64,
    pub identity: IdentOf,
}

pub(in crate::sync) struct EligibleTree {
    scan: TreeScan,
    pub files: BTreeMap<String, EligibleBlob>,
    pub coverage: Coverage,
}

impl EligibleTree {
    pub(in crate::sync) fn message(&self) -> &str {
        &self.scan.message
    }

    pub(in crate::sync) fn time(&self) -> Time {
        self.scan.time
    }

    pub(in crate::sync) fn blob(&self, path: &str) -> Result<Vec<u8>, Park> {
        let entry = self.files.get(path).ok_or(Park::Unreadable)?;
        self.scan.blob(entry.oid, entry.size)
    }
}

pub(in crate::sync) struct Eligibility {
    result: EligibleTree,
    entries: Vec<RawEntry>,
    facts: BTreeMap<String, BlobFacts>,
    next: usize,
    phase: Phase,
}

enum Phase {
    Enumerate,
    ReadFacts,
    Select,
    Complete,
    Parked(Park),
}

struct BlobFacts {
    identity: IdentOf,
    pair_id: Option<String>,
}

impl Eligibility {
    pub(in crate::sync) fn new(scan: TreeScan, file_max: u64) -> Result<Self, Park> {
        let coverage = signed_coverage(&scan.facts, file_max)?;
        Ok(Self {
            result: EligibleTree {
                scan,
                coverage,
                files: BTreeMap::new(),
            },
            entries: Vec::new(),
            facts: BTreeMap::new(),
            next: 0,
            phase: Phase::Enumerate,
        })
    }

    pub(in crate::sync) fn turn(&mut self) -> Result<bool, Park> {
        let next = self.advance();
        if let Err(error) = &next {
            self.phase = Phase::Parked(error.clone());
        }
        next
    }

    fn advance(&mut self) -> Result<bool, Park> {
        match &self.phase {
            Phase::Enumerate => match self.result.scan.tree_turn()? {
                TreeTurn::Entries(entries) => self.entries.extend(entries),
                TreeTurn::Complete => self.phase = Phase::ReadFacts,
            },
            Phase::ReadFacts => self.read_facts()?,
            Phase::Select => self.select(),
            Phase::Complete => return Ok(true),
            Phase::Parked(error) => return Err(error.clone()),
        }
        Ok(matches!(self.phase, Phase::Complete))
    }

    fn read_facts(&mut self) -> Result<(), Park> {
        for _ in 0..ROWS_PER_TURN {
            let Some(entry) = self.entries.get(self.next) else {
                self.next = 0;
                self.phase = Phase::Select;
                break;
            };
            self.next += 1;
            if let Some(size) = entry.size {
                let path = &entry.path;
                let name = file_name(path);
                let pair_id_needed = needs_same_id(name)
                    || onedrive_candidates(name)
                        .iter()
                        .any(|c| c.ends_with(".ksketch.json"));
                let read = size <= MAX_FILE
                    && (in_scope(path) || pair_id_needed)
                    && !policy_excluded(path);
                let (identity, pair_id) = if read {
                    let bytes = self.result.scan.blob(entry.oid, size)?;
                    let pair_id = pair_id_needed.then(|| bytes_id(path, &bytes)).flatten();
                    (ident_of(path, &bytes), pair_id)
                } else {
                    (IdentOf::Out, None)
                };
                self.facts
                    .insert(path.clone(), BlobFacts { identity, pair_id });
                if read {
                    break;
                }
            }
        }
        Ok(())
    }

    fn select(&mut self) {
        for _ in 0..ROWS_PER_TURN {
            let Some(entry) = self.entries.get(self.next) else {
                self.phase = Phase::Complete;
                break;
            };
            select_entry(entry, &self.facts, &mut self.result);
            self.next += 1;
        }
    }

    pub(in crate::sync) fn finish(self) -> Option<EligibleTree> {
        matches!(self.phase, Phase::Complete).then_some(self.result)
    }
}

fn signed_coverage(facts: &CheckpointFacts, file_max: u64) -> Result<Coverage, Park> {
    let mut omitted = BTreeMap::new();
    for entry in &facts.omissions.omissions {
        let path = capture_path(entry.path.clone())?;
        let reason = match entry.kind {
            OmissionKind::TooLarge => Omission::TooLarge,
            OmissionKind::Excluded => Omission::Excluded,
            OmissionKind::Unsupported => Omission::Unsupported,
        };
        omitted.entry(path).or_insert(reason);
    }
    let mut unknown = BTreeSet::new();
    if let Some(raw) = &facts.omissions.overflow_scope {
        let path = if raw.is_empty() {
            String::new()
        } else {
            capture_path(raw.clone())?
        };
        unknown.insert(path);
    }
    Ok(Coverage {
        file_max,
        omitted,
        unknown,
    })
}

fn select_entry(entry: &RawEntry, facts: &BTreeMap<String, BlobFacts>, out: &mut EligibleTree) {
    let path = &entry.path;
    if outside_coverage(path, &out.coverage) {
        return;
    }
    let reason = if policy_excluded(path) {
        Omission::Excluded
    } else if entry.is_dir() {
        return;
    } else if let Some(size) = entry.size {
        if size > out.coverage.file_max.min(MAX_FILE) {
            Omission::TooLarge
        } else if onedrive_copy(path, facts) {
            Omission::Excluded
        } else {
            out.files.insert(
                path.clone(),
                EligibleBlob {
                    oid: entry.oid,
                    size,
                    identity: facts[path].identity.clone(),
                },
            );
            return;
        }
    } else {
        Omission::Unsupported
    };
    out.coverage.omitted.insert(path.clone(), reason);
}

fn outside_coverage(path: &str, coverage: &Coverage) -> bool {
    coverage.omitted.contains_key(path)
        || path
            .match_indices('/')
            .any(|(end, _)| matches!(coverage.omitted.get(&path[..end]), Some(Omission::Excluded)))
        || coverage.unknown.iter().any(|scope| within(path, scope))
}

fn policy_excluded(path: &str) -> bool {
    never_sync(path) || within(path, ".kalem/ai")
}

fn within(path: &str, scope: &str) -> bool {
    scope.is_empty()
        || path == scope
        || path
            .strip_prefix(scope)
            .is_some_and(|tail| tail.starts_with('/'))
}

fn onedrive_copy(path: &str, facts: &BTreeMap<String, BlobFacts>) -> bool {
    if path.split('/').any(|part| part.starts_with('.')) {
        return false;
    }
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    onedrive_candidates(file_name(path))
        .into_iter()
        .any(|name| {
            let original = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            if file_kind(&original) == ConflictFileKind::Other {
                return false;
            }
            facts.get(&original).is_some_and(|other| {
                !needs_same_id(&name)
                    || (other.pair_id.is_some() && other.pair_id == facts[path].pair_id)
            })
        })
}
