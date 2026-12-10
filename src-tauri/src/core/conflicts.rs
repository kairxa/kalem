use std::sync::OnceLock;

use regex::Regex;

use crate::core::model::{ConflictFileKind, ConflictSource};
use crate::core::project::ids;

pub fn by_name(name: &str) -> Option<(ConflictSource, String)> {
    syncthing(name)
        .map(|o| (ConflictSource::Syncthing, o))
        .or_else(|| dropbox(name).map(|o| (ConflictSource::Dropbox, o)))
}

pub fn syncthing(name: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(.+?)\.sync-conflict-[0-9]{8}-[0-9]{6}(?:-[A-Z0-9]{7})?(\.[^.]*)?$")
            .expect("valid pattern")
    });
    let c = re.captures(name)?;
    Some(format!("{}{}", &c[1], c.get(2).map_or("", |m| m.as_str())))
}

pub fn dropbox(name: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(.+?) \([^()]*conflicted copy[^()]*\)(?: \([0-9]+\))?(\.[^.]*)?$")
            .expect("valid pattern")
    });
    let c = re.captures(name)?;
    Some(format!("{}{}", &c[1], c.get(2).map_or("", |m| m.as_str())))
}

pub fn onedrive_candidates(name: &str) -> Vec<String> {
    let (base, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    base.match_indices('-')
        .filter(|&(i, _)| i > 0 && machine_name(&base[i + 1..]))
        .map(|(i, _)| format!("{}{ext}", &base[..i]))
        .collect()
}

fn machine_name(s: &str) -> bool {
    (1..=15).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        && s.as_bytes()[0] != b'-'
        && s.bytes().any(|b| b.is_ascii_uppercase())
}

pub fn needs_same_id(original_name: &str) -> bool {
    original_name.ends_with(".md")
        || original_name.ends_with(".ksketch.json")
        || original_name == "_folder.yaml"
        || original_name == "kalem.yaml"
}

pub fn ours(name: &str) -> Option<(String, u64)> {
    let rest = name.strip_suffix(".md")?;
    let rest = match rest.rsplit_once("-") {
        Some((r, n)) if r.ends_with(".theirs") && n.bytes().all(|b| b.is_ascii_digit()) => r,
        _ => rest,
    };
    let rest = rest.strip_suffix(".theirs")?;
    let (rest, secs) = rest.rsplit_once('.')?;
    let (stem, id) = rest.rsplit_once('.')?;
    if stem.is_empty() || !ids::is_valid(id) {
        return None;
    }
    Some((id.to_string(), secs.parse().ok()?))
}

pub fn file_kind(path: &str) -> ConflictFileKind {
    let name = path.rsplit('/').next().unwrap_or(path);
    match path {
        "kalem.yaml" => ConflictFileKind::Project,
        "collections.yaml" => ConflictFileKind::Collections,
        _ if path.starts_with(".kalem/") => ConflictFileKind::Other,
        _ if name == "_folder.yaml" => ConflictFileKind::Folder,
        _ if name.ends_with(".md") => ConflictFileKind::Doc,
        _ if crate::core::storyboard::roughs::is_valid_sketch_rel_path(path) => {
            ConflictFileKind::Sketch
        }
        _ => ConflictFileKind::Other,
    }
}

pub fn stored_name(original_name: &str, source: ConflictSource, secs: u64) -> (String, String) {
    let (stem, ext) = match original_name.rfind('.') {
        Some(i) if i > 0 => original_name.split_at(i),
        _ => (original_name, ""),
    };
    let source = match source {
        ConflictSource::Dropbox => "dropbox",
        ConflictSource::Syncthing => "syncthing",
        ConflictSource::Onedrive => "onedrive",
        ConflictSource::Kalem => "kalem",
        ConflictSource::KalemSync => "kalem-sync",
    };
    (format!("{stem}.{source}.{secs}.theirs"), ext.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            syncthing("a.sync-conflict-20261022-101500-ABCDEFG.md").as_deref(),
            Some("a.md")
        );
        assert_eq!(syncthing("a.sync-conflict-2026102-101500.md"), None);
        assert_eq!(
            dropbox("x (a) (Kai's conflicted copy 2026-10-22).md").as_deref(),
            Some("x (a).md")
        );
        assert_eq!(
            onedrive_candidates("rooftop-DESKTOP-AB12CD3.md"),
            ["rooftop.md", "rooftop-DESKTOP.md"]
        );
        assert!(onedrive_candidates("-ABC.md").is_empty());
        assert!(onedrive_candidates("a--B.md") == ["a-.md"]);
        assert_eq!(
            ours("rooftop.k7f3q2xd.1792630000.theirs-2.md"),
            Some(("k7f3q2xd".into(), 1792630000))
        );
        assert_eq!(ours("rooftop.md"), None);
        assert_eq!(
            stored_name("_folder.yaml", ConflictSource::Syncthing, 5),
            ("_folder.syncthing.5.theirs".into(), ".yaml".into())
        );
        assert_eq!(
            file_kind("manuscript/a/_folder.yaml"),
            ConflictFileKind::Folder
        );
    }

    #[test]
    fn kalem_sync_round_trip() {
        assert_eq!(
            stored_name("scene.md", ConflictSource::KalemSync, 7),
            ("scene.kalem-sync.7.theirs".into(), ".md".into())
        );
        let wire = serde_json::to_value(ConflictSource::KalemSync).unwrap();
        assert_eq!(wire, serde_json::json!("kalem-sync"));
        assert_eq!(
            serde_json::from_value::<ConflictSource>(wire).unwrap(),
            ConflictSource::KalemSync
        );
    }
}
