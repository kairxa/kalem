use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::crypto::unicode::{fold_path, pinned_nfc};
use crate::model::Key;

#[must_use]
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[must_use]
pub fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..i],
        None => "",
    }
}

#[must_use]
pub fn is_folder_file(path: &str) -> bool {
    file_name(path) == "_folder.yaml"
}

#[must_use]
pub fn never_sync(path: &str) -> bool {
    if path.split('/').any(|segment| segment == ".git") {
        return true;
    }
    let mut segments = path.split('/');
    if segments.next() == Some(".kalem")
        && let Some(second) = segments.next()
        && matches!(
            second,
            "local" | "cache" | "conflicts" | "recovery" | "kept"
        )
    {
        return true;
    }
    let name = file_name(path);
    if name.ends_with(".kalem-tmp") || name.ends_with(".kra-autosave.kra") || name.ends_with('~') {
        return true;
    }
    name.contains(".sync-conflict-") || name.contains("conflicted copy")
}

fn is_reserved_stem(stem: &str) -> bool {
    matches!(
        stem.to_ascii_lowercase().as_str(),
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}

#[must_use]
pub fn path_ok(path: &str) -> bool {
    portable_path(path) && !never_sync(path)
}

pub(crate) fn portable_path(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    if pinned_nfc(path) != path {
        return false;
    }
    if path.starts_with('/') {
        return false;
    }
    if path.contains('\\') {
        return false;
    }
    if path.chars().any(|c| c.is_control()) {
        return false;
    }
    if path.contains(['<', '>', ':', '"', '|', '?', '*']) {
        return false;
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
        if segment.ends_with('.') || segment.ends_with(' ') {
            return false;
        }
        let stem = segment.split('.').next().unwrap_or(segment);
        if is_reserved_stem(stem) {
            return false;
        }
    }
    true
}

#[must_use]
pub fn fold_groups(paths: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in paths {
        groups
            .entry(fold_path(path))
            .or_default()
            .push(path.clone());
    }
    for group in groups.values_mut() {
        group.sort();
    }
    groups
}

#[must_use]
pub fn group_winner<'a>(group: &'a [String], entry_path: Option<&'a str>) -> Option<&'a str> {
    if let Some(held) = entry_path
        && group.iter().any(|path| path == held)
    {
        return Some(held);
    }
    group.iter().min().map(String::as_str)
}

pub struct DirVote<'a> {
    pub key: &'a Key,
    pub dir: &'a str,
    pub has_ident: bool,
    pub is_folder_file: bool,
}

#[must_use]
pub fn folder_spelling<'a>(votes: &[DirVote<'a>]) -> Option<&'a str> {
    votes
        .iter()
        .filter(|vote| vote.is_folder_file && vote.has_ident)
        .min_by_key(|vote| vote.key)
        .map(|vote| vote.dir)
        .or_else(|| {
            votes
                .iter()
                .filter(|vote| vote.has_ident)
                .min_by_key(|vote| vote.key)
                .map(|vote| vote.dir)
        })
        .or_else(|| {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for vote in votes {
                *counts.entry(vote.dir).or_default() += 1;
            }
            counts
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
                .map(|(dir, _)| dir)
        })
}

fn stem_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

pub(crate) fn is_numbered_sibling(candidate: &str, wanted: &str) -> bool {
    let candidate = fold_path(candidate);
    let wanted = fold_path(wanted);
    if parent_dir(&candidate) != parent_dir(&wanted) {
        return false;
    }
    let (stem, ext) = stem_ext(file_name(&wanted));
    file_name(&candidate)
        .strip_prefix(stem)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_suffix(ext))
        .is_some_and(|n| {
            n.as_bytes()
                .first()
                .is_some_and(|b| matches!(b, b'1'..=b'9'))
                && n.bytes().all(|b| b.is_ascii_digit())
                && n.parse::<u32>().is_ok_and(|n| n >= 2)
        })
}

#[must_use]
pub fn free_name(path: &str, taken: &BTreeSet<String>) -> String {
    let dir = parent_dir(path);
    let (stem, ext) = stem_ext(file_name(path));
    for n in 2u32.. {
        let candidate = if dir.is_empty() {
            format!("{stem}-{n}{ext}")
        } else {
            format!("{dir}/{stem}-{n}{ext}")
        };
        if !taken.contains(&fold_path(&candidate)) {
            return candidate;
        }
    }
    unreachable!("an unbounded range always finds a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_helpers() {
        assert_eq!(file_name("a/b.md"), "b.md");
        assert_eq!(file_name("b.md"), "b.md");
        assert_eq!(parent_dir("a/b.md"), "a");
        assert_eq!(parent_dir("b.md"), "");
        assert!(is_folder_file("ch1/_folder.yaml"));
        assert!(!is_folder_file("ch1/_folder-2.yaml"));
    }

    #[test]
    fn never_sync_matches_the_contract_table() {
        for path in [
            ".git/config",
            "research/.git/config",
            ".kalem/local/x",
            ".kalem/cache/x",
            ".kalem/conflicts/x.md",
            ".kalem/recovery/x",
            ".kalem/kept/stash/aaa",
            ".kalem/kept/12/manuscript/a.md",
            "draft.kalem-tmp",
            "art.kra-autosave.kra",
            "notes.md~",
            "a.sync-conflict-20260101-010101.md",
            "x (Kai's conflicted copy 2026-10-22).md",
        ] {
            assert!(never_sync(path), "{path}");
        }
        for path in [
            ".kalem/ai/x",
            ".kalem/stats/x.csv",
            ".kalem/revisions/x",
            "trash/a.md",
            "manuscript/a.md",
            ".kalem/other/x",
            "a.gitkeep",
            "rooftop-DESKTOP-AB12CD3.md",
            "x (Kai's CONFLICTED COPY 2026).md",
        ] {
            assert!(!never_sync(path), "{path}");
        }
    }

    #[test]
    fn portable_names_pass() {
        for path in [
            "manuscript/scene.md",
            "Ch 1/Scene 2.md",
            "caf\u{e9}.md",
            "dotted.name.tar.gz",
            ".hidden",
            "com10.md",
            "console.md",
            "nul_.md",
        ] {
            assert!(path_ok(path), "{path:?}");
        }
    }

    #[test]
    fn unportable_names_fail() {
        for path in [
            "/a.md",
            "a\\b.md",
            "a.md\0",
            "a\nb.md",
            "a\x7fb.md",
            "C:/a.md",
            "c:a.md",
            "a:b.md",
            "a/b:c.md",
        ] {
            assert!(!path_ok(path), "{path:?}");
        }
        for path in [
            "a<b.md",
            "a>b.md",
            "a\"b.md",
            "a|b.md",
            "notes/why?.md",
            "a*.md",
        ] {
            assert!(!path_ok(path), "{path:?}");
        }
        for path in ["", ".", "..", "a//b.md", "a/./b.md", "a/../b.md", "a/"] {
            assert!(!path_ok(path), "{path:?}");
        }
        for path in ["con", "CON.md", "nul.txt", "com1", "LPT9.yaml", "a/Aux.md"] {
            assert!(!path_ok(path), "{path:?}");
        }
        for path in ["a.", "a ", "a./b.md", "a /b.md", "a/b. "] {
            assert!(!path_ok(path), "{path:?}");
        }
        assert!(!path_ok(".git/x"));
        assert!(!path_ok("e\u{301}.md"));
    }

    #[test]
    fn fold_groups_and_winners() {
        let paths = ["b.md".to_owned(), "B.MD".to_owned(), "a.md".to_owned()];
        let groups = fold_groups(&paths);
        assert_eq!(groups.len(), 2);
        let twins = &groups[&fold_path("b.md")];
        assert_eq!(twins, &["B.MD".to_owned(), "b.md".to_owned()]);
        assert_eq!(group_winner(twins, Some("b.md")), Some("b.md"));
        assert_eq!(group_winner(twins, Some("elsewhere.md")), Some("B.MD"));
        assert_eq!(group_winner(twins, None), Some("B.MD"));
        assert_eq!(group_winner(&[], Some("b.md")), None);
    }

    #[test]
    fn folder_spellings_follow_the_ranks() {
        let small = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        let big = Key::parse(&format!("f/{}", "b".repeat(25) + "a")).expect("a key");
        let votes = [
            DirVote {
                key: &small,
                dir: "ch1",
                has_ident: true,
                is_folder_file: false,
            },
            DirVote {
                key: &big,
                dir: "Ch1",
                has_ident: true,
                is_folder_file: true,
            },
        ];
        assert_eq!(folder_spelling(&votes), Some("Ch1"));
        let votes = [
            DirVote {
                key: &big,
                dir: "CH1",
                has_ident: true,
                is_folder_file: false,
            },
            DirVote {
                key: &small,
                dir: "ch1",
                has_ident: true,
                is_folder_file: false,
            },
        ];
        assert_eq!(folder_spelling(&votes), Some("ch1"));
        let votes = [
            DirVote {
                key: &small,
                dir: "Ch1",
                has_ident: false,
                is_folder_file: false,
            },
            DirVote {
                key: &big,
                dir: "CH1",
                has_ident: false,
                is_folder_file: false,
            },
            DirVote {
                key: &big,
                dir: "CH1",
                has_ident: false,
                is_folder_file: false,
            },
        ];
        assert_eq!(folder_spelling(&votes), Some("CH1"));
        let votes = [
            DirVote {
                key: &small,
                dir: "ch1",
                has_ident: false,
                is_folder_file: false,
            },
            DirVote {
                key: &big,
                dir: "CH1",
                has_ident: false,
                is_folder_file: false,
            },
        ];
        assert_eq!(folder_spelling(&votes), Some("CH1"));
        assert_eq!(folder_spelling(&[]), None);
    }

    #[test]
    fn free_names_skip_taken_folds() {
        let taken: BTreeSet<String> = [fold_path("d/Scene-2.md"), fold_path("D/SCENE-3.md")]
            .into_iter()
            .collect();
        assert_eq!(free_name("d/Scene.md", &taken), "d/Scene-4.md");
        assert!(free_name("d/Scene.md", &BTreeSet::new()).ends_with("-2.md"));
        assert_eq!(free_name("d/README", &BTreeSet::new()), "d/README-2");
        assert_eq!(free_name("a.md", &BTreeSet::new()), "a-2.md");
        assert_eq!(free_name(".hidden", &BTreeSet::new()), ".hidden-2");
        assert_eq!(free_name("a.tar.gz", &BTreeSet::new()), "a.tar-2.gz");
    }
}
