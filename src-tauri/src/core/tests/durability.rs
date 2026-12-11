use std::path::Path;
use std::sync::atomic::Ordering;

use crate::core::Error;
use crate::core::fs::fault::FaultFs;
use crate::core::fs::{ProjectFs, StdFs, TMP_SUFFIX};
use crate::core::model::{
    DrawingExportBackground, DrawingExportFolderMode, DrawingExportFormat, DrawingExportOptions,
    DrawingExportSize, ProjectTemplate,
};
use crate::core::project::Project;
use crate::core::project::storyboard::export::prepare_android_share_file_with;
use crate::core::storyboard::sketch::{SketchAspect, SketchKind};

fn tmp_files_in(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(TMP_SUFFIX))
        .collect()
}

fn three_page_storyboard() -> (tempfile::TempDir, Project, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("comic-book");
    let mut p = Project::create_options(
        &root,
        "Durability Comic",
        Some(ProjectTemplate::Comic),
        Some("en"),
    )
    .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();
    let s1 = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let s2 = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let s3 = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let doc = p.doc_read(&ch_id).unwrap();
    let body = format!(
        "## Page — Opening\n![rough](../{})\n\n### Panel\nFirst.\n\n## Page — Middle\n![rough](../{})\n\n### Panel\nSecond.\n\n## Page — End\n![rough](../{})\n\n### Panel\nThird.\n",
        s1.rel_path, s2.rel_path, s3.rel_path
    );
    p.doc_write(&ch_id, &body, &doc.hash).unwrap();
    (tmp, p, ch_id)
}

fn png_options(mode: DrawingExportFolderMode) -> DrawingExportOptions {
    DrawingExportOptions {
        format: DrawingExportFormat::Png,
        blue_pencil: false,
        include_guides: false,
        include_underlay: false,
        include_empty_pages: false,
        background: DrawingExportBackground::WhitePaper,
        size: DrawingExportSize::Screen1600,
        folder_mode: mode,
    }
}

#[test]
fn drawing_export_batch_mid_write_storage_full_cleans_up_and_tracks_counts() {
    let (_tmp, p, doc_id) = three_page_storyboard();
    let out_parent = tempfile::tempdir().unwrap();

    let fs_fail_first = FaultFs::default();
    fs_fail_first.fail_mid_write_full.store(1, Ordering::SeqCst);
    let err = p
        .storyboard_export_drawing_to_parent_with(
            &fs_fail_first,
            &doc_id,
            out_parent.path(),
            &png_options(DrawingExportFolderMode::AddMissing),
            Some("en"),
        )
        .unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    let entries: Vec<_> = std::fs::read_dir(out_parent.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        entries.is_empty(),
        "empty created_dir must be removed when written == 0: {entries:?}"
    );

    let fs_fail_second = FaultFs::default();
    fs_fail_second.ok_writes.store(1, Ordering::SeqCst);
    fs_fail_second
        .fail_mid_write_full
        .store(1, Ordering::SeqCst);
    let err = p
        .storyboard_export_drawing_to_parent_with(
            &fs_fail_second,
            &doc_id,
            out_parent.path(),
            &png_options(DrawingExportFolderMode::AddMissing),
            Some("en"),
        )
        .unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    let dirs: Vec<_> = std::fs::read_dir(out_parent.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(dirs.len(), 1, "created_dir kept when written == 1");
    let out_dir = &dirs[0];
    assert!(
        tmp_files_in(out_dir).is_empty(),
        "zero .kalem-tmp residue after mid-write StorageFull"
    );
    let files_after_partial: Vec<_> = std::fs::read_dir(out_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files_after_partial.len(), 1);

    let resumed = p
        .storyboard_export_drawing_to_parent_with(
            &StdFs,
            &doc_id,
            out_parent.path(),
            &png_options(DrawingExportFolderMode::AddMissing),
            Some("en"),
        )
        .unwrap();
    assert_eq!(resumed.existing, 1);
    assert_eq!(resumed.written, 2);
    assert_eq!(resumed.skipped, 0);
    assert!(tmp_files_in(out_dir).is_empty());
}

#[test]
fn drawing_export_single_page_mid_write_storage_full_preserves_existing() {
    let (_tmp, p, doc_id) = three_page_storyboard();
    let out_dir = tempfile::tempdir().unwrap();
    let target = out_dir.path().join("page01.png");
    std::fs::write(&target, b"existing png bytes").unwrap();

    let fs = FaultFs::default();
    fs.fail_mid_write_full.store(1, Ordering::SeqCst);
    let err = p
        .storyboard_export_drawing_page_with(
            &fs,
            &doc_id,
            0,
            &png_options(DrawingExportFolderMode::AddMissing),
            &target,
        )
        .unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"existing png bytes");
    assert!(tmp_files_in(out_dir.path()).is_empty());
}

#[test]
fn android_share_file_removes_empty_slot_dir_on_mid_write_failure() {
    let cache = tempfile::tempdir().unwrap();
    let fs = FaultFs::default();
    fs.fail_mid_write_full.store(1, Ordering::SeqCst);
    let err =
        prepare_android_share_file_with(&fs, cache.path(), "p01.psd", b"8BPSpayload").unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    let share_root = cache.path().join("share");
    let entries: Vec<_> = std::fs::read_dir(&share_root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        entries.is_empty(),
        "slot_dir must be removed on write failure: {entries:?}"
    );
}

#[test]
fn mid_write_storage_full_cleans_up_tmp_and_preserves_target() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.md");
    std::fs::write(&p, b"original").unwrap();

    let fs = FaultFs::default();
    fs.fail_mid_write_full.store(1, Ordering::SeqCst);
    let err = fs.write_atomic(&p, b"replacement payload").unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    assert_eq!(std::fs::read(&p).unwrap(), b"original");
    assert!(tmp_files_in(dir.path()).is_empty());

    let p2 = dir.path().join("b.md");
    fs.fail_mid_write_full.store(1, Ordering::SeqCst);
    let err = fs.write_new_atomic(&p2, b"new payload").unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    assert!(!p2.exists());
    assert!(tmp_files_in(dir.path()).is_empty());

    let p3 = dir.path().join("c.out");
    std::fs::write(&p3, b"prev").unwrap();
    fs.fail_mid_write_full.store(1, Ordering::SeqCst);
    let err = crate::core::export::write_output(&fs, &p3, b"compiled output").unwrap_err();
    assert!(
        matches!(err, Error::Io { ref source, .. } if source.kind() == std::io::ErrorKind::StorageFull),
        "{err:?}"
    );
    assert_eq!(std::fs::read(&p3).unwrap(), b"prev");
    assert!(tmp_files_in(dir.path()).is_empty());
}

#[cfg(unix)]
#[test]
fn mid_write_storage_full_preserves_existing_symlink_tmp() {
    use crate::core::fs::tmp_path;
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.md");
    let victim = dir.path().join("victim.txt");
    std::fs::write(&victim, b"keep me").unwrap();
    let link = tmp_path(&p);
    std::os::unix::fs::symlink(&victim, &link).unwrap();

    let fs = FaultFs::default();
    fs.fail_mid_write_full.store(1, Ordering::SeqCst);
    assert!(fs.write_atomic(&p, b"attack payload").is_err());
    assert!(
        StdFs.is_link(&link).unwrap(),
        "symlink must not be unlinked"
    );
    assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
    assert!(!p.exists());
}
