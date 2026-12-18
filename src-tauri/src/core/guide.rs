use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::core::fs::{ProjectFs, StdFs, io_err};
use crate::core::model::{NodeKind, WriteResult};
use crate::core::project::Project;
use crate::core::project::format::{KALEM_DIR, PROJECT_FILE};
use crate::core::{Error, Result};

const BASE_GUIDE_VERSION: u32 = 25;
pub const GUIDE_VERSION: u32 = BASE_GUIDE_VERSION + if cfg!(feature = "sync") { 14 } else { 0 };
const ANDROID_GUIDE_VERSION: u32 = 24;

fn guide_stamp(android: bool, version: u32, android_version: u32) -> String {
    let suffix = if cfg!(feature = "publish") && !android {
        "+publish"
    } else {
        ""
    };
    if android {
        format!("android-{}{suffix}\n", version + android_version)
    } else {
        format!("{version}{suffix}\n")
    }
}

fn stamp_is_current(raw: &str, android: bool, version: u32, android_version: u32) -> bool {
    let trimmed = raw.trim();
    let trimmed = if cfg!(feature = "publish") && !android {
        match trimmed.strip_suffix("+publish") {
            Some(rest) => rest,
            None => return false,
        }
    } else {
        trimmed
    };
    if android {
        trimmed
            .strip_prefix("android-")
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|v| v >= version + android_version)
    } else {
        trimmed.parse::<u32>().is_ok_and(|v| v >= version)
    }
}

const EN: &[(&str, &str)] = &[
    #[cfg(not(target_os = "android"))]
    (
        "01-start-here.md",
        include_str!("../../resources/guide/en/01-start-here.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "01-start-here.android.md",
        include_str!("../../resources/guide/en/01-start-here.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "02-chapters-and-scenes.md",
        include_str!("../../resources/guide/en/02-chapters-and-scenes.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "02-chapters-and-scenes.android.md",
        include_str!("../../resources/guide/en/02-chapters-and-scenes.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "03-bold-italic-headings.md",
        include_str!("../../resources/guide/en/03-bold-italic-headings.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "03-bold-italic-headings.android.md",
        include_str!("../../resources/guide/en/03-bold-italic-headings.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "04-book-as-cards.md",
        include_str!("../../resources/guide/en/04-book-as-cards.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "04-book-as-cards.android.md",
        include_str!("../../resources/guide/en/04-book-as-cards.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "05-codex.md",
        include_str!("../../resources/guide/en/05-codex.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "05-codex.android.md",
        include_str!("../../resources/guide/en/05-codex.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "06-comments-footnotes-suggestions.md",
        include_str!("../../resources/guide/en/06-comments-footnotes-suggestions.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "06-comments-footnotes-suggestions.android.md",
        include_str!("../../resources/guide/en/06-comments-footnotes-suggestions.android.md"),
    ),
    #[cfg(not(feature = "sync"))]
    (
        "07-history.md",
        include_str!("../../resources/guide/en/07-history.md"),
    ),
    #[cfg(feature = "sync")]
    (
        "07-history.sync.md",
        include_str!("../../resources/guide/en/07-history.sync.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "08-plotting.md",
        include_str!("../../resources/guide/en/08-plotting.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "08-plotting.android.md",
        include_str!("../../resources/guide/en/08-plotting.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "09-focus-and-targets.md",
        include_str!("../../resources/guide/en/09-focus-and-targets.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "09-focus-and-targets.android.md",
        include_str!("../../resources/guide/en/09-focus-and-targets.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "10-research.md",
        include_str!("../../resources/guide/en/10-research.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "10-research.android.md",
        include_str!("../../resources/guide/en/10-research.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "11-compile.md",
        include_str!("../../resources/guide/en/11-compile.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "11-compile.android.md",
        include_str!("../../resources/guide/en/11-compile.android.md"),
    ),
    #[cfg(all(not(feature = "sync"), not(target_os = "android")))]
    (
        "12-your-files.md",
        include_str!("../../resources/guide/en/12-your-files.md"),
    ),
    #[cfg(all(not(feature = "sync"), target_os = "android"))]
    (
        "12-your-files.android.md",
        include_str!("../../resources/guide/en/12-your-files.android.md"),
    ),
    #[cfg(all(feature = "sync", not(target_os = "android")))]
    (
        "12-your-files.sync.md",
        include_str!("../../resources/guide/en/12-your-files.sync.md"),
    ),
    #[cfg(all(feature = "sync", target_os = "android"))]
    (
        "12-your-files.sync.android.md",
        include_str!("../../resources/guide/en/12-your-files.sync.android.md"),
    ),
    #[cfg(feature = "sync")]
    (
        "13-sync.md",
        include_str!("../../resources/guide/en/13-sync.md"),
    ),
    (
        "14-timeline.md",
        include_str!("../../resources/guide/en/14-timeline.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "15-storyboard.md",
        include_str!("../../resources/guide/en/15-storyboard.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "15-storyboard.android.md",
        include_str!("../../resources/guide/en/15-storyboard.android.md"),
    ),
    #[cfg(all(feature = "publish", not(target_os = "android")))]
    (
        "16-publish.md",
        include_str!("../../resources/guide/en/16-publish.md"),
    ),
];

const ID: &[(&str, &str)] = &[
    #[cfg(not(target_os = "android"))]
    (
        "01-start-here.md",
        include_str!("../../resources/guide/id/01-start-here.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "01-start-here.android.md",
        include_str!("../../resources/guide/id/01-start-here.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "02-chapters-and-scenes.md",
        include_str!("../../resources/guide/id/02-chapters-and-scenes.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "02-chapters-and-scenes.android.md",
        include_str!("../../resources/guide/id/02-chapters-and-scenes.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "03-bold-italic-headings.md",
        include_str!("../../resources/guide/id/03-bold-italic-headings.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "03-bold-italic-headings.android.md",
        include_str!("../../resources/guide/id/03-bold-italic-headings.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "04-book-as-cards.md",
        include_str!("../../resources/guide/id/04-book-as-cards.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "04-book-as-cards.android.md",
        include_str!("../../resources/guide/id/04-book-as-cards.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "05-codex.md",
        include_str!("../../resources/guide/id/05-codex.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "05-codex.android.md",
        include_str!("../../resources/guide/id/05-codex.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "06-comments-footnotes-suggestions.md",
        include_str!("../../resources/guide/id/06-comments-footnotes-suggestions.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "06-comments-footnotes-suggestions.android.md",
        include_str!("../../resources/guide/id/06-comments-footnotes-suggestions.android.md"),
    ),
    #[cfg(not(feature = "sync"))]
    (
        "07-history.md",
        include_str!("../../resources/guide/id/07-history.md"),
    ),
    #[cfg(feature = "sync")]
    (
        "07-history.sync.md",
        include_str!("../../resources/guide/id/07-history.sync.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "08-plotting.md",
        include_str!("../../resources/guide/id/08-plotting.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "08-plotting.android.md",
        include_str!("../../resources/guide/id/08-plotting.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "09-focus-and-targets.md",
        include_str!("../../resources/guide/id/09-focus-and-targets.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "09-focus-and-targets.android.md",
        include_str!("../../resources/guide/id/09-focus-and-targets.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "10-research.md",
        include_str!("../../resources/guide/id/10-research.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "10-research.android.md",
        include_str!("../../resources/guide/id/10-research.android.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "11-compile.md",
        include_str!("../../resources/guide/id/11-compile.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "11-compile.android.md",
        include_str!("../../resources/guide/id/11-compile.android.md"),
    ),
    #[cfg(all(not(feature = "sync"), not(target_os = "android")))]
    (
        "12-your-files.md",
        include_str!("../../resources/guide/id/12-your-files.md"),
    ),
    #[cfg(all(not(feature = "sync"), target_os = "android"))]
    (
        "12-your-files.android.md",
        include_str!("../../resources/guide/id/12-your-files.android.md"),
    ),
    #[cfg(all(feature = "sync", not(target_os = "android")))]
    (
        "12-your-files.sync.md",
        include_str!("../../resources/guide/id/12-your-files.sync.md"),
    ),
    #[cfg(all(feature = "sync", target_os = "android"))]
    (
        "12-your-files.sync.android.md",
        include_str!("../../resources/guide/id/12-your-files.sync.android.md"),
    ),
    #[cfg(feature = "sync")]
    (
        "13-sync.md",
        include_str!("../../resources/guide/id/13-sync.md"),
    ),
    (
        "14-timeline.md",
        include_str!("../../resources/guide/id/14-timeline.md"),
    ),
    #[cfg(not(target_os = "android"))]
    (
        "15-storyboard.md",
        include_str!("../../resources/guide/id/15-storyboard.md"),
    ),
    #[cfg(target_os = "android")]
    (
        "15-storyboard.android.md",
        include_str!("../../resources/guide/id/15-storyboard.android.md"),
    ),
    #[cfg(all(feature = "publish", not(target_os = "android")))]
    (
        "16-publish.md",
        include_str!("../../resources/guide/id/16-publish.md"),
    ),
];

const CHAPTERS_EN: [&str; 4] = [
    "Writing",
    "Seeing your book",
    "Going back and planning",
    "Gathering and sharing",
];

const CHAPTERS_ID: [&str; 4] = [
    "Menulis",
    "Melihat bukumu",
    "Kembali dan merencanakan",
    "Mengumpulkan dan membagikan",
];

pub fn create_guide(root: &Path, lang: &str) -> Result<Project> {
    create_guide_with(Arc::new(StdFs), root, lang)
}

pub(crate) fn create_guide_with(
    fs: Arc<dyn ProjectFs>,
    root: &Path,
    lang: &str,
) -> Result<Project> {
    let (title, chapters, scenes) = if lang == "id" {
        ("Belajar Kalem", &CHAPTERS_ID, ID)
    } else {
        ("Learn Kalem", &CHAPTERS_EN, EN)
    };
    let mut project = Project::create_with(fs, root, title)?;
    let manuscript = project.snapshot()?.tree.manuscript.id.clone();
    for (n, chapter) in chapters.iter().enumerate() {
        let folder = project.node_create(&manuscript, NodeKind::Folder, chapter, None, None)?;
        let end = if n + 1 == chapters.len() {
            scenes.len()
        } else {
            (n + 1) * 3
        };
        for (_, text) in &scenes[n * 3..end] {
            let (scene_title, body) = split_scene(text);
            let scene = project.node_create(&folder.id, NodeKind::Doc, scene_title, None, None)?;
            let read = project.doc_read(&scene.id)?;
            write_scene(&mut project, root, &scene.id, body, &read.hash)?;
        }
    }
    Ok(project)
}

fn write_scene(
    project: &mut Project,
    root: &Path,
    id: &str,
    body: &str,
    base_hash: &str,
) -> Result<()> {
    for _ in 0..3 {
        match project.doc_write(id, body, base_hash)? {
            WriteResult::Written { .. } => return Ok(()),
            WriteResult::Busy => continue,
            WriteResult::Conflict { .. } => {
                return Err(Error::Conflict(format!(
                    "the guide scene changed while it was built: {id}"
                )));
            }
        }
    }
    Err(Error::Busy(root.to_path_buf()))
}

fn split_scene(text: &str) -> (&str, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let title = first.strip_prefix("# ").unwrap_or(first).trim_end();
    (title, rest.trim_start_matches(['\r', '\n']))
}

pub fn guide_folder(base: &Path, lang: &str) -> PathBuf {
    base.join("guide").join(lang)
}

pub fn guide_lang_at(base: &Path, path: &Path) -> Option<&'static str> {
    let find = |base: &Path, path: &Path| {
        ["en", "id"]
            .into_iter()
            .find(|lang| guide_folder(base, lang) == path)
    };
    find(base, path).or_else(|| {
        let base = std::fs::canonicalize(base).ok()?;
        let path = std::fs::canonicalize(path).ok()?;
        find(&base, &path)
    })
}

pub(crate) fn open_or_create(fs: &Arc<dyn ProjectFs>, base: &Path, lang: &str) -> Result<Project> {
    let dir = guide_folder(base, lang);
    if has_project(fs, &dir) {
        if guide_current(fs, &dir) {
            match Project::open_with(fs.clone(), &dir) {
                Ok(project) => return Ok(project),
                Err(Error::Format { .. } | Error::NotAProject(_)) => move_aside(fs, &dir, lang)?,
                Err(e) => return Err(e),
            }
        } else {
            move_aside(fs, &dir, lang)?;
        }
    } else if dir_exists(fs, &dir) && !is_empty_dir(fs, &dir) {
        move_aside(fs, &dir, lang)?;
    }
    build_fresh(fs, &dir, lang)
}

fn build_fresh(fs: &Arc<dyn ProjectFs>, dir: &Path, lang: &str) -> Result<Project> {
    let building = dir.with_file_name(format!("{lang}.building"));
    if dir_exists(fs, &building) && !is_empty_dir(fs, &building) {
        move_aside(fs, &building, &format!("{lang}.building"))?;
    }
    match create_guide_with(fs.clone(), &building, lang) {
        Err(Error::AlreadyExists(_)) => Project::open_with(fs.clone(), dir),
        Err(e) => Err(e),
        Ok(project) => {
            project.close()?;
            let stamp = stamp_path(&building);
            let stamp_body = guide_stamp(
                cfg!(target_os = "android"),
                GUIDE_VERSION,
                ANDROID_GUIDE_VERSION,
            );
            fs.write_synced(&stamp, stamp_body.as_bytes())
                .map_err(|e| io_err(&stamp, e))?;
            if dir_exists(fs, dir) {
                fs.remove_dir(dir).map_err(|e| io_err(dir, e))?;
            }
            fs.rename(&building, dir)?;
            Project::open_with(fs.clone(), dir)
        }
    }
}

pub(crate) fn is_empty_dir(fs: &Arc<dyn ProjectFs>, dir: &Path) -> bool {
    fs.list(dir).is_ok_and(|entries| entries.is_empty())
}

pub(crate) fn move_aside(fs: &Arc<dyn ProjectFs>, dir: &Path, stem: &str) -> Result<()> {
    let mut n = 1u32;
    loop {
        let aside = dir.with_file_name(format!("{stem}.old-{n}"));
        if !dir_exists(fs, &aside) {
            return fs.rename(dir, &aside);
        }
        n += 1;
    }
}

fn dir_exists(fs: &Arc<dyn ProjectFs>, dir: &Path) -> bool {
    matches!(fs.stat(dir), Ok(Some(_)))
}

fn has_project(fs: &Arc<dyn ProjectFs>, dir: &Path) -> bool {
    matches!(fs.stat(&dir.join(PROJECT_FILE)), Ok(Some(e)) if e.is_file)
}

fn stamp_path(dir: &Path) -> PathBuf {
    dir.join(KALEM_DIR).join("guide-version")
}

fn guide_current(fs: &Arc<dyn ProjectFs>, dir: &Path) -> bool {
    fs.read(&stamp_path(dir)).is_ok_and(|bytes| {
        String::from_utf8(bytes).is_ok_and(|s| {
            stamp_is_current(
                &s,
                cfg!(target_os = "android"),
                GUIDE_VERSION,
                ANDROID_GUIDE_VERSION,
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_scene_text_is_the_file_it_names() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/guide");
        for (lang, scenes) in [("en", EN), ("id", ID)] {
            for (name, text) in scenes {
                let file = std::fs::read_to_string(dir.join(lang).join(name)).unwrap();
                assert_eq!(*text, file, "{lang}/{name}");
            }
        }
    }

    #[test]
    #[cfg(not(any(feature = "sync", feature = "publish")))]
    fn the_default_guide_is_fourteen_base_scenes_at_base_stamp() {
        const { assert!(GUIDE_VERSION == BASE_GUIDE_VERSION) };
        for scenes in [EN, ID] {
            assert_eq!(scenes.len(), 14);
            assert_eq!(scenes[6].0, "07-history.md");
            assert_eq!(scenes[11].0, "12-your-files.md");
            assert_eq!(scenes[12].0, "14-timeline.md");
            assert_eq!(scenes[13].0, "15-storyboard.md");
            assert!(
                scenes
                    .iter()
                    .all(|(name, _)| !name.starts_with("13-") && !name.ends_with(".sync.md"))
            );
        }
    }

    #[test]
    #[cfg(all(feature = "sync", not(feature = "publish")))]
    fn the_sync_guide_uses_the_siblings_and_scene_13() {
        const { assert!(GUIDE_VERSION > BASE_GUIDE_VERSION) };
        for scenes in [EN, ID] {
            assert_eq!(scenes.len(), 15);
            assert_eq!(scenes[6].0, "07-history.sync.md");
            assert_eq!(scenes[11].0, "12-your-files.sync.md");
            assert_eq!(scenes[12].0, "13-sync.md");
            assert_eq!(scenes[13].0, "14-timeline.md");
            assert_eq!(scenes[14].0, "15-storyboard.md");
        }
    }

    #[test]
    #[cfg(feature = "publish")]
    fn the_publish_guide_adds_scene_16_and_feature_stamp() {
        let desktop_stamp = guide_stamp(false, GUIDE_VERSION, ANDROID_GUIDE_VERSION);
        assert_eq!(desktop_stamp, format!("{GUIDE_VERSION}+publish\n"));
        assert!(stamp_is_current(
            &desktop_stamp,
            false,
            GUIDE_VERSION,
            ANDROID_GUIDE_VERSION
        ));
        assert!(!stamp_is_current(
            &format!("{GUIDE_VERSION}\n"),
            false,
            GUIDE_VERSION,
            ANDROID_GUIDE_VERSION
        ));
        let android_stamp = guide_stamp(true, GUIDE_VERSION, ANDROID_GUIDE_VERSION);
        assert_eq!(
            android_stamp,
            format!("android-{}\n", GUIDE_VERSION + ANDROID_GUIDE_VERSION)
        );
        for scenes in [EN, ID] {
            let sync_offset = usize::from(cfg!(feature = "sync"));
            if cfg!(target_os = "android") {
                assert_eq!(scenes.len(), 14 + sync_offset);
                assert!(scenes.iter().all(|(name, _)| *name != "16-publish.md"));
            } else {
                assert_eq!(scenes.len(), 15 + sync_offset);
                assert_eq!(scenes.last().unwrap().0, "16-publish.md");
            }
        }
    }

    #[test]
    fn a_practised_copy_rebuilds_from_the_previous_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
        for (lang, scenes) in [("en", EN), ("id", ID)] {
            let root = guide_folder(tmp.path(), lang);
            let practice = "My practice.";
            let mut old = Project::create(&root, "Old guide").unwrap();
            let manuscript = old.binder_tree().unwrap().manuscript;
            let doc = old
                .node_create(&manuscript.id, NodeKind::Doc, "Practice", None, None)
                .unwrap();
            let hash = old.doc_read(&doc.id).unwrap().hash;
            write_scene(&mut old, &root, &doc.id, practice, &hash).unwrap();
            old.close().unwrap();
            let old_stamp: &[u8] = if cfg!(feature = "sync") {
                b"6\n"
            } else {
                b"3\n"
            };
            std::fs::write(stamp_path(&root), old_stamp).unwrap();

            let opened = open_or_create(&fs, tmp.path(), lang).unwrap();
            let tree = opened.binder_tree().unwrap();
            let backup = root.with_file_name(format!("{lang}.old-1"));
            let stamp = std::fs::read_to_string(stamp_path(&root)).unwrap();

            assert_eq!(
                stamp,
                guide_stamp(
                    cfg!(target_os = "android"),
                    GUIDE_VERSION,
                    ANDROID_GUIDE_VERSION
                )
            );
            assert_eq!(tree.manuscript.children.len(), 4);
            for (chapter, expected) in tree.manuscript.children.iter().zip([
                &scenes[..3],
                &scenes[3..6],
                &scenes[6..9],
                &scenes[9..],
            ]) {
                assert_eq!(chapter.children.len(), expected.len());
                for (node, (_, text)) in chapter.children.iter().zip(expected) {
                    let (title, body) = split_scene(text);
                    assert_eq!(node.title, title);
                    assert_eq!(opened.doc_read(&node.id).unwrap().body, body);
                }
            }
            let kept = Project::open_with(fs.clone(), &backup).unwrap();
            assert_eq!(kept.doc_read(&doc.id).unwrap().body, practice);
        }
    }

    #[test]
    fn android_guide_stamp_never_rebuilds_desktop_copies() {
        let suffix = if cfg!(feature = "publish") {
            "+publish"
        } else {
            ""
        };
        let desktop_stamp = guide_stamp(false, GUIDE_VERSION, ANDROID_GUIDE_VERSION);
        assert_eq!(desktop_stamp, format!("{GUIDE_VERSION}{suffix}\n"));
        assert!(stamp_is_current(&desktop_stamp, false, GUIDE_VERSION, 99));
        assert!(!stamp_is_current(&desktop_stamp, true, GUIDE_VERSION, 1));

        let android_stamp = guide_stamp(true, GUIDE_VERSION, ANDROID_GUIDE_VERSION);
        assert_eq!(
            android_stamp,
            format!("android-{}\n", GUIDE_VERSION + ANDROID_GUIDE_VERSION)
        );
        assert!(stamp_is_current(
            &android_stamp,
            true,
            GUIDE_VERSION,
            ANDROID_GUIDE_VERSION
        ));
        assert!(!stamp_is_current(
            &android_stamp,
            true,
            GUIDE_VERSION,
            ANDROID_GUIDE_VERSION + 1
        ));
        assert!(!stamp_is_current(
            &android_stamp,
            false,
            GUIDE_VERSION,
            ANDROID_GUIDE_VERSION
        ));
    }

    #[test]
    fn android_guide_variants_match_desktop_titles_in_both_languages() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/guide");
        let variants = [
            ("01-start-here.md", "01-start-here.android.md"),
            (
                "02-chapters-and-scenes.md",
                "02-chapters-and-scenes.android.md",
            ),
            (
                "03-bold-italic-headings.md",
                "03-bold-italic-headings.android.md",
            ),
            ("04-book-as-cards.md", "04-book-as-cards.android.md"),
            ("05-codex.md", "05-codex.android.md"),
            (
                "06-comments-footnotes-suggestions.md",
                "06-comments-footnotes-suggestions.android.md",
            ),
            ("08-plotting.md", "08-plotting.android.md"),
            ("09-focus-and-targets.md", "09-focus-and-targets.android.md"),
            ("10-research.md", "10-research.android.md"),
            ("11-compile.md", "11-compile.android.md"),
            ("12-your-files.md", "12-your-files.android.md"),
            ("12-your-files.sync.md", "12-your-files.sync.android.md"),
            ("15-storyboard.md", "15-storyboard.android.md"),
        ];
        for lang in ["en", "id"] {
            for (desktop_file, android_file) in variants {
                let desktop = std::fs::read_to_string(dir.join(lang).join(desktop_file)).unwrap();
                let android = std::fs::read_to_string(dir.join(lang).join(android_file)).unwrap();
                let (d_title, _) = split_scene(&desktop);
                let (a_title, a_body) = split_scene(&android);
                assert_eq!(a_title, d_title, "{lang}/{android_file}");
                assert!(!a_body.trim().is_empty(), "{lang}/{android_file}");
                let lower = a_body.to_lowercase();
                assert!(
                    !lower.contains("right-click") && !lower.contains("klik kanan"),
                    "{lang}/{android_file}"
                );
            }
        }
    }
}
