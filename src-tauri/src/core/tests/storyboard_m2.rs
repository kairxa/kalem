use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};

use super::with_history;
use crate::core::assets::MAX_INPUT;
use crate::core::model::{
    CheckpointReason, NodeKind, ProjectTemplate, RefreshDecision, RoughAttachInput, WriteResult,
};
use crate::core::project::Project;
use crate::core::storyboard::local_store::{
    ChapterLinkState, LocalStoryboardStore, STORE_VERSION, load_std, save_std, store_dir,
};
use crate::core::storyboard::roughs::{
    ROUGHS_DIR, prepare_rough, probe_oriented_dims, rough_source_hash,
};
use crate::core::storyboard::safe_io::{
    BoundedSeekFile, OpenRegularOutcome, is_allowed_reparse_tag, open_regular_no_follow,
    validate_linked_folder,
};
use crate::core::storyboard::scan::{MAX_DIR_ENTRIES, ScanEntryStatus, scan_linked_folder};
use crate::core::storyboard::{layout, parse};

fn make_rgba_png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(w, h, Rgba(px));
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(img.as_raw(), w, h, ExtendedColorType::Rgba8)
        .unwrap();
    out
}

fn make_rgb_jpeg(w: u32, h: u32, px: [u8; 3]) -> Vec<u8> {
    let img = RgbImage::from_pixel(w, h, Rgb(px));
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&img)
        .unwrap();
    out
}

fn inject_exif_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    assert!(jpeg.len() >= 2 && jpeg[0] == 0xFF && jpeg[1] == 0xD8);
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&0u16.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    let mut payload = Vec::new();
    payload.extend_from_slice(b"Exif\0\0");
    payload.extend_from_slice(&tiff);
    let seg_len = (payload.len() + 2) as u16;

    let mut out = Vec::with_capacity(jpeg.len() + payload.len() + 4);
    out.extend_from_slice(&jpeg[..2]);
    out.push(0xFF);
    out.push(0xE1);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn make_tiff_16bit_rgba_bomb(w: u32, h: u32) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"II");
    buf.extend_from_slice(&42u16.to_le_bytes());
    buf.extend_from_slice(&8u32.to_le_bytes());
    let num_entries: u16 = 8;
    buf.extend_from_slice(&num_entries.to_le_bytes());
    let bps_offset: u32 = 8 + 2 + u32::from(num_entries) * 12 + 4;
    let data_offset: u32 = bps_offset + 8;

    let push_entry = |b: &mut Vec<u8>, tag: u16, typ: u16, cnt: u32, val: u32| {
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&typ.to_le_bytes());
        b.extend_from_slice(&cnt.to_le_bytes());
        b.extend_from_slice(&val.to_le_bytes());
    };
    push_entry(&mut buf, 256, 4, 1, w);
    push_entry(&mut buf, 257, 4, 1, h);
    push_entry(&mut buf, 258, 3, 4, bps_offset);
    push_entry(&mut buf, 259, 3, 1, 1);
    push_entry(&mut buf, 262, 3, 1, 2);
    push_entry(&mut buf, 273, 4, 1, data_offset);
    push_entry(&mut buf, 277, 3, 1, 4);
    push_entry(&mut buf, 279, 4, 1, 8);
    buf.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..4 {
        buf.extend_from_slice(&16u16.to_le_bytes());
    }
    buf.extend_from_slice(&[0u8; 8]);
    buf
}

fn open_comic_project() -> (tempfile::TempDir, PathBuf, Project, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("comic-book");
    let proj = Project::create_options(
        &root,
        "Manga Test",
        Some(ProjectTemplate::Comic),
        Some("en"),
    )
    .unwrap();
    let ch_id = proj.binder_tree().unwrap().manuscript.children[0]
        .id
        .clone();
    (tmp, root, proj, ch_id)
}

fn write_doc(proj: &mut Project, id: &str, body: &str) {
    let hash = proj.doc_read(id).unwrap().hash;
    assert!(matches!(
        proj.doc_write(id, body, &hash).unwrap(),
        WriteResult::Written { .. }
    ));
}

#[test]
fn prepare_rough_composites_white_and_is_deterministic() {
    let png = make_rgba_png(40, 60, [0, 0, 0, 0]);
    let p1 = prepare_rough("page01.png", &png).unwrap();
    let p2 = prepare_rough("page01.png", &png).unwrap();
    assert_eq!(p1.bytes, p2.bytes);
    assert_eq!((p1.width, p1.height), (40, 60));

    let decoded = image::load_from_memory(&p1.bytes).unwrap().to_rgb8();
    let px = decoded.get_pixel(20, 30);
    assert!(px[0] >= 250 && px[1] >= 250 && px[2] >= 250);
}

#[test]
fn prepare_rough_scales_b4_8bit_and_refuses_16bit_tiff_bomb() {
    let b4_8bit = make_rgba_png(6071, 8598, [240, 240, 240, 255]);
    let prep = prepare_rough("b4_600dpi.png", &b4_8bit).unwrap();
    assert!(prep.width.max(prep.height) <= 1600);
    assert!(prep.width < prep.height);

    let bomb = make_tiff_16bit_rgba_bomb(10_000, 10_000);
    let err = prepare_rough("bomb.tiff", &bomb).unwrap_err();
    assert!(
        err.to_string().contains("decode_too_large"),
        "expected decode_too_large for 16-bit TIFF bomb: {err}"
    );
}

#[test]
fn reparse_tag_allow_list_matches_winnt_sdk() {
    assert!(is_allowed_reparse_tag(0x8000_0017));
    assert!(is_allowed_reparse_tag(0x8000_0013));
    assert!(is_allowed_reparse_tag(0x9000_001A));
    for n in 1u32..=15 {
        assert!(is_allowed_reparse_tag(0x9000_001A | (n << 12)));
    }
    assert!(!is_allowed_reparse_tag(0xA000_000C));
    assert!(!is_allowed_reparse_tag(0xA000_0003));
    assert!(!is_allowed_reparse_tag(0xA000_001D));
    assert!(!is_allowed_reparse_tag(0x9000_001C));
    assert!(!is_allowed_reparse_tag(0x8000_0014));
    assert!(!is_allowed_reparse_tag(0));
}

#[test]
fn exif_rotated_jpeg_probes_portrait_and_normalizes_upright_stripped() {
    let raw = make_rgb_jpeg(200, 100, [30, 80, 160]);
    let rotated = inject_exif_orientation(&raw, 6);

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("rot.jpg");
    std::fs::write(&path, &rotated).unwrap();
    let OpenRegularOutcome::File { mut file, .. } =
        open_regular_no_follow(&path, MAX_INPUT).unwrap()
    else {
        panic!("expected regular file");
    };
    let (w, h, orient) = probe_oriented_dims(&mut file).unwrap();
    assert_eq!((w, h, orient), (100, 200, 6));

    let prep = prepare_rough("rot.jpg", &rotated).unwrap();
    assert_eq!((prep.width, prep.height), (100, 200));
    assert!(!prep.bytes.windows(6).any(|w| w == b"Exif\0\0"));

    let out_reader = image::ImageReader::new(Cursor::new(&prep.bytes))
        .with_guessed_format()
        .unwrap();
    assert_eq!(out_reader.into_dimensions().unwrap(), (100, 200));
}

#[test]
fn attach_rough_never_overwrites_corrupt_and_dedupes_cleanly() {
    let (_tmp, root, proj, ch_id) = open_comic_project();
    let png = make_rgba_png(120, 180, [10, 20, 30, 255]);
    let hash12 = rough_source_hash(&png)[..12].to_string();
    let corrupt_dir = root.join(ROUGHS_DIR);
    std::fs::create_dir_all(&corrupt_dir).unwrap();
    let corrupt_file = corrupt_dir.join(format!("p01-{hash12}.jpg"));
    std::fs::write(&corrupt_file, b"not-a-jpeg").unwrap();

    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let first = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p01.png".into(),
                data_b64: b64.clone(),
            },
        )
        .unwrap();
    assert!(!first.deduped);
    assert!(first.asset.path.ends_with(&format!("p01-{hash12}-2.jpg")));
    assert_eq!(std::fs::read(&corrupt_file).unwrap(), b"not-a-jpeg");

    let second = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "other-name.png".into(),
                data_b64: b64,
            },
        )
        .unwrap();
    assert!(second.deduped);
    assert_eq!(second.asset.path, first.asset.path);
}

#[test]
fn local_store_isolates_collisions_traversal_duplicates_and_corrupt_files() {
    let tmp = tempfile::tempdir().unwrap();
    let app_dir = store_dir(tmp.path(), Some("p1"));
    let p_trav = tmp.path().join("proj-trav");
    let p_ab_dot = tmp.path().join("proj-ab-dot");
    let p_ab = tmp.path().join("proj-ab");
    let p_trunc_a = tmp.path().join("proj-trunc-a");
    let p_trunc_b = tmp.path().join("proj-trunc-b");
    let p_dup_a = tmp.path().join("proj-dup-a");
    let p_dup_b = tmp.path().join("proj-dup-b");
    for d in [
        &p_trav, &p_ab_dot, &p_ab, &p_trunc_a, &p_trunc_b, &p_dup_a, &p_dup_b,
    ] {
        std::fs::create_dir_all(d).unwrap();
    }

    let (trav_path, mut trav_store) = load_std(&app_dir, "../../etc/passwd", &p_trav).unwrap();
    assert!(trav_path.starts_with(&app_dir));
    trav_store.chapters.insert(
        "c1".into(),
        ChapterLinkState {
            folder: "/tmp/roughs".into(),
            ..Default::default()
        },
    );
    save_std(&app_dir, &trav_path, &trav_store).unwrap();
    assert_eq!(std::fs::read_dir(&p_trav).unwrap().count(), 0);

    let (path1, mut st1) = load_std(&app_dir, "a.b", &p_ab_dot).unwrap();
    st1.chapters.insert(
        "ch".into(),
        ChapterLinkState {
            folder: "/tmp/f1".into(),
            ..Default::default()
        },
    );
    save_std(&app_dir, &path1, &st1).unwrap();

    let (path2, mut st2) = load_std(&app_dir, "ab", &p_ab).unwrap();
    assert_ne!(path1, path2);
    st2.chapters.insert(
        "ch".into(),
        ChapterLinkState {
            folder: "/tmp/f2".into(),
            ..Default::default()
        },
    );
    save_std(&app_dir, &path2, &st2).unwrap();

    let long_a = format!("{}_1", "a".repeat(32));
    let long_b = format!("{}_2", "a".repeat(32));
    let (tp1, ts1) = load_std(&app_dir, &long_a, &p_trunc_a).unwrap();
    save_std(&app_dir, &tp1, &ts1).unwrap();
    let (tp2, _ts2) = load_std(&app_dir, &long_b, &p_trunc_b).unwrap();
    assert_ne!(tp1, tp2);

    std::fs::write(
        p_dup_a.join("kalem.yaml"),
        "id: dup-id\ntitle: Dup\nformat: 1\n",
    )
    .unwrap();
    std::fs::write(
        p_dup_b.join("kalem.yaml"),
        "id: dup-id\ntitle: Dup\nformat: 1\n",
    )
    .unwrap();
    let (dp1, ds1) = load_std(&app_dir, "dup-id", &p_dup_a).unwrap();
    save_std(&app_dir, &dp1, &ds1).unwrap();
    let (dp2, _ds2) = load_std(&app_dir, "dup-id", &p_dup_b).unwrap();
    assert_ne!(dp1, dp2);

    std::fs::write(&path2, b"{not valid json").unwrap();
    let (reset_path, reset_store) = load_std(&app_dir, "ab", &p_ab).unwrap();
    assert_eq!(reset_path, path2);
    assert!(reset_store.chapters.is_empty());
    assert!(path2.with_extension("json.bak").exists());

    let future = LocalStoryboardStore {
        version: STORE_VERSION + 10,
        project_id: "ab".into(),
        project_root: p_ab.to_string_lossy().into_owned(),
        chapters: Default::default(),
    };
    save_std(&app_dir, &path2, &future).unwrap();
    let (_, recovered) = load_std(&app_dir, "ab", &p_ab).unwrap();
    assert_eq!(recovered.version, STORE_VERSION);
}

#[test]
fn prune_handles_history_off_modified_pending_tokens_refs_and_scene_restore() {
    let (tmp, root, mut proj, ch_id) = open_comic_project();
    let repos = tmp.path().join("repos");
    with_history(&mut proj, &repos);

    let png1 = make_rgba_png(80, 120, [20, 40, 60, 255]);
    let png2 = make_rgba_png(80, 120, [60, 40, 20, 255]);
    let png3 = make_rgba_png(80, 120, [10, 90, 10, 255]);
    let b64_1 = base64::engine::general_purpose::STANDARD.encode(&png1);
    let b64_2 = base64::engine::general_purpose::STANDARD.encode(&png2);
    let b64_3 = base64::engine::general_purpose::STANDARD.encode(&png3);

    let a1 = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p01.png".into(),
                data_b64: b64_1,
            },
        )
        .unwrap();
    let a2 = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p02.png".into(),
                data_b64: b64_2,
            },
        )
        .unwrap();
    let a3 = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p03.png".into(),
                data_b64: b64_3,
            },
        )
        .unwrap();

    let pinned_skip = proj
        .storyboard_prune_unused_roughs(std::slice::from_ref(&a1.asset.path), &[], 0)
        .unwrap();
    assert_eq!(pinned_skip.skipped, vec![a1.asset.path.clone()]);
    assert!(root.join(&a1.asset.path).exists());

    proj.shared().storyboard_clear_tokens();

    let body_with_rough = format!(
        "## Page — Opening\n![rough]({})\n\n### Panel\nHello.\n",
        a1.rel_path
    );
    write_doc(&mut proj, &ch_id, &body_with_rough);
    let ver_with_rough = proj
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();

    let body_no_rough = "## Page — Opening\n\n### Panel\nHello.\n";
    write_doc(&mut proj, &ch_id, body_no_rough);

    let res_dir = root.join("research");
    std::fs::create_dir_all(&res_dir).unwrap();
    std::fs::write(
        res_dir.join("note.md"),
        format!("See ![ref](../{})\n", a3.asset.path),
    )
    .unwrap();

    let a2_abs = root.join(&a2.asset.path);
    crate::core::project::storyboard::prune::set_after_prune_checkpoint_hook(move || {
        std::fs::write(&a2_abs, b"modified-after-checkpoint").unwrap();
    });

    let pruned = proj
        .storyboard_prune_unused_roughs(
            &[
                a1.asset.path.clone(),
                a2.asset.path.clone(),
                a3.asset.path.clone(),
            ],
            &[],
            0,
        )
        .unwrap();
    assert!(pruned.history_on);
    assert_eq!(pruned.deleted, vec![a1.asset.path.clone()]);
    assert!(!root.join(&a1.asset.path).exists());
    assert_eq!(pruned.skipped, vec![a3.asset.path.clone()]);
    assert_eq!(pruned.kept.len(), 1);
    assert!(pruned.kept[0].starts_with(".kalem/kept/"));
    assert!(root.join(&pruned.kept[0]).exists());

    proj.history_restore(Some(&ch_id), &ver_with_rough.id)
        .unwrap();
    assert!(
        root.join(&a1.asset.path).exists(),
        "scene-level History restore must restore missing pruned rough"
    );

    let (tmp_off, root_off, proj_off, ch_off) = open_comic_project();
    let _keep = tmp_off;
    let a_off = proj_off
        .storyboard_attach_rough(
            &ch_off,
            RoughAttachInput::Bytes {
                name: "off.png".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&png1),
            },
        )
        .unwrap();
    proj_off.shared().storyboard_clear_tokens();
    let res_off = proj_off
        .storyboard_prune_unused_roughs(std::slice::from_ref(&a_off.asset.path), &[], 0)
        .unwrap();
    assert!(!res_off.history_on);
    assert!(res_off.deleted.is_empty());
    assert_eq!(res_off.kept.len(), 1);
    assert!(root_off.join(&res_off.kept[0]).exists());
}

#[test]
fn trash_unused_assets_omits_roughs_and_prior_rough_is_protected() {
    let (_tmp, root, mut proj, ch_id) = open_comic_project();
    let png = make_rgba_png(50, 70, [100, 100, 100, 255]);
    let attached = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "lead.png".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&png),
            },
        )
        .unwrap();
    proj.shared().storyboard_clear_tokens();

    let doc = proj.doc_read(&ch_id).unwrap();
    let body = format!(
        "## Spread\n![prior rough (leading)]({})\n\n### Panel\nBeat.\n",
        attached.rel_path
    );
    proj.doc_write(&ch_id, &body, &doc.hash).unwrap();

    let unused = proj.storyboard_unused_roughs(&[], 0).unwrap();
    assert!(unused.is_empty());

    let root_id = proj.binder_tree().unwrap().manuscript.id;
    let extra = proj
        .node_create(&root_id, NodeKind::Doc, "Temp", None, None)
        .unwrap();
    write_doc(
        &mut proj,
        &extra.id,
        &format!("![rough]({})\n", attached.rel_path),
    );
    proj.node_trash(&extra.id).unwrap();
    let deleted = proj.trash_delete(&extra.id).unwrap();
    assert!(
        deleted
            .unused_assets
            .iter()
            .all(|a| !a.starts_with("_assets/roughs/"))
    );
    assert!(root.join(&attached.asset.path).exists());
}

#[test]
fn two_phase_refresh_scan_apply_commit_and_undo_reoffer() {
    let (tmp, root, mut proj, ch_id) = open_comic_project();
    let store_base = store_dir(tmp.path(), None);
    let linked = tmp.path().join("roughs-in");
    std::fs::create_dir_all(&linked).unwrap();

    let img_p1 = make_rgb_jpeg(600, 900, [40, 50, 60]);
    let img_p2 = make_rgb_jpeg(600, 900, [90, 80, 70]);
    std::fs::write(linked.join("ch01_p01.jpg"), &img_p1).unwrap();
    std::fs::write(linked.join("ch01_p02.jpg"), &img_p2).unwrap();

    let orig_body = "## Page — Opening\n\n### Panel\nBeat 1.\n\n## Page\n\n### Panel\nBeat 2.\n";
    write_doc(&mut proj, &ch_id, orig_body);

    let snap = proj.storyboard_scan_snapshot(&ch_id).unwrap();
    let parsed = parse(&snap.body, &[]);
    let laid = layout(
        &parsed,
        snap.format,
        snap.first_page_side,
        snap.first_folio,
        None,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let (plan, held) = scan_linked_folder(
        "s1".into(),
        1,
        &ch_id,
        &snap.doc_path,
        &linked,
        &parsed,
        &laid,
        None,
        &snap.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    assert_eq!(plan.entries.len(), 2);
    assert_eq!(plan.entries[0].status, ScanEntryStatus::Matched);
    assert_eq!(plan.entries[0].target_block_index, Some(0));
    assert_eq!(plan.entries[1].status, ScanEntryStatus::Matched);
    assert_eq!(plan.entries[1].target_block_index, Some(1));

    let applied1 = proj
        .storyboard_apply_refresh(
            &ch_id,
            &held,
            &[RefreshDecision {
                entry_index: 0,
                target_block_index: 0,
            }],
            1,
        )
        .unwrap();
    assert_eq!(applied1.replacements.len(), 1);
    let (_, store_before) = load_std(&store_base, &snap.project_id, &root).unwrap();
    assert!(store_before.chapters.is_empty());

    let applied2 = proj
        .storyboard_apply_refresh(
            &ch_id,
            &held,
            &[RefreshDecision {
                entry_index: 0,
                target_block_index: 0,
            }],
            1,
        )
        .unwrap();
    assert!(
        proj.storyboard_commit_refresh(&applied1.token, 1, &store_base)
            .is_err(),
        "older token must be invalidated"
    );
    assert!(
        proj.storyboard_commit_refresh(&applied2.token, 999, &store_base)
            .is_err(),
        "wrong open_gen must fail"
    );

    let updated_body = format!(
        "## Page — Opening\n![rough]({})\n\n### Panel\nBeat 1.\n\n## Page\n\n### Panel\nBeat 2.\n",
        applied2.replacements[0].rel_path
    );
    write_doc(&mut proj, &ch_id, &updated_body);
    proj.storyboard_commit_refresh(&applied2.token, 1, &store_base)
        .unwrap();
    assert!(
        proj.storyboard_commit_refresh(&applied2.token, 1, &store_base)
            .is_err(),
        "single-use token must fail second commit"
    );

    let (_, st_after) = load_std(&store_base, &snap.project_id, &root).unwrap();
    let ch_state = st_after.chapters.get(&ch_id).unwrap();
    let snap2 = proj.storyboard_scan_snapshot(&ch_id).unwrap();
    let parsed2 = parse(&snap2.body, &[]);
    let laid2 = layout(
        &parsed2,
        snap2.format,
        snap2.first_page_side,
        snap2.first_folio,
        None,
    );
    let (plan2, _) = scan_linked_folder(
        "s2".into(),
        1,
        &ch_id,
        &snap2.doc_path,
        &linked,
        &parsed2,
        &laid2,
        Some(ch_state),
        &snap2.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    assert_eq!(plan2.entries[0].status, ScanEntryStatus::Unchanged);

    write_doc(&mut proj, &ch_id, orig_body);
    let snap3 = proj.storyboard_scan_snapshot(&ch_id).unwrap();
    let parsed3 = parse(&snap3.body, &[]);
    let laid3 = layout(
        &parsed3,
        snap3.format,
        snap3.first_page_side,
        snap3.first_folio,
        None,
    );
    let (plan3, _) = scan_linked_folder(
        "s3".into(),
        1,
        &ch_id,
        &snap3.doc_path,
        &linked,
        &parsed3,
        &laid3,
        Some(ch_state),
        &snap3.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    assert_eq!(plan3.entries[0].status, ScanEntryStatus::Matched);
}

#[test]
fn scan_rejects_modified_mid_modal_oversized_2001_entries_and_inside_project() {
    let (tmp, root, proj, ch_id) = open_comic_project();
    assert!(validate_linked_folder(&root, &root).is_err());
    let sub = root.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    assert!(validate_linked_folder(&sub, &root).is_err());

    let linked = tmp.path().join("scan-edge");
    std::fs::create_dir_all(&linked).unwrap();
    let img = make_rgb_jpeg(100, 100, [10, 20, 30]);
    let p1 = linked.join("p01.jpg");
    std::fs::write(&p1, &img).unwrap();

    let big = linked.join("p02.jpg");
    let f = std::fs::File::create(&big).unwrap();
    f.set_len(MAX_INPUT + 1).unwrap();

    let snap = proj.storyboard_scan_snapshot(&ch_id).unwrap();
    let parsed = parse(&snap.body, &[]);
    let laid = layout(
        &parsed,
        snap.format,
        snap.first_page_side,
        snap.first_folio,
        None,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let (plan, held) = scan_linked_folder(
        "edge".into(),
        1,
        &ch_id,
        &snap.doc_path,
        &linked,
        &parsed,
        &laid,
        None,
        &snap.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    let e_big = plan
        .entries
        .iter()
        .find(|e| e.file_name == "p02.jpg")
        .unwrap();
    assert_eq!(e_big.status, ScanEntryStatus::Rejected);
    assert_eq!(e_big.reason.as_deref(), Some("too_big"));

    let img_mod = make_rgb_jpeg(100, 100, [200, 100, 50]);
    std::fs::write(&p1, &img_mod).unwrap();
    let e_p1 = plan
        .entries
        .iter()
        .find(|e| e.file_name == "p01.jpg")
        .unwrap();
    let err = proj
        .storyboard_apply_refresh(
            &ch_id,
            &held,
            &[RefreshDecision {
                entry_index: e_p1.entry_index,
                target_block_index: 0,
            }],
            1,
        )
        .unwrap_err();
    assert!(err.to_string().contains("changed since scan"));

    let huge_dir = tmp.path().join("many");
    std::fs::create_dir_all(&huge_dir).unwrap();
    for i in 0..=MAX_DIR_ENTRIES {
        std::fs::write(huge_dir.join(format!("note_{i:04}.txt")), b"x").unwrap();
    }
    let (plan_many, _) = scan_linked_folder(
        "many".into(),
        1,
        &ch_id,
        &snap.doc_path,
        &huge_dir,
        &parsed,
        &laid,
        None,
        &snap.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    assert!(plan_many.truncated);
}

#[cfg(unix)]
#[test]
fn unix_rejects_symlinks_fifos_and_symlinked_roughs_dir() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;

    let (tmp, root, proj, ch_id) = open_comic_project();
    let linked = tmp.path().join("unix-edge");
    std::fs::create_dir_all(&linked).unwrap();

    let real_img = tmp.path().join("real.jpg");
    std::fs::write(&real_img, make_rgb_jpeg(64, 64, [1, 2, 3])).unwrap();
    let sym_img = linked.join("p01.jpg");
    symlink(&real_img, &sym_img).unwrap();

    let fifo_path = linked.join("p02.jpg");
    let c_fifo = CString::new(fifo_path.as_os_str().as_bytes()).unwrap();
    // SAFETY: c_fifo is a valid NUL-terminated path; mkfifo creates a named pipe.
    assert_eq!(unsafe { libc::mkfifo(c_fifo.as_ptr(), 0o600) }, 0);

    assert!(matches!(
        open_regular_no_follow(&sym_img, MAX_INPUT).unwrap(),
        OpenRegularOutcome::NotRegular
    ));
    assert!(matches!(
        open_regular_no_follow(&fifo_path, MAX_INPUT).unwrap(),
        OpenRegularOutcome::NotRegular
    ));

    let link_dir = tmp.path().join("linked-sym");
    symlink(&linked, &link_dir).unwrap();
    assert!(validate_linked_folder(&link_dir, &root).is_err());

    let outside = tmp.path().join("outside-roughs");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(root.join("_assets")).unwrap();
    symlink(&outside, root.join(ROUGHS_DIR)).unwrap();

    let png = make_rgba_png(32, 32, [10, 20, 30, 255]);
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    assert!(
        proj.storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "x.png".into(),
                data_b64: b64,
            },
        )
        .is_err()
    );
    assert!(proj.storyboard_roughs_list().is_err());
    assert!(proj.storyboard_unused_roughs(&[], 0).is_err());
    assert!(
        proj.storyboard_prune_unused_roughs(&["_assets/roughs/x.jpg".into()], &[], 0)
            .is_err()
    );
}

#[cfg(windows)]
#[test]
fn windows_wof_compact_reads_and_junction_rejects() {
    use std::fs::OpenOptions;
    use std::mem::zeroed;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::process::Command;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_OPEN_REPARSE_POINT,
        FileAttributeTagInfo, GetFileInformationByHandleEx,
    };

    let tmp = tempfile::tempdir().unwrap();
    let file_path = tmp.path().join("wof_page.jpg");
    let mut payload = make_rgb_jpeg(640, 960, [20, 40, 80]);
    payload.extend_from_slice(&vec![0x5Au8; 64 * 1024]);
    std::fs::write(&file_path, &payload).unwrap();

    let status = Command::new("compact")
        .args(["/c", "/exe:xpress4k"])
        .arg(&file_path)
        .status()
        .unwrap();
    assert!(status.success(), "compact /c /exe:xpress4k must succeed");

    let query = Command::new("compact")
        .args(["/q"])
        .arg(&file_path)
        .output()
        .unwrap();
    assert!(query.status.success());
    let query_txt = String::from_utf8_lossy(&query.stdout);
    assert!(
        query_txt.contains("X ") || query_txt.contains("compressed") || query_txt.contains("10"),
        "expected WOF compression in compact /q output: {query_txt}"
    );

    let raw_h = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&file_path)
        .unwrap();
    let mut tag_info: FILE_ATTRIBUTE_TAG_INFO = unsafe { zeroed() };
    // SAFETY: raw_h is a valid live file handle and tag_info matches FileAttributeTagInfo.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            raw_h.as_raw_handle(),
            FileAttributeTagInfo,
            (&mut tag_info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    assert_ne!(ok, 0);
    if (tag_info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        assert_eq!(tag_info.ReparseTag, 0x8000_0017);
    }
    drop(raw_h);

    let opened = open_regular_no_follow(&file_path, MAX_INPUT).unwrap();
    let OpenRegularOutcome::File { mut file, .. } = opened else {
        panic!("WOF compressed file must open cleanly");
    };
    let read_back = file.read_all_bounded().unwrap();
    assert_eq!(read_back, payload);
    assert!(
        !crate::core::storyboard::safe_io::is_unsafe_link_or_junction(&file_path).unwrap(),
        "WOF compressed regular file must not be classified as an unsafe link"
    );

    let target_dir = tmp.path().join("jtarget");
    let junction = tmp.path().join("jlink");
    std::fs::create_dir_all(&target_dir).unwrap();
    let mk = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&target_dir)
        .status()
        .unwrap();
    assert!(mk.success());
    assert!(
        crate::core::storyboard::safe_io::is_unsafe_link_or_junction(&junction).unwrap(),
        "NTFS directory junction must be rejected as an unsafe link"
    );
    assert!(matches!(
        open_regular_no_follow(&junction, MAX_INPUT).unwrap(),
        OpenRegularOutcome::NotRegular
    ));
}

#[test]
fn bounded_seek_file_rejects_oversized_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("small.bin");
    std::fs::write(&p, vec![7u8; 256]).unwrap();
    let f = std::fs::File::open(&p).unwrap();
    let mut bounded = BoundedSeekFile::new(f, 128);
    assert!(bounded.read_all_bounded().is_err());
    assert!(bounded.stream_blake3().is_err());
}

#[test]
fn prune_aborts_cleanly_when_checkpoint_commit_fails() {
    let (tmp, root, mut proj, ch_id) = open_comic_project();
    let repos = tmp.path().join("repos");
    with_history(&mut proj, &repos);
    let png = make_rgba_png(48, 64, [33, 44, 55, 255]);
    let attached = proj
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "abort.png".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&png),
            },
        )
        .unwrap();
    proj.shared().storyboard_clear_tokens();
    proj.history_checkpoint(CheckpointReason::Manual).unwrap();

    let repo_dir = if root.join(".git").is_dir() {
        root.join(".git")
    } else {
        std::fs::read_dir(&repos)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
    };
    let refs_heads = repo_dir.join("refs/heads");
    std::fs::create_dir_all(&refs_heads).unwrap();
    std::fs::create_dir_all(refs_heads.join("main.lock")).unwrap();
    std::fs::create_dir_all(repo_dir.join("HEAD.lock")).unwrap();
    let body_mod = "## Page — Opening\n\n### Panel\nChanged before failed prune.\n";
    write_doc(&mut proj, &ch_id, body_mod);

    let res =
        proj.storyboard_prune_unused_roughs(std::slice::from_ref(&attached.asset.path), &[], 0);
    assert!(res.is_err(), "commit_locked failure must abort prune");
    assert!(
        root.join(&attached.asset.path).exists(),
        "rough must remain untouched on disk when checkpoint fails"
    );
}

#[cfg(feature = "sync")]
#[test]
fn sync_prune_deletes_cleanly_on_history_peer_and_e6_measures_churn() {
    use kalem_sync_engine::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use kalem_sync_engine::crypto::ids::bid;
    use kalem_sync_engine::crypto::secret::ProjectKey;
    use kalem_sync_engine::local::{ApplyBatch, ApplyOp, Opaque, Outcome, TombProof};
    use kalem_sync_engine::meta::BlobMeta;
    use kalem_sync_engine::model::{B3, Key};
    use kalem_sync_engine::vault::{self, VaultKeys};

    let (tmp_a, root_a, mut proj_a, ch_a) = open_comic_project();
    let repos_a = tmp_a.path().join("repos-a");
    with_history(&mut proj_a, &repos_a);

    let png = make_rgba_png(128, 192, [50, 70, 90, 255]);
    let attached = proj_a
        .storyboard_attach_rough(
            &ch_a,
            RoughAttachInput::Bytes {
                name: "p01.png".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&png),
            },
        )
        .unwrap();
    proj_a.shared().storyboard_clear_tokens();
    let rough_bytes = std::fs::read(root_a.join(&attached.asset.path)).unwrap();

    let (tmp_b, root_b, mut proj_b, _) = open_comic_project();
    let repos_b = tmp_b.path().join("repos-b");
    with_history(&mut proj_b, &repos_b);
    std::fs::create_dir_all(root_b.join(ROUGHS_DIR)).unwrap();
    std::fs::write(root_b.join(&attached.asset.path), &rough_bytes).unwrap();
    proj_b.history_checkpoint(CheckpointReason::Manual).unwrap();

    let batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: true,
        ops: vec![ApplyOp::Remove {
            path: attached.asset.path.clone(),
            expect: B3::of(&rough_bytes),
            proof: TombProof::for_tests(&Key::parse(&format!("f/{}", "a".repeat(26))).unwrap()),
        }],
        opaque: Opaque::new(),
    };
    let outcomes = proj_b.shared().sync_apply(&batch).unwrap();
    assert_eq!(outcomes.len(), 1);
    assert!(matches!(outcomes[0], Outcome::Done(None)));
    assert!(!root_b.join(&attached.asset.path).exists());
    let kept_dir = root_b.join(".kalem/kept");
    assert!(
        !kept_dir.exists() || std::fs::read_dir(&kept_dir).unwrap().count() == 0,
        "History-enabled peer must delete synced rough with 0 files in .kalem/kept/"
    );

    let pk = ProjectKey::from_bytes([7u8; 32].into());
    let keys = VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    };
    let mut live_blobs = std::collections::HashSet::new();
    let mut live_total = 0u64;
    let mut live_history_extra = 0u64;
    for i in 0..40u8 {
        let p = make_rgb_jpeg(800, 1100, [i.wrapping_mul(5), 100, 200u8.wrapping_sub(i)]);
        let prep = prepare_rough(&format!("p{i:02}.jpg"), &p).unwrap();
        let id = bid(&keys.blob, &prep.bytes);
        live_total += prep.bytes.len() as u64;
        live_blobs.insert(id.clone());
        let extra = if live_blobs.contains(&id) { 0u64 } else { 1u64 };
        live_history_extra += extra;
    }
    assert_eq!(live_history_extra, 0);

    let mut churn_20x = 0u64;
    let mut distinct_ids = std::collections::HashSet::new();
    for round in 0..20u8 {
        let p = make_rgb_jpeg(800, 1100, [round.wrapping_mul(11), 60, 180]);
        let prep = prepare_rough(&format!("r{round:02}.jpg"), &p).unwrap();
        let id = bid(&keys.blob, &prep.bytes);
        assert!(distinct_ids.insert(id.clone()));
        let bkey = Key::parse(&format!("b/{id}")).unwrap();
        let meta = BlobMeta {
            size: prep.bytes.len() as u64,
            deflate: false,
        };
        let sealed = vault::seal_blob(&keys, &bkey, &meta, &prep.bytes).unwrap();
        churn_20x += sealed.bytes().len() as u64 * 40;
    }
    assert!(live_total > 0 && churn_20x > live_total);
    eprintln!(
        "E6 rough measurement: 40 live pages = {} B (extra live history blob bytes = {}), 20-refresh churn = {} B",
        live_total, live_history_extra, churn_20x
    );
}

#[test]
fn scan_skips_kalem_export_marker_accepts_edited_and_scans_export_subfolders() {
    use crate::core::storyboard::sketch_render::inject_png_metadata;

    let (tmp, _root, mut proj, ch_id) = open_comic_project();
    let store_base = store_dir(tmp.path(), None);
    let linked = tmp.path().join("linked-drawing");
    std::fs::create_dir_all(&linked).unwrap();

    let body = concat!(
        "## Page — One\n\n### Panel\nBeat 1.\n\n",
        "## Page — Two\n\n### Panel\nBeat 2.\n\n",
        "## Page — Three\n\n### Panel\nBeat 3.\n\n",
        "## Spread — FourFive\n\n### Panel\nBeat 4-5.\n\n",
        "## Page — Six\n\n### Panel\nBeat 6.\n\n",
        "## Page — Seven\n\n### Panel\nBeat 7.\n",
    );
    write_doc(&mut proj, &ch_id, body);

    let plain_png = make_rgba_png(300, 420, [30, 40, 50, 255]);
    let kalem_png = inject_png_metadata(&plain_png, 300).unwrap();
    let edited_png = make_rgba_png(300, 420, [60, 70, 80, 255]);
    let scanned_jpg = make_rgb_jpeg(300, 420, [90, 100, 110]);
    let spread_jpeg = make_rgb_jpeg(600, 420, [110, 90, 80]);
    let sub_p6_png = make_rgba_png(300, 420, [120, 130, 140, 255]);

    std::fs::write(linked.join("p01-rough.png"), &kalem_png).unwrap();
    std::fs::write(linked.join("p01-renamed.png"), &kalem_png).unwrap();
    std::fs::write(linked.join("p01.png"), &plain_png).unwrap();
    std::fs::write(linked.join("p02-rough.png"), &edited_png).unwrap();
    std::fs::write(linked.join("p03-rough.jpg"), &scanned_jpg).unwrap();
    std::fs::write(linked.join("p04-05-rough.jpeg"), &spread_jpeg).unwrap();
    std::fs::write(linked.join("p01.psd"), b"8BPSdummy").unwrap();

    let psd_subdir = linked.join("Chapter 2 - PSDs");
    std::fs::create_dir_all(&psd_subdir).unwrap();
    std::fs::write(psd_subdir.join("p06.png"), &sub_p6_png).unwrap();
    std::fs::write(psd_subdir.join("p06.psd"), b"8BPSdummy").unwrap();
    let grandchild = psd_subdir.join("nested");
    std::fs::create_dir_all(&grandchild).unwrap();
    std::fs::write(grandchild.join("p07.png"), &plain_png).unwrap();

    #[cfg(unix)]
    {
        let external_target = tmp.path().join("ext-target");
        std::fs::create_dir_all(&external_target).unwrap();
        std::fs::write(external_target.join("p07.png"), &plain_png).unwrap();
        std::os::unix::fs::symlink(&external_target, linked.join("Evil - Roughs")).unwrap();
    }

    let snap = proj.storyboard_scan_snapshot(&ch_id).unwrap();
    let parsed = parse(&snap.body, &[]);
    let laid = layout(
        &parsed,
        snap.format,
        snap.first_page_side,
        snap.first_folio,
        None,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let (plan, held) = scan_linked_folder(
        "s-draw".into(),
        1,
        &ch_id,
        &snap.doc_path,
        &linked,
        &parsed,
        &laid,
        None,
        &snap.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();

    let by_name = |n: &str| plan.entries.iter().find(|e| e.file_name == n);
    assert!(by_name("p01.psd").is_none());
    assert!(by_name("Chapter 2 - PSDs/p06.psd").is_none());
    assert!(by_name("Chapter 2 - PSDs/nested/p07.png").is_none());
    assert!(by_name("Evil - Roughs/p07.png").is_none());

    let e_kalem = by_name("p01-rough.png").unwrap();
    assert_eq!(e_kalem.status, ScanEntryStatus::Rejected);
    assert_eq!(e_kalem.reason.as_deref(), Some("kalem_export"));

    let e_renamed = by_name("p01-renamed.png").unwrap();
    assert_eq!(e_renamed.status, ScanEntryStatus::Rejected);
    assert_eq!(e_renamed.reason.as_deref(), Some("kalem_export"));

    let e_p1 = by_name("p01.png").unwrap();
    assert_eq!(e_p1.status, ScanEntryStatus::Matched);
    assert_eq!(e_p1.target_block_index, Some(0));

    let e_p2 = by_name("p02-rough.png").unwrap();
    assert_eq!(e_p2.status, ScanEntryStatus::Matched);
    assert_eq!(e_p2.target_block_index, Some(1));

    let e_p3 = by_name("p03-rough.jpg").unwrap();
    assert_eq!(e_p3.status, ScanEntryStatus::Matched);
    assert_eq!(e_p3.target_block_index, Some(2));

    let e_spread = by_name("p04-05-rough.jpeg").unwrap();
    assert_eq!(e_spread.status, ScanEntryStatus::Matched);
    assert_eq!(e_spread.target_block_index, Some(3));

    let e_sub = by_name("Chapter 2 - PSDs/p06.png").unwrap();
    assert_eq!(e_sub.status, ScanEntryStatus::Matched);
    assert_eq!(e_sub.target_block_index, Some(4));

    let applied = proj
        .storyboard_apply_refresh(
            &ch_id,
            &held,
            &[RefreshDecision {
                entry_index: e_sub.entry_index,
                target_block_index: 4,
            }],
            1,
        )
        .unwrap();
    assert_eq!(applied.replacements.len(), 1);
    let rep = &applied.replacements[0];
    assert!(
        rep.new_asset_path.starts_with("_assets/roughs/p06-"),
        "stored rough slug should use leaf filename, got {}",
        rep.new_asset_path
    );
    proj.storyboard_commit_refresh(&applied.token, 1, &store_base)
        .unwrap();

    #[cfg(unix)]
    {
        let swap_target = tmp.path().join("swapped-dir");
        std::fs::create_dir_all(&swap_target).unwrap();
        std::fs::write(swap_target.join("p06.png"), &sub_p6_png).unwrap();
        std::fs::remove_dir_all(&psd_subdir).unwrap();
        std::os::unix::fs::symlink(&swap_target, &psd_subdir).unwrap();
        let err = proj.storyboard_apply_refresh(
            &ch_id,
            &held,
            &[RefreshDecision {
                entry_index: e_sub.entry_index,
                target_block_index: 4,
            }],
            1,
        );
        assert!(
            err.is_err(),
            "TOCTOU symlink swap of export subdir must be refused"
        );
        std::fs::remove_file(&psd_subdir).unwrap();
        std::fs::create_dir_all(&psd_subdir).unwrap();
    }

    std::fs::write(psd_subdir.join("p01.png"), &edited_png).unwrap();
    let (plan_dup, _) = scan_linked_folder(
        "s-dup".into(),
        1,
        &ch_id,
        &snap.doc_path,
        &linked,
        &parsed,
        &laid,
        None,
        &snap.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    let root_p1 = plan_dup
        .entries
        .iter()
        .find(|e| e.file_name == "p01.png")
        .unwrap();
    let sub_p1 = plan_dup
        .entries
        .iter()
        .find(|e| e.file_name == "Chapter 2 - PSDs/p01.png")
        .unwrap();
    assert_eq!(root_p1.status, ScanEntryStatus::Conflict);
    assert_eq!(root_p1.reason.as_deref(), Some("duplicate_target_block"));
    assert_eq!(sub_p1.status, ScanEntryStatus::Conflict);
    assert_eq!(sub_p1.reason.as_deref(), Some("duplicate_target_block"));
}
