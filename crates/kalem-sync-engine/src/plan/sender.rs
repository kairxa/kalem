use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::unicode::fold_path;
use crate::model::Key;
use crate::state::SyncState;

use super::types::{Hold, Push};

#[must_use]
pub fn is_claim(push: &Push, state: &SyncState) -> bool {
    if push.blake3.is_none() {
        return false;
    }
    match state.entries.get(&push.key) {
        None => true,
        Some(entry) => fold_path(&push.path) != fold_path(&entry.path),
    }
}

pub(crate) fn vacates(push: &Push, state: &SyncState, fold: &str) -> bool {
    let Some(entry) = state.entries.get(&push.key) else {
        return false;
    };
    if fold_path(&entry.path) != fold {
        return false;
    }
    if push.blake3.is_none() {
        return true;
    }
    fold_path(&push.path) != fold
}

pub(crate) fn claim_cycles(pushes: &[Push], state: &SyncState) -> BTreeSet<Key> {
    let claims: Vec<&Push> = pushes.iter().filter(|p| is_claim(p, state)).collect();
    let mut entry_folds: BTreeMap<Key, String> = BTreeMap::new();
    for claim in &claims {
        if let Some(entry) = state.entries.get(&claim.key) {
            entry_folds.insert(claim.key.clone(), fold_path(&entry.path));
        }
    }
    let mut takes: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    for a in &claims {
        let a_fold = fold_path(&a.path);
        for b in &claims {
            if a.key != b.key && entry_folds.get(&b.key).is_some_and(|held| *held == a_fold) {
                takes.entry(a.key.clone()).or_default().push(b.key.clone());
            }
        }
    }
    let mut in_cycle: BTreeSet<Key> = BTreeSet::new();
    for claim in &claims {
        let mut seen: BTreeSet<Key> = BTreeSet::from([claim.key.clone()]);
        let mut frontier: Vec<Key> = takes.get(&claim.key).cloned().unwrap_or_default();
        while let Some(next) = frontier.pop() {
            if next == claim.key {
                in_cycle.insert(claim.key.clone());
                break;
            }
            if seen.insert(next.clone()) {
                frontier.extend(takes.get(&next).cloned().unwrap_or_default());
            }
        }
    }
    in_cycle
}

#[must_use]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 152 lines and complexity 28"
)]
pub fn order(
    pushes: Vec<Push>,
    state: &SyncState,
    blocked: &BTreeMap<Key, Hold>,
    remote_folds: &BTreeSet<String>,
) -> (Vec<Push>, Vec<(Push, Hold)>) {
    let mut ready: Vec<Push> = Vec::new();
    let claims: Vec<Push> = pushes
        .iter()
        .filter(|p| is_claim(p, state))
        .cloned()
        .collect();
    let mut claim_folds: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for claim in &claims {
        claim_folds
            .entry(fold_path(&claim.path))
            .or_default()
            .push(claim.key.clone());
    }
    let in_cycle = claim_cycles(&pushes, state);
    let pushed_keys: BTreeSet<Key> = pushes.iter().map(|p| p.key.clone()).collect();
    let mut waited: BTreeMap<Key, Hold> = BTreeMap::new();
    if !in_cycle.is_empty()
        && let Some(hold) = in_cycle.iter().find_map(|key| blocked.get(key))
    {
        for claim in &claims {
            if in_cycle.contains(&claim.key) {
                waited.insert(claim.key.clone(), *hold);
            }
        }
    }
    loop {
        let mut added = false;
        for push in &pushes {
            if !is_claim(push, state) || waited.contains_key(&push.key) {
                continue;
            }
            let fold = fold_path(&push.path);
            let mut cause: Option<Hold> = None;
            for other in &pushes {
                if other.key == push.key {
                    continue;
                }
                if vacates(other, state, &fold)
                    && let Some(hold) = waited.get(&other.key).or_else(|| blocked.get(&other.key))
                {
                    cause = Some(*hold);
                    break;
                }
            }
            if cause.is_none() {
                cause = blocked
                    .iter()
                    .find(|entry| {
                        !pushed_keys.contains(entry.0)
                            && state
                                .entries
                                .get(entry.0)
                                .is_some_and(|e| fold_path(&e.path) == fold)
                    })
                    .map(|(_, hold)| *hold);
            }
            if cause.is_none() && in_cycle.contains(&push.key) {
                cause = in_cycle.iter().find_map(|key| waited.get(key)).copied();
            }
            if let Some(hold) = cause {
                waited.insert(push.key.clone(), hold);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    let waiting: Vec<(Push, Hold)> = pushes
        .iter()
        .filter_map(|push| waited.get(&push.key).map(|hold| (push.clone(), *hold)))
        .collect();
    let waiting_keys: BTreeSet<Key> = waiting.iter().map(|(p, _)| p.key.clone()).collect();
    let freed_folds: BTreeSet<String> = {
        let mut folds = BTreeSet::new();
        for entry in state.entries.values() {
            let fold = fold_path(&entry.path);
            if pushes.iter().any(|other| vacates(other, state, &fold)) {
                folds.insert(fold);
            }
        }
        folds
    };
    for push in pushes {
        if waiting_keys.contains(&push.key) {
            continue;
        }
        if is_claim(&push, state) {
            let fold = fold_path(&push.path);
            let freed = freed_folds.contains(&fold);
            let in_own_cycle = in_cycle.contains(&push.key);
            if remote_folds.contains(&fold) && !freed && !in_own_cycle {
                ready.push(push);
                continue;
            }
        }
        ready.push(push);
    }
    ready.sort_by(|a, b| {
        let a_claim = is_claim(a, state);
        let b_claim = is_claim(b, state);
        a_claim.cmp(&b_claim).then_with(|| {
            let a_folder = a.path.ends_with("_folder.yaml");
            let b_folder = b.path.ends_with("_folder.yaml");
            b_folder.cmp(&a_folder).then_with(|| a.key.cmp(&b.key))
        })
    });
    let rounds = ready.len().saturating_mul(ready.len()).saturating_add(1);
    for _ in 0..rounds {
        let mut moved = false;
        let mut index = 0;
        while index < ready.len() {
            if !is_claim(&ready[index], state) || in_cycle.contains(&ready[index].key) {
                index += 1;
                continue;
            }
            let fold = fold_path(&ready[index].path);
            let mut after: Option<usize> = None;
            for (other, push) in ready.iter().enumerate() {
                if other != index && vacates(push, state, &fold) {
                    after = Some(after.map_or(other, |found| found.max(other)));
                }
            }
            if let Some(wanted) = after
                && wanted > index
            {
                let claim = ready.remove(index);
                ready.insert(wanted, claim);
                moved = true;
                break;
            }
            index += 1;
        }
        if !moved {
            break;
        }
    }
    let mut cycle: Vec<Push> = ready
        .iter()
        .filter(|p| in_cycle.contains(&p.key))
        .cloned()
        .collect();
    cycle.sort_by(|a, b| a.key.cmp(&b.key));
    if !cycle.is_empty() {
        let mut rest: Vec<Push> = ready
            .into_iter()
            .filter(|p| !in_cycle.contains(&p.key))
            .collect();
        rest.extend(cycle);
        ready = rest;
    }
    (ready, waiting)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{B3, DeviceId, Stamp, Version};
    use crate::remote::Cond;
    use crate::state::{Base, Entry};
    use std::collections::{BTreeMap, BTreeSet};

    fn device() -> DeviceId {
        DeviceId::parse("abcdefgh").expect("a device")
    }

    fn key(id: &str) -> Key {
        Key::parse(&format!("f/{id}")).expect("a key")
    }

    fn entry(path: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            version: Version::new("1".to_owned()),
            stamp: Stamp {
                counter: 1,
                device: device(),
            },
            base: Base::Live {
                blake3: B3::of(b"x"),
                size: 1,
            },
            ident: None,
            sealed_size: None,
        }
    }

    fn push(key: &Key, path: &str, tomb: bool) -> Push {
        Push {
            key: key.clone(),
            reason: super::super::types::PushReason::Edit,
            cond: Cond::IfMatch(Version::new("1".to_owned())),
            path: path.to_owned(),
            blake3: if tomb { None } else { Some(B3::of(b"x")) },
            size: if tomb { None } else { Some(1) },
            ident: None,
            base: None,
        }
    }

    fn state() -> SyncState {
        SyncState {
            device: device(),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: BTreeMap::from([
                (key(&"a".repeat(26)), entry("manuscript/a.md")),
                (
                    key(&format!("{}e", "a".repeat(25))),
                    entry("manuscript/b.md"),
                ),
            ]),
            pending: BTreeMap::new(),
            applying: BTreeMap::new(),
            strays: BTreeMap::new(),
            parked: BTreeMap::new(),
            pause: None,
            bulk_keep: BTreeSet::new(),
            opaque_hold: BTreeSet::new(),
            first_sync: None,
            first_sync_cleanup: Default::default(),
            remote_missing: Default::default(),
            adopted_reports: BTreeMap::new(),
            eol_forms: BTreeMap::new(),
            activity: Default::default(),
            history: Default::default(),
            provisional: false,
        }
    }

    #[test]
    fn a_case_only_rename_is_not_a_claim() {
        let state = state();
        let k = key(&"a".repeat(26));
        assert!(!is_claim(&push(&k, "manuscript/A.md", false), &state));
        assert!(is_claim(&push(&k, "manuscript/c.md", false), &state));
        assert!(is_claim(
            &push(
                &key(&format!("{}e", "b".repeat(25))),
                "manuscript/n.md",
                false
            ),
            &state
        ));
    }

    #[test]
    fn vacaters_go_first_and_blocked_claims_wait() {
        let state = state();
        let a = key(&"a".repeat(26));
        let b = key(&format!("{}e", "a".repeat(25)));
        let vacate = push(&a, "manuscript/c.md", false);
        let claim = push(&b, "manuscript/a.md", false);
        let (ordered, waiting) = order(
            vec![claim.clone(), vacate.clone()],
            &state,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(waiting.is_empty());
        assert_eq!(ordered[0].key, a);
        let blocked = BTreeMap::from([(a.clone(), Hold::Frozen)]);
        let (ordered, waiting) = order(vec![claim, vacate], &state, &blocked, &BTreeSet::new());
        assert_eq!(ordered.len(), 1);
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].1, Hold::Frozen);
    }

    #[test]
    fn a_cycle_goes_in_key_order_and_a_blocked_cycle_waits() {
        let state = state();
        let a = key(&"a".repeat(26));
        let b = key(&format!("{}e", "a".repeat(25)));
        let to_b = push(&a, "manuscript/b.md", false);
        let to_a = push(&b, "manuscript/a.md", false);
        let (ordered, waiting) = order(
            vec![to_a.clone(), to_b.clone()],
            &state,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(waiting.is_empty());
        assert_eq!(ordered[0].key, a.clone().min(b.clone()));
        let blocked = BTreeMap::from([(a.clone(), Hold::Frozen)]);
        let (ordered, waiting) = order(vec![to_a, to_b], &state, &blocked, &BTreeSet::new());
        assert!(ordered.is_empty());
        assert_eq!(waiting.len(), 2);
    }

    fn three_state() -> SyncState {
        SyncState {
            device: device(),
            lamport: 0,
            lease: 64,
            cursor: None,
            entries: BTreeMap::from([
                (key(&"a".repeat(26)), entry("manuscript/a.md")),
                (
                    key(&format!("{}e", "a".repeat(25))),
                    entry("manuscript/b.md"),
                ),
                (
                    key(&format!("{}a", "b".repeat(25))),
                    entry("manuscript/c.md"),
                ),
            ]),
            pending: BTreeMap::new(),
            applying: BTreeMap::new(),
            strays: BTreeMap::new(),
            parked: BTreeMap::new(),
            pause: None,
            bulk_keep: BTreeSet::new(),
            opaque_hold: BTreeSet::new(),
            first_sync: None,
            first_sync_cleanup: Default::default(),
            remote_missing: Default::default(),
            adopted_reports: BTreeMap::new(),
            eol_forms: BTreeMap::new(),
            activity: Default::default(),
            history: Default::default(),
            provisional: false,
        }
    }

    #[test]
    fn a_chain_behind_a_held_key_waits_whole() {
        let state = three_state();
        let a = key(&"a".repeat(26));
        let b = key(&format!("{}e", "a".repeat(25)));
        let c = key(&format!("{}a", "b".repeat(25)));
        let to_b = push(&a, "manuscript/b.md", false);
        let to_c = push(&b, "manuscript/c.md", false);
        let blocked = BTreeMap::from([(c, Hold::Frozen)]);
        let (ordered, waiting) = order(vec![to_b, to_c], &state, &blocked, &BTreeSet::new());
        assert!(ordered.is_empty(), "no claim is sent onto a live fold");
        assert_eq!(waiting.len(), 2, "the whole chain waits");
    }

    #[test]
    fn an_unblocked_three_cycle_goes_in_key_order() {
        let state = three_state();
        let a = key(&"a".repeat(26));
        let b = key(&format!("{}e", "a".repeat(25)));
        let c = key(&format!("{}a", "b".repeat(25)));
        let to_b = push(&a, "manuscript/b.md", false);
        let to_c = push(&b, "manuscript/c.md", false);
        let to_a = push(&c, "manuscript/a.md", false);
        let (ordered, waiting) = order(
            vec![to_a, to_b, to_c],
            &state,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(waiting.is_empty(), "an unblocked cycle is sent");
        assert_eq!(ordered.len(), 3, "every member is sent");
        let keys: Vec<Key> = ordered.iter().map(|p| p.key.clone()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted, "a cycle goes in key order");
    }

    #[test]
    fn a_blocked_member_holds_its_whole_three_cycle() {
        let state = three_state();
        let c = key(&format!("{}a", "b".repeat(25)));
        let a = key(&"a".repeat(26));
        let b = key(&format!("{}e", "a".repeat(25)));
        let to_b = push(&a, "manuscript/b.md", false);
        let to_c = push(&b, "manuscript/c.md", false);
        let to_a = push(&c, "manuscript/a.md", false);
        let blocked = BTreeMap::from([(c, Hold::Frozen)]);
        let (ordered, waiting) = order(vec![to_b, to_c, to_a], &state, &blocked, &BTreeSet::new());
        assert!(ordered.is_empty(), "no member is sent");
        assert_eq!(waiting.len(), 3, "the whole cycle waits");
    }

    #[test]
    fn an_entryless_tomb_goes_before_the_claim_at_its_fold() {
        let mut state = state();
        state.entries.clear();
        let tomb_key = key(&format!("{}a", "b".repeat(25)));
        let claim_key = key(&"a".repeat(26));
        assert!(tomb_key > claim_key, "the tomb sorts after the claim");
        let tomb = push(&tomb_key, "manuscript/a.md", true);
        let claim = push(&claim_key, "manuscript/a.md", false);
        let (ordered, waiting) = order(
            vec![claim, tomb.clone()],
            &state,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(waiting.is_empty(), "nothing waits");
        assert_eq!(ordered.len(), 2, "both go");
        assert_eq!(ordered[0].key, tomb.key, "the tomb goes first");
    }
}
