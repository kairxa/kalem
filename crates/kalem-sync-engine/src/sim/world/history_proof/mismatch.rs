use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Key, Version};

use super::ListingSeen;

pub(super) enum ReadEvent {
    Page {
        starts_complete: bool,
        ends_complete: bool,
        rows: Vec<(Key, Version)>,
        gone: Vec<Key>,
    },
    Read {
        key: Key,
        served: Option<Version>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MismatchPhase {
    First,
    AfterRestart,
}

#[derive(Default)]
pub(super) struct ReadMismatchTracker {
    session: u64,
    epoch: Option<String>,
    stated_versions: BTreeMap<Key, Version>,
    complete_keys: Option<BTreeSet<Key>>,
    in_changes_wave: bool,
    mismatches: BTreeMap<Key, MismatchPhase>,
    relist_credit: bool,
}

impl ReadMismatchTracker {
    fn sync_scope(&mut self, session: u64, epoch: &Option<String>) {
        if self.session != session || &self.epoch != epoch {
            self.session = session;
            self.epoch.clone_from(epoch);
            self.stated_versions.clear();
            self.complete_keys = None;
            self.in_changes_wave = false;
            self.mismatches.clear();
            self.relist_credit = false;
        }
    }

    pub(super) fn claim_mismatch_relist(&mut self, seen: &mut ListingSeen) {
        if self.relist_credit && self.session == seen.session && self.epoch == seen.epoch {
            self.relist_credit = false;
            seen.mismatch_relist = true;
        }
    }

    pub(super) fn abort_complete(&mut self) {
        self.complete_keys = None;
        self.in_changes_wave = false;
    }

    pub(super) fn observe(&mut self, session: u64, epoch: &Option<String>, event: ReadEvent) {
        self.sync_scope(session, epoch);
        match event {
            ReadEvent::Page {
                starts_complete,
                ends_complete,
                rows,
                gone,
            } => {
                if starts_complete {
                    self.complete_keys = Some(BTreeSet::new());
                    self.in_changes_wave = false;
                } else if self.complete_keys.is_none() {
                    if !self.in_changes_wave {
                        self.relist_credit = false;
                        self.mismatches.retain(|_, phase| match phase {
                            MismatchPhase::First => {
                                *phase = MismatchPhase::AfterRestart;
                                true
                            }
                            MismatchPhase::AfterRestart => false,
                        });
                    }
                    self.in_changes_wave = !ends_complete;
                }
                for (key, version) in rows {
                    if let Some(shown) = self.complete_keys.as_mut() {
                        shown.insert(key.clone());
                    }
                    self.stated_versions.insert(key, version);
                }
                for key in gone {
                    if let Some(shown) = self.complete_keys.as_mut() {
                        shown.remove(&key);
                    }
                    self.stated_versions.remove(&key);
                    self.mismatches.remove(&key);
                }
                if ends_complete && let Some(shown) = self.complete_keys.take() {
                    self.stated_versions.retain(|key, _| shown.contains(key));
                    self.mismatches.clear();
                }
            }
            ReadEvent::Read { key, served } => {
                let Some(expected) = self.stated_versions.get(&key) else {
                    return;
                };
                if served.as_ref() == Some(expected) {
                    self.mismatches.remove(&key);
                } else {
                    match self.mismatches.get(&key).copied() {
                        None => {
                            self.mismatches.insert(key, MismatchPhase::First);
                        }
                        Some(MismatchPhase::First) => {}
                        Some(MismatchPhase::AfterRestart) => {
                            self.relist_credit = true;
                            self.mismatches.remove(&key);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ch: char) -> Key {
        Key::parse_remote(&format!("b/{}", ch.to_string().repeat(26))).expect("valid blob key")
    }

    fn listing(session: u64, epoch: Option<&str>, op: usize) -> ListingSeen {
        ListingSeen {
            dev: 0,
            session,
            epoch: epoch.map(str::to_owned),
            op,
            mismatch_relist: false,
        }
    }

    fn changes_page(rows: Vec<(Key, Version)>) -> ReadEvent {
        ReadEvent::Page {
            starts_complete: false,
            ends_complete: true,
            rows,
            gone: Vec::new(),
        }
    }

    #[test]
    fn s728_tracker_requires_repeated_mismatch_and_grants_one_shot_credit() {
        let k = key('a');
        let v1 = Version::new("1".to_owned());
        let v2 = Version::new("2".to_owned());
        let ep = Some("e1".to_owned());
        let mut t = ReadMismatchTracker::default();

        t.observe(1, &ep, changes_page(vec![(k.clone(), v1.clone())]));

        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: None,
            },
        );
        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: None,
            },
        );
        let mut first = listing(1, Some("e1"), 10);
        t.claim_mismatch_relist(&mut first);
        assert!(
            !first.mismatch_relist,
            "mismatches without an intervening Changes restart must not excuse a listing"
        );

        t.observe(1, &ep, changes_page(Vec::new()));
        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: None,
            },
        );
        let mut provoked = listing(1, Some("e1"), 11);
        t.claim_mismatch_relist(&mut provoked);
        assert!(
            provoked.mismatch_relist,
            "repeated mismatch across Changes restart excuses one listing"
        );

        let mut extra = listing(1, Some("e1"), 12);
        t.claim_mismatch_relist(&mut extra);
        assert!(
            !extra.mismatch_relist,
            "credit is consumed after one listing"
        );

        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: Some(v2.clone()),
            },
        );
        t.observe(1, &ep, changes_page(Vec::new()));
        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: Some(v2),
            },
        );
        t.observe(1, &ep, changes_page(Vec::new()));
        let mut stale = listing(1, Some("e1"), 13);
        t.claim_mismatch_relist(&mut stale);
        assert!(
            !stale.mismatch_relist,
            "credit must expire once a later Changes page runs"
        );

        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: None,
            },
        );
        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: Some(v1),
            },
        );
        t.observe(1, &ep, changes_page(Vec::new()));
        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k.clone(),
                served: None,
            },
        );
        let mut reset = listing(1, Some("e1"), 14);
        t.claim_mismatch_relist(&mut reset);
        assert!(
            !reset.mismatch_relist,
            "matching read resets prior mismatch"
        );

        t.observe(1, &ep, changes_page(Vec::new()));
        t.observe(
            1,
            &ep,
            ReadEvent::Read {
                key: k,
                served: None,
            },
        );
        let mut other_epoch = listing(1, Some("e2"), 15);
        t.claim_mismatch_relist(&mut other_epoch);
        assert!(!other_epoch.mismatch_relist);
        let mut other_session = listing(2, Some("e1"), 16);
        t.claim_mismatch_relist(&mut other_session);
        assert!(!other_session.mismatch_relist);
    }
}
