use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::unicode::fold_path;
use crate::model::{Ident, Key, Millis};
use crate::paths::{DirVote, file_name, folder_spelling, free_name, is_folder_file, parent_dir};

use super::types::{LayoutObject, PlaceKind, Placed};

pub const GRACE_MILLIS: u64 = 60_000;

#[must_use]
pub fn settled(t0: Millis, now: Millis) -> bool {
    now.as_u64() >= t0.as_u64().saturating_add(GRACE_MILLIS)
}

#[must_use]
pub fn file_collision(fold: &str) -> String {
    format!("f:{fold}")
}

#[must_use]
pub fn dir_collision(fold: &str) -> String {
    format!("d:{fold}")
}

fn split_dir(dir: &str, taken: &BTreeSet<String>) -> String {
    if fold_path(dir) != "trash" {
        return free_name(dir, taken);
    }
    let mut n = 2;
    loop {
        let cand = format!("trash/trash-{n}");
        if !taken.contains(&fold_path(&cand)) {
            return cand;
        }
        n += 1;
    }
}

fn dir_segments(path: &str) -> Vec<&str> {
    let parent = parent_dir(path);
    if parent.is_empty() {
        Vec::new()
    } else {
        parent.split('/').collect()
    }
}

pub(crate) fn respell(path: &str, spellings: &BTreeMap<String, String>) -> String {
    let segments = dir_segments(path);
    if segments.is_empty() {
        return path.to_owned();
    }
    let mut out: Vec<String> = Vec::with_capacity(segments.len() + 1);
    let mut prefix = String::new();
    for segment in segments {
        if prefix.is_empty() {
            prefix.push_str(&fold_path(segment));
        } else {
            prefix.push('/');
            prefix.push_str(&fold_path(segment));
        }
        if let Some(spelling) = spellings.get(&prefix) {
            out.push(spelling.clone());
        } else {
            out.push(segment.to_owned());
        }
    }
    out.push(file_name(path).to_owned());
    out.join("/")
}

#[must_use]
pub fn dir_prefix_folds(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut prefix = String::new();
    for segment in dir_segments(path) {
        if prefix.is_empty() {
            prefix.push_str(&fold_path(segment));
        } else {
            prefix.push('/');
            prefix.push_str(&fold_path(segment));
        }
        out.push(prefix.clone());
    }
    out
}

pub(crate) fn settle_spellings(objects: &BTreeMap<Key, LayoutObject>) -> BTreeMap<String, String> {
    let mut votes: BTreeMap<String, Vec<DirVote<'_>>> = BTreeMap::new();
    for (key, object) in objects {
        let segments = dir_segments(&object.path);
        let mut prefix = String::new();
        for segment in segments {
            if prefix.is_empty() {
                prefix.push_str(&fold_path(segment));
            } else {
                prefix.push('/');
                prefix.push_str(&fold_path(segment));
            }
            votes.entry(prefix.clone()).or_default().push(DirVote {
                key,
                dir: segment,
                has_ident: object.ident.is_some(),
                is_folder_file: is_folder_file(&object.path),
            });
        }
    }
    let mut out = BTreeMap::new();
    for (fold, list) in &votes {
        if let Some(spelling) = folder_spelling(list) {
            out.insert(fold.clone(), spelling.to_owned());
        }
    }
    out
}

fn under_trash(path: &str) -> bool {
    path == "trash" || path.starts_with("trash/")
}

#[must_use]
pub fn folder_children(content: &[u8]) -> Vec<Ident> {
    let text = String::from_utf8_lossy(content);
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let stripped = lines[index].split(" #").next().unwrap_or("").trim();
        let (key, rest) = match stripped.split_once(':') {
            Some((key, rest)) => (key.trim(), rest.trim()),
            None => {
                index += 1;
                continue;
            }
        };
        let is_order = key == "order" || key == "\"order\"" || key == "'order'";
        if !is_order {
            index += 1;
            continue;
        }
        if rest.starts_with('[') {
            let mut flow = rest.to_owned();
            while !flow.contains(']') && index + 1 < lines.len() {
                index += 1;
                flow.push(' ');
                flow.push_str(lines[index].split(" #").next().unwrap_or("").trim());
            }
            for item in flow.split(['[', ']', ',']) {
                let item = item.trim().trim_matches('"').trim_matches('\'').trim();
                if let Some(ident) = Ident::parse(item) {
                    out.push(ident);
                }
            }
            return out;
        }
        if !rest.is_empty() {
            return out;
        }
        let base = lines[index].len() - lines[index].trim_start().len();
        index += 1;
        while index < lines.len() {
            let line = lines[index];
            if line.trim().is_empty() {
                index += 1;
                continue;
            }
            let indent = line.len() - line.trim_start().len();
            if indent <= base {
                break;
            }
            let item = line.split(" #").next().unwrap_or("").trim();
            let Some(item) = item.strip_prefix('-') else {
                break;
            };
            let item = item.trim().trim_matches('"').trim_matches('\'').trim();
            if let Some(ident) = Ident::parse(item) {
                out.push(ident);
            }
            index += 1;
        }
        return out;
    }
    out
}

#[must_use]
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 187 lines and complexity 27"
)]
pub fn layout(objects: &BTreeMap<Key, LayoutObject>) -> BTreeMap<Key, Placed> {
    let spellings = settle_spellings(objects);
    let mut respelled: BTreeMap<Key, String> = BTreeMap::new();
    for (key, object) in objects {
        respelled.insert(key.clone(), respell(&object.path, &spellings));
    }
    let mut initial: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, path) in &respelled {
        initial
            .entry(fold_path(path))
            .or_default()
            .push(key.clone());
    }
    for group in initial.values_mut() {
        group.sort();
    }
    let mut taken: BTreeSet<String> = initial.keys().cloned().collect();
    let mut dir_folds: BTreeSet<String> = BTreeSet::new();
    for path in respelled.values() {
        let mut prefix = String::new();
        for segment in dir_segments(path) {
            if prefix.is_empty() {
                prefix.push_str(&fold_path(segment));
            } else {
                prefix.push('/');
                prefix.push_str(&fold_path(segment));
            }
            taken.insert(prefix.clone());
            dir_folds.insert(prefix.clone());
        }
    }
    let mut split: BTreeMap<Key, String> = BTreeMap::new();
    for group in initial.values() {
        if group.len() < 2 {
            continue;
        }
        let winner = group
            .iter()
            .find(|key| objects[*key].ident.is_none())
            .unwrap_or(&group[0])
            .clone();
        let mut losers: Vec<Key> = group.iter().filter(|k| **k != winner).cloned().collect();
        losers.sort();
        for loser in losers {
            if split.contains_key(&loser) {
                continue;
            }
            let path = &respelled[&loser];
            if !is_folder_file(path) || !under_trash(path) {
                continue;
            }
            let dir = parent_dir(path).to_owned();
            let placed_dir = split_dir(&dir, &taken);
            taken.insert(fold_path(&placed_dir));
            let placed = format!("{placed_dir}/_folder.yaml");
            taken.insert(fold_path(&placed));
            split.insert(loser.clone(), placed);
            let mut stack: Vec<(Key, String, String)> = vec![(loser.clone(), dir, placed_dir)];
            let mut seen: BTreeSet<Key> = BTreeSet::from([loser.clone()]);
            while let Some((folder, old_dir, new_dir)) = stack.pop() {
                let prefix = format!("{old_dir}/");
                for child in objects[&folder].children.clone() {
                    let found = objects
                        .iter()
                        .find(|(key, object)| {
                            !split.contains_key(*key)
                                && object.ident.as_ref() == Some(&child)
                                && respelled[*key].starts_with(&prefix)
                        })
                        .map(|(key, _)| key.clone());
                    let Some(child_key) = found else {
                        continue;
                    };
                    let rest = respelled[&child_key][prefix.len()..].to_owned();
                    let mut placed_child = format!("{new_dir}/{rest}");
                    if taken.contains(&fold_path(&placed_child)) {
                        placed_child = free_name(&placed_child, &taken);
                    }
                    taken.insert(fold_path(&placed_child));
                    if is_folder_file(&respelled[&child_key])
                        && !objects[&child_key].children.is_empty()
                        && seen.insert(child_key.clone())
                    {
                        let child_old = parent_dir(&respelled[&child_key]).to_owned();
                        let child_new = parent_dir(&placed_child).to_owned();
                        stack.push((child_key.clone(), child_old, child_new));
                    }
                    split.insert(child_key, placed_child);
                }
            }
        }
    }
    let mut final_paths = respelled;
    for (key, path) in &split {
        final_paths.insert(key.clone(), path.clone());
    }
    let mut groups: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (key, path) in &final_paths {
        groups.entry(fold_path(path)).or_default().push(key.clone());
    }
    for group in groups.values_mut() {
        group.sort();
    }
    let mut taken: BTreeSet<String> = groups.keys().cloned().collect();
    let mut out: BTreeMap<Key, Placed> = BTreeMap::new();
    for group in groups.values() {
        let mut rest: Vec<Key> = Vec::new();
        for key in group {
            if let Some(path) = split.get(key) {
                out.insert(
                    key.clone(),
                    Placed {
                        path: path.clone(),
                        kind: PlaceKind::Split,
                    },
                );
            } else {
                rest.push(key.clone());
            }
        }
        if rest.is_empty() {
            continue;
        }
        if rest.len() == 1 {
            let key = &rest[0];
            out.insert(
                key.clone(),
                Placed {
                    path: final_paths[key].clone(),
                    kind: PlaceKind::Keep,
                },
            );
            continue;
        }
        let winner = rest
            .iter()
            .find(|key| objects[*key].ident.is_none())
            .unwrap_or(&rest[0])
            .clone();
        out.insert(
            winner.clone(),
            Placed {
                path: final_paths[&winner].clone(),
                kind: PlaceKind::Keep,
            },
        );
        let mut losers: Vec<Key> = rest.into_iter().filter(|k| *k != winner).collect();
        losers.sort();
        for loser in losers {
            let path = &final_paths[&loser];
            if is_folder_file(path) && !under_trash(path) {
                out.insert(
                    loser,
                    Placed {
                        path: path.clone(),
                        kind: PlaceKind::Merge,
                    },
                );
                continue;
            }
            if is_folder_file(path) && under_trash(path) {
                let both: BTreeSet<String> = taken.union(&dir_folds).cloned().collect();
                let dir = parent_dir(path);
                let placed_dir = split_dir(dir, &both);
                taken.insert(fold_path(&placed_dir));
                let placed = format!("{placed_dir}/_folder.yaml");
                taken.insert(fold_path(&placed));
                out.insert(
                    loser,
                    Placed {
                        path: placed,
                        kind: PlaceKind::Split,
                    },
                );
                continue;
            }
            let placed = free_name(path, &taken);
            taken.insert(fold_path(&placed));
            out.insert(
                loser,
                Placed {
                    path: placed,
                    kind: PlaceKind::Move,
                },
            );
        }
    }
    out
}

#[must_use]
pub fn collisions(objects: &BTreeMap<Key, LayoutObject>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut folds: BTreeMap<String, usize> = BTreeMap::new();
    for object in objects.values() {
        *folds.entry(fold_path(&object.path)).or_default() += 1;
    }
    for (fold, count) in folds {
        if count >= 2 {
            out.insert(file_collision(&fold));
        }
    }
    let mut dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for object in objects.values() {
        let segments = dir_segments(&object.path);
        let mut prefix = String::new();
        let mut spelled = String::new();
        for segment in segments {
            if prefix.is_empty() {
                prefix.push_str(&fold_path(segment));
                spelled.push_str(segment);
            } else {
                prefix.push('/');
                prefix.push_str(&fold_path(segment));
                spelled.push('/');
                spelled.push_str(segment);
            }
            dirs.entry(prefix.clone())
                .or_default()
                .insert(spelled.clone());
        }
    }
    for (fold, spellings) in dirs {
        if spellings.len() >= 2 {
            out.insert(dir_collision(&fold));
        }
    }
    out
}

#[must_use]
pub fn send_path(
    path: &str,
    objects: &BTreeMap<Key, LayoutObject>,
    case_insensitive: bool,
) -> String {
    if !case_insensitive {
        return path.to_owned();
    }
    let spellings = settle_spellings(objects);
    respell(path, &spellings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Ident;

    fn key(id: &str) -> Key {
        Key::parse(&format!("f/{id}")).expect("a test key")
    }

    fn small() -> Key {
        key(&"a".repeat(26))
    }

    fn big() -> Key {
        key(&format!("{}e", "a".repeat(25)))
    }

    fn ident(text: &str) -> Option<Ident> {
        Ident::parse(text)
    }

    fn object(path: &str, id: Option<&str>) -> LayoutObject {
        LayoutObject {
            path: path.to_owned(),
            ident: id.and_then(Ident::parse),
            children: Vec::new(),
        }
    }

    #[test]
    fn an_oid_object_keeps_the_name() {
        let oid = small();
        let iid = big();
        let objects = BTreeMap::from([
            (oid.clone(), object("manuscript/Scene.md", None)),
            (iid.clone(), object("manuscript/scene.md", Some("x1"))),
        ]);
        let placed = layout(&objects);
        assert_eq!(placed[&oid].path, "manuscript/Scene.md");
        assert_eq!(placed[&oid].kind, PlaceKind::Keep);
        assert_eq!(placed[&iid].kind, PlaceKind::Move);
        assert_ne!(
            fold_path(&placed[&iid].path),
            fold_path("manuscript/Scene.md")
        );
    }

    #[test]
    fn the_smallest_key_keeps_the_name() {
        let first = small();
        let second = big();
        let objects = BTreeMap::from([
            (second.clone(), object("manuscript/B.md", Some("b2"))),
            (first.clone(), object("manuscript/b.md", Some("a1"))),
        ]);
        let placed = layout(&objects);
        assert_eq!(placed[&first].kind, PlaceKind::Keep);
        assert_eq!(placed[&second].kind, PlaceKind::Move);
    }

    #[test]
    fn free_names_skip_taken_folds() {
        let first = small();
        let second = big();
        let third = key(&format!("{}i", "a".repeat(25)));
        let objects = BTreeMap::from([
            (first.clone(), object("d/Scene.md", Some("a1"))),
            (second.clone(), object("d/scene.md", Some("b2"))),
            (third.clone(), object("d/SCENE.md", Some("c3"))),
        ]);
        let placed = layout(&objects);
        assert_eq!(placed[&first].kind, PlaceKind::Keep);
        let folds: BTreeSet<String> = placed.values().map(|p| fold_path(&p.path)).collect();
        assert_eq!(folds.len(), 3, "three distinct folds");
        assert!(folds.contains(&fold_path("d/Scene.md")));
    }

    #[test]
    fn a_folder_file_loser_is_marked_for_a_merge() {
        let first = small();
        let second = big();
        let objects = BTreeMap::from([
            (first.clone(), object("ch1/_folder.yaml", Some("f1"))),
            (second.clone(), object("CH1/_folder.yaml", Some("f2"))),
        ]);
        let placed = layout(&objects);
        let kinds: BTreeSet<PlaceKind> = placed.values().map(|p| p.kind).collect();
        assert!(kinds.contains(&PlaceKind::Keep));
        assert!(kinds.contains(&PlaceKind::Merge));
    }

    #[test]
    fn a_trashed_folder_loser_moves_as_a_directory() {
        let first = small();
        let second = big();
        let objects = BTreeMap::from([
            (first.clone(), object("trash/name/_folder.yaml", Some("f1"))),
            (
                second.clone(),
                object("trash/NAME/_folder.yaml", Some("f2")),
            ),
        ]);
        let placed = layout(&objects);
        assert_eq!(placed[&first].kind, PlaceKind::Keep);
        assert_eq!(placed[&second].kind, PlaceKind::Split);
        assert!(placed[&second].path.starts_with("trash/name-"));
        assert!(placed[&second].path.ends_with("/_folder.yaml"));
    }

    #[test]
    fn a_trash_root_split_stays_inside_trash() {
        let first = small();
        let second = big();
        let objects = BTreeMap::from([
            (first.clone(), object("trash/_folder.yaml", Some("f1"))),
            (second.clone(), object("trash/_folder.yaml", Some("f2"))),
        ]);
        let placed = layout(&objects);
        assert_eq!(placed[&first].kind, PlaceKind::Keep);
        assert_eq!(placed[&second].kind, PlaceKind::Split);
        assert_eq!(placed[&second].path, "trash/trash-2/_folder.yaml");
    }

    #[test]
    fn the_order_scan_lists_idents_and_nothing_else() {
        let block = b"id: losefold\norder:\n  - k1scene1\n  - k2scene2\n";
        let children = folder_children(block);
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].as_str(), "k1scene1");
        let flow = b"id: f\norder: [k1scene1, \"k2scene2\"] # kept\n";
        assert_eq!(folder_children(flow).len(), 2);
        assert!(folder_children(b"id: f\n").is_empty());
        assert!(folder_children(b"id: f\norder: k1scene1\n").is_empty());
        assert!(folder_children(b"id: f\norder:\n  - not an ident!\n").is_empty());
    }

    #[test]
    fn a_split_moves_each_listed_descendant_with_its_folder() {
        let kid = Ident::parse("k1scene1").expect("an id");
        let mut loser = object("trash/NAME/_folder.yaml", Some("b1folder"));
        loser.children = vec![kid];
        let objects = BTreeMap::from([
            (small(), object("trash/name/_folder.yaml", Some("a1folder"))),
            (big(), loser),
            (
                key(&format!("{}i", "a".repeat(25))),
                object("trash/NAME/kid.md", Some("k1scene1")),
            ),
        ]);
        let placed = layout(&objects);
        let splits: Vec<&str> = placed
            .values()
            .filter(|p| p.kind == PlaceKind::Split)
            .map(|p| p.path.as_str())
            .collect();
        assert_eq!(splits.len(), 2, "the yaml and its listed child split");
        assert!(splits.iter().all(|p| p.starts_with("trash/name-2/")));
    }

    #[test]
    fn folder_spellings_follow_the_ranks() {
        let objects = BTreeMap::from([
            (small(), object("ch1/a.md", Some("a1"))),
            (big(), object("CH1/_folder.yaml", Some("f1"))),
        ]);
        let placed = layout(&objects);
        assert!(
            placed[&small()].path.starts_with("CH1/"),
            "rank 1: {:?}",
            placed[&small()].path
        );
        let objects = BTreeMap::from([
            (big(), object("CH1/a.md", Some("b1"))),
            (small(), object("ch1/b.md", Some("a1"))),
        ]);
        let placed = layout(&objects);
        assert!(placed[&big()].path.starts_with("ch1/"), "rank 2");
        let third = key(&format!("{}i", "a".repeat(25)));
        let objects = BTreeMap::from([
            (small(), object("Ch1/a.txt", None)),
            (big(), object("CH1/b.txt", None)),
            (third.clone(), object("CH1/c.txt", None)),
        ]);
        let placed = layout(&objects);
        assert!(placed[&small()].path.starts_with("CH1/"), "rank 3");
    }

    #[test]
    fn equal_views_give_equal_layouts() {
        let objects = BTreeMap::from([
            (small(), object("manuscript/B.md", Some("a1"))),
            (big(), object("manuscript/b.md", Some("b2"))),
        ]);
        let first = layout(&objects);
        let second = layout(&objects);
        assert_eq!(first, second);
    }

    #[test]
    fn collisions_name_folds_and_directories() {
        let objects = BTreeMap::from([
            (small(), object("manuscript/Scene.md", Some("a1"))),
            (big(), object("manuscript/scene.md", Some("b2"))),
        ]);
        let found = collisions(&objects);
        assert!(found.contains(&file_collision(&fold_path("manuscript/Scene.md"))));
        let objects = BTreeMap::from([
            (small(), object("Ch1/a.md", Some("a1"))),
            (big(), object("CH1/b.md", Some("b2"))),
        ]);
        let found = collisions(&objects);
        assert!(found.iter().any(|id| id.starts_with("d:")));
    }

    #[test]
    fn the_grace_settles_after_sixty_seconds() {
        let t0 = Millis::from_u64(1_000);
        assert!(!settled(t0, Millis::from_u64(1_000 + 59_999)));
        assert!(settled(t0, Millis::from_u64(1_000 + 60_000)));
        assert!(ident("k7f3q2xd").is_some());
    }
}
