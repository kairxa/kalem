use super::*;
use crate::core::fs::StdFs;
use crate::core::fs::fault::FaultFs;
use crate::core::guide::{
    GUIDE_VERSION, create_guide, guide_folder, guide_lang_at, move_aside, open_or_create,
};
use crate::core::model::WriteResult;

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
const SCENES_EN: [&str; 12] = [
    "Start here",
    "Chapters and scenes",
    "Bold, italics, and headings",
    "Your book as cards",
    "People, places, and things",
    "Notes in the margin",
    "Never lose a draft",
    "Plotting the story",
    "Focus and targets",
    "Research beside your book",
    "Sharing your book",
    "Your files stay yours",
];
const SCENES_ID: [&str; 12] = [
    "Mulai di sini",
    "Bab dan adegan",
    "Tebal, miring, dan judul",
    "Bukumu dalam bentuk kartu",
    "Tokoh, tempat, dan benda",
    "Catatan di margin",
    "Draf tidak akan hilang",
    "Merencanakan cerita",
    "Fokus dan target",
    "Riset di samping bukumu",
    "Membagikan bukumu",
    "File-mu tetap milikmu",
];

fn check_tree(lang: &str, title: &str, chapters: [&str; 4], scenes: [&str; 12]) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("guide");
    let p = create_guide(&root, lang).unwrap();
    let snap = p.snapshot().unwrap();
    assert_eq!(snap.project.title, title);
    assert_eq!(titles(&snap.tree.manuscript), chapters);
    let in_order: Vec<&str> = snap
        .tree
        .manuscript
        .children
        .iter()
        .flat_map(|c| titles(c))
        .collect();
    let expected = scenes.to_vec();
    #[cfg(feature = "sync")]
    let expected = {
        let mut expected = expected;
        let sync_scene = match lang {
            "id" => include_str!("../../../resources/guide/id/13-sync.md"),
            "en" => include_str!("../../../resources/guide/en/13-sync.md"),
            _ => unreachable!(),
        };
        expected.push(
            sync_scene
                .lines()
                .next()
                .unwrap()
                .strip_prefix("# ")
                .unwrap(),
        );
        expected
    };
    let timeline_scene = match lang {
        "id" => include_str!("../../../resources/guide/id/14-timeline.md"),
        _ => include_str!("../../../resources/guide/en/14-timeline.md"),
    };
    let mut expected = expected;
    expected.push(
        timeline_scene
            .lines()
            .next()
            .unwrap()
            .strip_prefix("# ")
            .unwrap(),
    );
    let storyboard_scene = match lang {
        "id" => include_str!("../../../resources/guide/id/15-storyboard.md"),
        _ => include_str!("../../../resources/guide/en/15-storyboard.md"),
    };
    expected.push(
        storyboard_scene
            .lines()
            .next()
            .unwrap()
            .strip_prefix("# ")
            .unwrap(),
    );
    #[cfg(feature = "publish")]
    {
        let publish_scene = match lang {
            "id" => include_str!("../../../resources/guide/id/16-publish.md"),
            _ => include_str!("../../../resources/guide/en/16-publish.md"),
        };
        expected.push(
            publish_scene
                .lines()
                .next()
                .unwrap()
                .strip_prefix("# ")
                .unwrap(),
        );
    }
    assert_eq!(in_order, expected);
}

#[test]
fn the_english_guide_has_four_chapters_and_its_scenes_in_order() {
    check_tree("en", "Learn Kalem", CHAPTERS_EN, SCENES_EN);
}

#[test]
fn the_indonesian_guide_has_four_chapters_and_its_scenes_in_order() {
    check_tree("id", "Belajar Kalem", CHAPTERS_ID, SCENES_ID);
}

#[test]
fn every_guide_scene_has_a_body_and_no_title_line_in_it() {
    for lang in ["en", "id"] {
        let tmp = tempfile::tempdir().unwrap();
        let p = create_guide(&tmp.path().join("guide"), lang).unwrap();
        let tree = p.binder_tree().unwrap();
        let mut n = 0;
        for chapter in &tree.manuscript.children {
            for scene in &chapter.children {
                let d = p.doc_read(&scene.id).unwrap();
                assert!(!d.body.is_empty(), "{lang}: {} is empty", scene.title);
                assert!(
                    !d.body.starts_with("# "),
                    "{lang}: {} keeps its title line",
                    scene.title
                );
                n += 1;
            }
        }
        assert_eq!(
            n,
            14 + usize::from(cfg!(feature = "sync")) + usize::from(cfg!(feature = "publish")),
            "{lang}"
        );
    }
}

#[test]
fn the_guide_reopens_with_the_same_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("guide");
    let p = create_guide(&root, "id").unwrap();
    let before = p.binder_tree().unwrap();
    let body = p
        .doc_read(&before.manuscript.children[0].children[0].id)
        .unwrap()
        .body;
    p.close().unwrap();
    let again = open(&root);
    assert_eq!(again.binder_tree().unwrap(), before);
    assert_eq!(
        again
            .doc_read(&before.manuscript.children[0].children[0].id)
            .unwrap()
            .body,
        body
    );
}

#[test]
fn an_unknown_language_gets_the_english_guide() {
    let tmp = tempfile::tempdir().unwrap();
    let p = create_guide(&tmp.path().join("guide"), "fr").unwrap();
    let snap = p.snapshot().unwrap();
    assert_eq!(snap.project.title, "Learn Kalem");
    assert_eq!(titles(&snap.tree.manuscript), CHAPTERS_EN);
}

#[test]
fn the_guide_lives_in_a_guide_folder_per_language() {
    assert_eq!(
        guide_folder(Path::new("/base"), "id"),
        PathBuf::from("/base/guide/id")
    );
}

fn data_dir(tmp: &tempfile::TempDir) -> PathBuf {
    tmp.path().join("data")
}

fn guide_dir(base: &Path) -> PathBuf {
    base.join("guide").join("en")
}

fn first_scene(p: &Project) -> (String, String) {
    let tree = p.binder_tree().unwrap();
    let id = tree.manuscript.children[0].children[0].id.clone();
    let body = p.doc_read(&id).unwrap().body;
    (id, body)
}

fn write_ok(p: &mut Project, id: &str, body: &str) {
    let read = p.doc_read(id).unwrap();
    assert!(
        matches!(
            p.doc_write(id, body, &read.hash).unwrap(),
            WriteResult::Written { .. }
        ),
        "practice write failed"
    );
}

#[test]
fn a_stray_file_is_moved_aside_with_its_content_intact() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let dir = guide_dir(&base);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let p = open_or_create(&fs, &base, "en").unwrap();
    assert_eq!(p.snapshot().unwrap().project.title, "Learn Kalem");
    p.close().unwrap();
    assert_eq!(
        std::fs::read(base.join("guide/en.old-1/notes.txt")).unwrap(),
        b"mine"
    );
    let suffix = if cfg!(feature = "publish") {
        "+publish"
    } else {
        ""
    };
    assert_eq!(
        std::fs::read(dir.join(".kalem/guide-version")).unwrap(),
        format!("{GUIDE_VERSION}{suffix}\n").as_bytes()
    );
}

#[test]
fn a_taken_old_1_moves_the_next_copy_to_old_2() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let old1 = base.join("guide/en.old-1");
    std::fs::create_dir_all(&old1).unwrap();
    std::fs::write(old1.join("kept.txt"), "first").unwrap();
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let dir = guide_dir(&base);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "second").unwrap();
    move_aside(&fs, &dir, "en").unwrap();
    assert_eq!(std::fs::read(old1.join("kept.txt")).unwrap(), b"first");
    assert_eq!(
        std::fs::read(base.join("guide/en.old-2/notes.txt")).unwrap(),
        b"second"
    );
}

#[test]
fn an_empty_folder_is_reused_with_nothing_moved_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    std::fs::create_dir_all(guide_dir(&base)).unwrap();
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let p = open_or_create(&fs, &base, "en").unwrap();
    assert_eq!(titles(&p.snapshot().unwrap().tree.manuscript), CHAPTERS_EN);
    p.close().unwrap();
    assert!(!base.join("guide/en.old-1").exists());
    assert!(!base.join("guide/en.building").exists());
}

#[test]
fn an_edited_scene_survives_a_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let mut p = open_or_create(&fs, &base, "en").unwrap();
    let (id, _) = first_scene(&p);
    write_ok(&mut p, &id, "my practice");
    p.close().unwrap();
    let q = open_or_create(&fs, &base, "en").unwrap();
    assert_eq!(q.doc_read(&id).unwrap().body, "my practice");
    assert!(!base.join("guide/en.old-1").exists());
}

#[test]
fn a_build_that_fails_partway_leaves_no_kalem_yaml_at_the_target() {
    use std::sync::atomic::Ordering;
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let faulty = Arc::new(FaultFs::default());
    faulty.ok_writes.store(8, Ordering::SeqCst);
    faulty.fail_writes.store(1000, Ordering::SeqCst);
    let fs: Arc<dyn ProjectFs> = faulty;
    open_or_create(&fs, &base, "en").unwrap_err();
    assert!(!guide_dir(&base).join("kalem.yaml").exists());
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let p = open_or_create(&fs, &base, "en").unwrap();
    assert_eq!(p.snapshot().unwrap().project.title, "Learn Kalem");
    p.close().unwrap();
    assert!(base.join("guide/en.building.old-1").exists());
    assert!(!base.join("guide/en.old-1").exists());
}

#[test]
fn an_outdated_copy_is_moved_aside_and_rebuilt() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let mut p = open_or_create(&fs, &base, "en").unwrap();
    let (id, bundled) = first_scene(&p);
    write_ok(&mut p, &id, "my practice");
    p.close().unwrap();
    std::fs::write(guide_dir(&base).join(".kalem/guide-version"), "0\n").unwrap();
    let q = open_or_create(&fs, &base, "en").unwrap();
    let (fresh_id, fresh_body) = first_scene(&q);
    assert_eq!(fresh_body, bundled);
    assert_ne!(fresh_id, id);
    q.close().unwrap();
    let kept = open(&base.join("guide/en.old-1"));
    assert_eq!(kept.doc_read(&id).unwrap().body, "my practice");
}

#[test]
fn a_newer_stamp_is_kept_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let mut p = open_or_create(&fs, &base, "en").unwrap();
    let (id, _) = first_scene(&p);
    write_ok(&mut p, &id, "my practice");
    p.close().unwrap();
    let suffix = if cfg!(feature = "publish") {
        "+publish"
    } else {
        ""
    };
    std::fs::write(
        guide_dir(&base).join(".kalem/guide-version"),
        format!("99{suffix}\n"),
    )
    .unwrap();
    let q = open_or_create(&fs, &base, "en").unwrap();
    assert_eq!(q.doc_read(&id).unwrap().body, "my practice");
    assert!(!base.join("guide/en.old-1").exists());
}

#[test]
fn a_guide_whose_kalem_yaml_wont_parse_is_moved_aside_and_rebuilt() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    let p = open_or_create(&fs, &base, "en").unwrap();
    let (_, bundled) = first_scene(&p);
    p.close().unwrap();
    std::fs::write(guide_dir(&base).join("kalem.yaml"), "{ not yaml").unwrap();
    let q = open_or_create(&fs, &base, "en").unwrap();
    assert_eq!(first_scene(&q).1, bundled);
    q.close().unwrap();
    assert_eq!(
        std::fs::read(base.join("guide/en.old-1/kalem.yaml")).unwrap(),
        b"{ not yaml"
    );
}

#[test]
fn only_the_guide_folder_of_each_language_is_known_as_the_guide() {
    let base = Path::new("/base");
    assert_eq!(guide_lang_at(base, Path::new("/base/guide/en")), Some("en"));
    assert_eq!(
        guide_lang_at(base, Path::new("/base/guide/id/")),
        Some("id")
    );
    for other in [
        "/base/guide/en.old-1",
        "/base/guide/en.building",
        "/base/guide",
        "/base/guide/en/notes",
        "/base/guide/fr",
        "/elsewhere/guide/en",
    ] {
        assert_eq!(guide_lang_at(base, Path::new(other)), None, "{other}");
    }
}

#[test]
fn the_guide_folder_written_another_way_is_still_the_guide() {
    let tmp = tempfile::tempdir().unwrap();
    let base = data_dir(&tmp);
    let fs: Arc<dyn ProjectFs> = Arc::new(StdFs);
    open_or_create(&fs, &base, "id").unwrap().close().unwrap();
    std::fs::create_dir_all(base.join("guide/en")).unwrap();
    let roundabout = base.join("guide").join("en").join("..").join("id");
    assert_eq!(guide_lang_at(&base, &roundabout), Some("id"));
    assert_eq!(
        guide_lang_at(&base, &base.join("guide").join("..").join("guide")),
        None
    );
}
