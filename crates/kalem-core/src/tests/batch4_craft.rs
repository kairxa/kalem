use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::cuttings::{CuttingCreateRequest, CuttingKind, parse_cutting_file};
use crate::footnotes::{
    cm_utf16_to_body_byte, disambiguate_footnotes_for_merge, normalize_footnote_label,
    parse_footnotes, split_body_with_footnotes, validate_split_offset,
};
use crate::fs::StdFs;
use crate::import;
use crate::model::{
    CheckpointReason, Collection, CollectionKind, ImportIssueKind, ImportKind, Ink,
    MergeCompileChoice, MergeSeparator, MetaPatch, NodeKind,
};
use crate::project::backup::{export_project_zip, import_project_zip, validate_backup_zip};
use crate::watch::CoreEvent;

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cur = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cur);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
    }
    cur.into_inner()
}

fn fresh_project_with_history() -> (TempDir, TempDir, Project) {
    let dir = TempDir::new().unwrap();
    let hist = TempDir::new().unwrap();
    let mut p = Project::create(dir.path(), "Craft Novel").unwrap();
    with_history(&mut p, hist.path());
    (dir, hist, p)
}

#[test]
fn footnotes_parity_unicode_cycles_unresolved_both_orders_and_critic() {
    assert_eq!(normalize_footnote_label("  Note  A "), "note a");
    assert_eq!(normalize_footnote_label("CAFÉ"), "café");

    let dup = "Alpha[^A] and[^a].\n\n[^A]: first\n\n[^a]: second\n";
    let err = parse_footnotes(dup).unwrap_err();
    assert!(err.to_string().contains("ambiguous_duplicate_footnotes"));

    let with_critic_and_code = "Real[^1] and `[^fake]` and {>>[^comment]<<} and {--[^del]--}.\n```\n[^fence]\n[^fence]: no\n```\n\n[^1]: Real note.\n";
    let parsed = parse_footnotes(with_critic_and_code).unwrap();
    assert_eq!(parsed.defs.len(), 1);
    assert_eq!(parsed.refs.len(), 1);
    assert!(parsed.unresolved_refs.is_empty());

    let cyclic = "Part one.\n\nPart two[^1].\n\n[^1]: Calls[^2].\n[^2]: Back[^1].\n";
    let split_at = cyclic.find("Part two").unwrap();
    let (p1, p2) = split_body_with_footnotes(cyclic, split_at).unwrap();
    assert!(!p1.contains("[^1]:"));
    assert!(p2.contains("[^1]: Calls[^2]."));
    assert!(p2.contains("[^2]: Back[^1]."));

    let (merged_ab, renamed_ab) = disambiguate_footnotes_for_merge(&[
        "First[^x].\n\n[^x]: Defined in zero.\n".to_string(),
        "Second literal[^x].\n".to_string(),
    ])
    .unwrap();
    assert_eq!(renamed_ab, 1);
    assert!(merged_ab[0].contains("[^x-2]: Defined in zero."));
    assert!(merged_ab[1].contains("literal[^x]."));

    let (merged_ba, renamed_ba) = disambiguate_footnotes_for_merge(&[
        "First literal[^x].\n".to_string(),
        "Second[^x].\n\n[^x]: Defined in one.\n".to_string(),
    ])
    .unwrap();
    assert_eq!(renamed_ba, 1);
    assert!(merged_ba[0].contains("literal[^x]."));
    assert!(merged_ba[1].contains("[^x-2]: Defined in one."));

    let (merged_occ, _) = disambiguate_footnotes_for_merge(&[
        "A[^1] and[^1-2].\n\n[^1]: One.\n[^1-2]: Occupied.\n".to_string(),
        "B[^1].\n\n[^1]: Second.\n".to_string(),
    ])
    .unwrap();
    assert!(merged_occ[1].contains("[^1-3]: Second."));
}

#[test]
fn split_utf16_crlf_astral_and_markup_refusals() {
    let body = "Hello \u{1F3EE} world.\r\n\r\nSecond paragraph.\r\n";
    let cm_offset = "Hello \u{1F3EE} world.\n\n".encode_utf16().count() as u32;
    let byte = cm_utf16_to_body_byte(body, cm_offset).unwrap();
    assert_eq!(&body[byte..], "Second paragraph.\r\n");

    let astral_mid = "Hello ".encode_utf16().count() as u32 + 1;
    assert!(cm_utf16_to_body_byte(body, astral_mid).is_err());

    let anchored = "Before {==highlighted==}{>>comment<<} after.\n\nNext.\n";
    let between = anchored.find("{>>").unwrap();
    assert!(
        validate_split_offset(anchored, between)
            .unwrap_err()
            .to_string()
            .contains("split_inside_critic_markup")
    );

    let in_heading = "# Chapter Heading\n\nBody.\n";
    assert!(
        validate_split_offset(in_heading, 5)
            .unwrap_err()
            .to_string()
            .contains("split_inside_markup")
    );

    let def_only_tail = "Only prose[^1].\n\n[^1]: Footnote at bottom.\n";
    let before_def = def_only_tail.find("[^1]:").unwrap();
    assert!(
        split_body_with_footnotes(def_only_tail, before_def)
            .unwrap_err()
            .to_string()
            .contains("split_empty_half")
    );
}

#[test]
fn scene_split_metadata_history_undo_and_stale_refusal() {
    let (_dir, _hist, mut p) = fresh_project_with_history();
    let ms = p.binder_tree().unwrap().manuscript.id.clone();
    let created = p
        .node_create(&ms, NodeKind::Doc, "Opening", None, None)
        .unwrap();
    let id = created.id;

    let mut meta_map = BTreeMap::new();
    meta_map.insert("beat".to_string(), Some(serde_json::json!("hook")));
    meta_map.insert("target".to_string(), Some(serde_json::json!("custom-str")));
    meta_map.insert("pov".to_string(), Some(serde_json::json!("Mara")));
    p.doc_set_meta(
        &id,
        &MetaPatch {
            status: Some(Some("draft".to_string())),
            label: Some(Some("scene".to_string())),
            target: Some(Some(1500)),
            author_note_before: Some(Some("Before note".to_string())),
            author_note_after: Some(Some("After note".to_string())),
            meta: Some(meta_map),
            ..Default::default()
        },
    )
    .unwrap();

    let initial_body = "First half[^1].\n\n* * *\n\nSecond half[^2].\n\n[^1]: One.\n[^2]: Two.\n";
    let cur = p.doc_read(&id).unwrap();
    p.doc_write(&id, initial_body, &cur.hash).unwrap();
    let after_write = p.doc_read(&id).unwrap();
    let split_utf16 = "First half[^1].\n\n".encode_utf16().count() as u32;
    let inst = p.open_instance();

    let stale = p.scene_split(&inst, &id, split_utf16, "Part Two", "wrong-hash", None);
    assert!(stale.is_err());

    let res = p
        .scene_split(&inst, &id, split_utf16, "Part Two", &after_write.hash, None)
        .unwrap();
    assert!(res.original_body.contains("First half[^1]."));
    assert!(res.original_body.contains("[^1]: One."));
    assert!(!res.original_body.contains("Second half"));
    assert!(res.new_body.contains("Second half[^2]."));
    assert!(res.new_body.contains("[^2]: Two."));
    assert!(!res.new_body.contains("* * *"));

    let orig_doc = p.doc_read(&id).unwrap();
    let new_doc = p.doc_read(&res.new_node.id).unwrap();
    assert_eq!(orig_doc.meta.target, Some(1500));
    assert_eq!(new_doc.meta.target, None);
    assert_eq!(
        orig_doc.meta.author_note_before.as_deref(),
        Some("Before note")
    );
    assert_eq!(orig_doc.meta.author_note_after, None);
    assert_eq!(new_doc.meta.author_note_before, None);
    assert_eq!(
        new_doc.meta.author_note_after.as_deref(),
        Some("After note")
    );
    assert_eq!(
        orig_doc.meta.meta.get("beat"),
        Some(&serde_json::json!("hook"))
    );
    assert_eq!(new_doc.meta.meta.get("beat"), None);
    assert_eq!(
        new_doc.meta.meta.get("target"),
        Some(&serde_json::json!("custom-str"))
    );

    let versions = p.history_list(None).unwrap();
    assert!(
        versions
            .iter()
            .any(|v| v.reason == Some(CheckpointReason::SceneSplit))
    );

    let token = res.undo_token.clone().unwrap();
    let undone = p.scene_undo_last(&inst, &token).unwrap();
    assert_eq!(undone.bodies.len(), 1);
    assert_eq!(p.doc_read(&id).unwrap().body, initial_body);
    assert!(p.doc_read(&res.new_node.id).is_err());

    let cur2 = p.doc_read(&id).unwrap();
    let res2 = p
        .scene_split(&inst, &id, split_utf16, "Part Two B", &cur2.hash, None)
        .unwrap();
    let token2 = res2.undo_token.unwrap();
    let after_split = p.doc_read(&id).unwrap();
    p.doc_write(&id, "Edited after split.\n", &after_split.hash)
        .unwrap();
    let err = p.scene_undo_last(&inst, &token2).unwrap_err();
    assert!(err.to_string().contains("scene_changed_since_operation"));
}

#[test]
fn scenes_merge_mixed_compile_folder_excluded_collections_and_undo() {
    let (_dir, _hist, mut p) = fresh_project_with_history();
    let ms = p.binder_tree().unwrap().manuscript.id.clone();
    let folder = p
        .node_create(&ms, NodeKind::Folder, "Act I", None, None)
        .unwrap()
        .id;
    let s1 = p
        .node_create(&folder, NodeKind::Doc, "One", None, None)
        .unwrap()
        .id;
    let s2 = p
        .node_create(&folder, NodeKind::Doc, "Two", None, None)
        .unwrap()
        .id;
    let h1 = p.doc_read(&s1).unwrap().hash;
    let h2 = p.doc_read(&s2).unwrap().hash;
    p.doc_write(&s1, "Alpha[^1].\n\n[^1]: Note A.\n", &h1)
        .unwrap();
    p.doc_write(&s2, "Beta[^1].\n\n[^1]: Note B.\n", &h2)
        .unwrap();

    p.doc_set_meta(
        &folder,
        &MetaPatch {
            compile: Some(Some(false)),
            ..Default::default()
        },
    )
    .unwrap();
    let s3 = p
        .node_create(&ms, NodeKind::Doc, "Three", None, None)
        .unwrap()
        .id;
    let h3 = p.doc_read(&s3).unwrap().hash;
    p.doc_write(&s3, "Gamma.\n", &h3).unwrap();

    let prev = p.scenes_merge_preview(&[s3.clone(), s1.clone()]).unwrap();
    assert!(prev.mixed_compile);
    assert!(prev.target_folder_excluded);
    let inst = p.open_instance();
    let bh: BTreeMap<String, String> = prev
        .items
        .iter()
        .map(|i| (i.id.clone(), i.body_hash.clone()))
        .collect();
    let fh: BTreeMap<String, String> = prev
        .items
        .iter()
        .map(|i| (i.id.clone(), i.file_hash.clone()))
        .collect();

    assert!(
        p.scenes_merge(
            &inst,
            &prev.ordered_ids,
            MergeSeparator::BlankLine,
            None,
            &bh,
            &fh
        )
        .unwrap_err()
        .to_string()
        .contains("merge_mixed_compile")
    );
    assert!(
        p.scenes_merge(
            &inst,
            &prev.ordered_ids,
            MergeSeparator::BlankLine,
            Some(MergeCompileChoice::Include),
            &bh,
            &fh
        )
        .unwrap_err()
        .to_string()
        .contains("merge_target_folder_excluded")
    );

    p.doc_set_meta(
        &folder,
        &MetaPatch {
            compile: Some(None),
            ..Default::default()
        },
    )
    .unwrap();
    let saved_col = p
        .collection_save(&Collection {
            id: String::new(),
            name: "Arc".to_string(),
            kind: CollectionKind::Manual,
            color: Ink::Ai,
            items: vec![s2.clone(), s3.clone()],
            query: None,
        })
        .unwrap();

    let prev2 = p.scenes_merge_preview(&[s2.clone(), s1.clone()]).unwrap();
    assert_eq!(prev2.ordered_ids, vec![s1.clone(), s2.clone()]);
    let bh2: BTreeMap<String, String> = prev2
        .items
        .iter()
        .map(|i| (i.id.clone(), i.body_hash.clone()))
        .collect();
    let fh2: BTreeMap<String, String> = prev2
        .items
        .iter()
        .map(|i| (i.id.clone(), i.file_hash.clone()))
        .collect();

    let seen_events = Arc::new(AtomicUsize::new(0));
    let seen_c = Arc::clone(&seen_events);
    p.set_sink(Arc::new(move |_ev: CoreEvent| {
        seen_c.fetch_add(1, Ordering::SeqCst);
    }));

    let merged = p
        .scenes_merge(
            &inst,
            &prev2.ordered_ids,
            MergeSeparator::SceneBreak,
            None,
            &bh2,
            &fh2,
        )
        .unwrap();
    assert_eq!(merged.target_id, s1);
    assert_eq!(merged.trashed_ids, vec![s2.clone()]);
    assert!(merged.target_body.contains("* * *"));
    assert!(merged.target_body.contains("[^1-2]: Note B."));
    assert!(seen_events.load(Ordering::SeqCst) > 0);

    let cols = p.collections_list().unwrap();
    let arc_col = cols.into_iter().find(|c| c.id == saved_col.id).unwrap();
    assert_eq!(arc_col.items, vec![s1.clone(), s3.clone()]);

    let versions = p.history_list(None).unwrap();
    assert!(
        versions
            .iter()
            .any(|v| v.reason == Some(CheckpointReason::SceneMerge))
    );

    let token = merged.undo_token.unwrap();
    p.scene_undo_last(&inst, &token).unwrap();
    assert!(p.doc_read(&s1).unwrap().body.contains("Alpha[^1]."));
    assert!(!p.doc_read(&s1).unwrap().body.contains("Beta"));
    assert!(p.doc_read(&s2).unwrap().body.contains("Beta[^1]."));
}

#[test]
fn cuttings_yaml_limits_quotas_backup_and_history_isolation() {
    let (_dir, _hist, p) = fresh_project_with_history();
    let inst = p.open_instance();

    assert!(parse_cutting_file("cut_a1b2c3d4", b"---\nid: &a cut_a1b2c3d4\nkind: cutting\ntitle: X\ncreated_at: 2026-12-30T00:00:00Z\n---\nhi\n").is_err());
    assert!(parse_cutting_file("cut_a1b2c3d4", b"---\nid: cut_a1b2c3d4\nid: cut_a1b2c3d4\nkind: cutting\ntitle: X\ncreated_at: 2026-12-30T00:00:00Z\n---\nhi\n").is_err());

    let oversized = "x".repeat(512 * 1024);
    assert!(
        p.cutting_create(
            &inst,
            CuttingCreateRequest {
                kind: CuttingKind::Cutting,
                title: Some("Too big".to_string()),
                body: oversized,
                source_scene_id: None,
                source_title: None,
            }
        )
        .is_err()
    );

    let created = p
        .cutting_create(
            &inst,
            CuttingCreateRequest {
                kind: CuttingKind::Cutting,
                title: Some("Spare line".to_string()),
                body: "A quiet spare paragraph.\n".to_string(),
                source_scene_id: None,
                source_title: None,
            },
        )
        .unwrap();
    let renamed = p
        .cutting_rename(&inst, &created.id, "Better title")
        .unwrap();
    assert_eq!(renamed.title, "Better title");

    let deleted = p.cutting_delete(&inst, &created.id).unwrap();
    assert_eq!(deleted.item.id, created.id);
    assert!(p.cutting_read(&created.id).is_err());
    let restored = p.cutting_restore(&inst, deleted).unwrap();
    assert_eq!(restored.id, created.id);
    assert_eq!(restored.title, "Better title");

    let snap = p.history_snapshot(Some("With cutting")).unwrap();
    let changed = p.history_changes(&snap.id).unwrap();
    assert!(!changed.iter().any(|c| c.id.starts_with("cut_")));

    #[cfg(unix)]
    {
        let evil = p.root().join("cuttings/cut_deadbeef.md");
        std::os::unix::fs::symlink(p.root().join("kalem.yaml"), &evil).unwrap();
        let listed = p.cuttings_list().unwrap();
        assert_eq!(listed.items.len(), 1);
        assert!(listed.skipped_invalid >= 1);
        std::fs::remove_file(&evil).unwrap();
    }

    let zip_dir = TempDir::new().unwrap();
    let zip_path = zip_dir.path().join("book.zip");
    export_project_zip(&p.root(), &zip_path).unwrap();
    validate_backup_zip(&zip_path).unwrap();
    let staging = TempDir::new().unwrap();
    let restored_root = TempDir::new().unwrap();
    let dest = import_project_zip(&zip_path, staging.path(), restored_root.path(), |_| {
        Ok(false)
    })
    .unwrap();
    let p2 = Project::open(&dest).unwrap();
    let listed2 = p2.cuttings_list().unwrap();
    assert_eq!(listed2.items.len(), 1);
    assert_eq!(listed2.items[0].id, created.id);

    let bad_zip_path = zip_dir.path().join("evil.zip");
    let bad_zip = make_zip(&[
        (
            "kalem.yaml",
            b"format: 1\nid: p1234567\ntitle: Evil\nlang: en\n",
        ),
        (
            "cuttings/cut_a1b2c3d4.md",
            b"---\nid: cut_wrong99\nkind: cutting\ntitle: Bad\ncreated_at: 2026-12-30T00:00:00Z\n---\nbody\n",
        ),
    ]);
    std::fs::write(&bad_zip_path, bad_zip).unwrap();
    assert!(validate_backup_zip(&bad_zip_path).is_err());
}

#[cfg(feature = "sync")]
#[test]
fn cuttings_sync_scope_and_overflow_preservation() {
    use kalem_sync_engine::paths::never_sync;

    let dir = TempDir::new().unwrap();
    let p = Project::create(dir.path(), "Sync Cuttings").unwrap();
    let inst = p.open_instance();

    let c1 = p
        .cutting_create(
            &inst,
            CuttingCreateRequest {
                kind: CuttingKind::Cutting,
                title: Some("Device A".to_string()),
                body: "From A\n".to_string(),
                source_scene_id: None,
                source_title: None,
            },
        )
        .unwrap();
    let rel_a = format!("cuttings/{}.md", c1.id);
    assert!(!never_sync(&rel_a));

    for i in 0..500usize {
        let id = format!("cut_{i:08x}");
        let raw = format!(
            "---\nid: {id}\nkind: cutting\ntitle: Synced {i}\ncreated_at: \"2026-12-30T00:00:00Z\"\n---\nBody {i}\n"
        );
        std::fs::write(p.root().join(format!("cuttings/{id}.md")), raw).unwrap();
    }
    let listed = p.cuttings_list().unwrap();
    assert_eq!(listed.items.len(), 501);
    assert!(listed.quota_exceeded);
    assert!(
        p.cutting_create(
            &inst,
            CuttingCreateRequest {
                kind: CuttingKind::Cutting,
                title: Some("Over limit".to_string()),
                body: "Refused\n".to_string(),
                source_scene_id: None,
                source_title: None,
            },
        )
        .is_err()
    );
}

#[test]
fn scrivener3_deep_import_targets_labels_collections_custom_meta_and_snapshots() {
    let src_tmp = TempDir::new().unwrap();
    let scriv = src_tmp.path().join("RichNovel.scriv");
    let data = scriv.join("Files/Data");
    let snaps = scriv.join("Snapshots/UUID-SCENE-1.snapshots");
    std::fs::create_dir_all(data.join("UUID-SCENE-1")).unwrap();
    std::fs::create_dir_all(data.join("UUID-CHILD-2")).unwrap();
    std::fs::create_dir_all(&snaps).unwrap();

    let scrivx = r#"<?xml version="1.0" encoding="UTF-8"?>
<ScrivenerProject Identifier="TEST-SCRIV-3" Version="2.0">
  <Binder>
    <BinderItem UUID="UUID-DRAFT" Type="DraftFolder">
      <Title>Draft</Title>
      <Children>
        <BinderItem UUID="UUID-SCENE-1" Type="Text">
          <Title>Opening Scene</Title>
          <MetaData>
            <LabelID>1</LabelID>
            <CustomMetaData>
              <MetaDataItem><FieldID>POV</FieldID><Value>Mara</Value></MetaDataItem>
              <MetaDataItem><FieldID>beat</FieldID><Value>opening-beat</Value></MetaDataItem>
              <MetaDataItem><FieldID>mood</FieldID><Value>Tense</Value></MetaDataItem>
            </CustomMetaData>
          </MetaData>
          <Children>
            <BinderItem UUID="UUID-CHILD-2" Type="Text">
              <Title>Sub Scene</Title>
            </BinderItem>
          </Children>
        </BinderItem>
      </Children>
    </BinderItem>
  </Binder>
  <LabelSettings>
    <Labels>
      <Label ID="1" Color="0.90 0.25 0.20">Scene</Label>
      <Label ID="2" Color="0.20 0.45 0.85">Flashback</Label>
    </Labels>
  </LabelSettings>
  <ProjectTargets>
    <DraftTarget Type="Words">80000</DraftTarget>
    <SessionTarget Type="Characters">5000</SessionTarget>
  </ProjectTargets>
  <Collections>
    <Collection Type="Arbitrary" ID="C1">
      <Title>Key Scenes</Title>
      <BinderUUIDs>
        <BinderUUID>UUID-SCENE-1</BinderUUID>
        <BinderUUID>UUID-CHILD-2</BinderUUID>
      </BinderUUIDs>
    </Collection>
    <Collection Type="Search" ID="C2">
      <Title>Draft Search</Title>
    </Collection>
  </Collections>
  <CustomMetaDataSettings>
    <MetaDataField ID="POV" Type="Text"><Title>POV</Title></MetaDataField>
    <MetaDataField ID="beat" Type="Text"><Title>Beat</Title></MetaDataField>
    <MetaDataField ID="mood" Type="List"><Title>Mood</Title><ListOptions><Option>Calm</Option><Option>Tense</Option></ListOptions></MetaDataField>
  </CustomMetaDataSettings>
</ScrivenerProject>"#;

    std::fs::write(scriv.join("RichNovel.scrivx"), scrivx).unwrap();
    std::fs::write(
        data.join("UUID-SCENE-1/content.rtf"),
        r"{\rtf1\ansi Main scene text.}",
    )
    .unwrap();
    std::fs::write(
        data.join("UUID-CHILD-2/content.rtf"),
        r"{\rtf1\ansi Sub scene text.}",
    )
    .unwrap();
    std::fs::write(
        snaps.join("index.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Snapshots Version="1.0">
  <Snapshot><Title>Older Draft</Title><Date>2026-01-01 10:00:00 +0000</Date></Snapshot>
  <Snapshot><Title>Newer Draft</Title><Date>2026-02-01 10:00:00 +0000</Date></Snapshot>
</Snapshots>"#,
    )
    .unwrap();
    std::fs::write(
        snaps.join("2026-01-01-10-00-00+0000.rtf"),
        r"{\rtf1\ansi Older snapshot prose.}",
    )
    .unwrap();
    std::fs::write(
        snaps.join("2026-02-01-10-00-00+0000.rtf"),
        r"{\rtf1\ansi Newer snapshot prose.}",
    )
    .unwrap();

    let dest_tmp = TempDir::new().unwrap();
    let dest = dest_tmp.path().join("RichNovel");
    let report = import::import(
        Arc::new(StdFs),
        ImportKind::Scrivener,
        &scriv,
        &dest,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap();

    assert_eq!(report.collections, 1);
    assert_eq!(report.custom_fields, 3);
    assert_eq!(report.snapshots, 2);
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.kind == ImportIssueKind::Unsupported && i.item == "session_target_unit")
    );
    assert!(report.issues.iter().any(|i| {
        i.kind == ImportIssueKind::Unsupported && i.item == "saved_search_collections"
    }));

    let p = Project::open(&dest).unwrap();
    let info = p.snapshot().unwrap().project;
    assert_eq!(info.targets.project, Some(80000));
    assert_eq!(info.targets.session, None);
    let scene_label = info.labels.iter().find(|l| l.id == "scene").unwrap();
    assert_eq!(scene_label.color, Ink::Shu);

    let cols = p.collections_list().unwrap();
    assert_eq!(cols.len(), 1);
    assert_eq!(cols[0].name, "Key Scenes");
    assert_eq!(cols[0].kind, CollectionKind::Manual);
    assert_eq!(cols[0].items.len(), 2);

    let tree = p.binder_tree().unwrap();
    let openings: Vec<_> = tree
        .manuscript
        .children
        .iter()
        .flat_map(|c| c.children.iter())
        .collect();
    let first_scene = p.doc_read(&openings[0].id).unwrap();
    assert_eq!(
        first_scene.meta.meta.get("scriv_pov"),
        Some(&serde_json::json!("Mara"))
    );
    assert_eq!(
        first_scene.meta.meta.get("scriv_beat"),
        Some(&serde_json::json!("opening-beat"))
    );
    assert_eq!(
        first_scene.meta.meta.get("mood"),
        Some(&serde_json::json!("Tense"))
    );

    let cuts = p.cuttings_list().unwrap();
    assert_eq!(cuts.items.len(), 2);
    assert!(
        cuts.items
            .iter()
            .all(|c| c.kind == CuttingKind::ScrivenerVersion)
    );
    assert!(p.assets_list().unwrap().is_empty());
}

#[test]
fn shared_footnote_parity_fixture_matches_rust() {
    let raw = include_str!("../../../../src-tauri/tests/fixtures/contract/footnote-parity.json");
    let v: serde_json::Value = serde_json::from_str(raw).unwrap();
    for pair in v["normalize_cases"].as_array().unwrap() {
        let arr = pair.as_array().unwrap();
        let input = arr[0].as_str().unwrap();
        let expected = arr[1].as_str().unwrap();
        assert_eq!(normalize_footnote_label(input), expected, "input={input}");
    }
    for case in v["merge_cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let bodies: Vec<String> = case["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_owned())
            .collect();
        let (out, renamed) = disambiguate_footnotes_for_merge(&bodies).unwrap();
        assert_eq!(
            renamed as u64,
            case["expect_renamed"].as_u64().unwrap(),
            "case={name}"
        );
        if let Some(needles) = case
            .get("expect_scene0_contains")
            .and_then(|x| x.as_array())
        {
            for n in needles {
                assert!(out[0].contains(n.as_str().unwrap()), "case={name}");
            }
        }
        if let Some(needles) = case
            .get("expect_scene1_contains")
            .and_then(|x| x.as_array())
        {
            for n in needles {
                assert!(out[1].contains(n.as_str().unwrap()), "case={name}");
            }
        }
    }
}

#[test]
fn cutting_body_is_byte_exact_across_create_rename_delete_and_restore() {
    let dir = TempDir::new().unwrap();
    let p = Project::create(dir.path(), "Exact Cutting").unwrap();
    let inst = p.open_instance();
    let exact_body = "First line without trailing newline\nSecond line";
    let created = p
        .cutting_create(
            &inst,
            CuttingCreateRequest {
                kind: CuttingKind::Cutting,
                title: Some("Exact".to_string()),
                body: exact_body.to_string(),
                source_scene_id: None,
                source_title: None,
            },
        )
        .unwrap();
    assert!(!created.durability_warning);
    assert_eq!(p.cutting_read(&created.id).unwrap().body, exact_body);

    for i in 1..=3 {
        let r = p
            .cutting_rename(&inst, &created.id, &format!("Renamed {i}"))
            .unwrap();
        assert_eq!(r.title, format!("Renamed {i}"));
        assert_eq!(p.cutting_read(&created.id).unwrap().body, exact_body);
    }

    let deleted = p.cutting_delete(&inst, &created.id).unwrap();
    assert_eq!(deleted.body, exact_body);
    let restored = p.cutting_restore(&inst, deleted).unwrap();
    assert_eq!(restored.id, created.id);
    assert_eq!(p.cutting_read(&created.id).unwrap().body, exact_body);
}

#[test]
fn reentrant_history_callback_does_not_deadlock_and_undo_reports_partial_failure() {
    let (_d, _h, mut p) = fresh_project_with_history();
    let shared_cb = p.shared();
    let callbacks = Arc::new(AtomicUsize::new(0));
    let cb_count = callbacks.clone();
    p.set_sink(Arc::new(move |ev| {
        if matches!(ev, CoreEvent::Committed(_)) {
            let st = shared_cb.history_status().unwrap();
            assert!(st.enabled);
            cb_count.fetch_add(1, Ordering::SeqCst);
        }
    }));

    let inst = p.open_instance();
    let tree = p.binder_tree().unwrap();
    let ch = p
        .node_create(&tree.manuscript.id, NodeKind::Folder, "Ch 1", None, None)
        .unwrap();
    let s1 = p
        .node_create(&ch.id, NodeKind::Doc, "One", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    let body = "Alpha para.\n\nBeta para.\n";
    let _ = p.doc_write(&s1.id, body, &h1).unwrap();
    let w_hash = p.doc_read(&s1.id).unwrap().hash;
    let offset = body.find("Beta").unwrap() as u32;

    let split = p
        .scene_split(&inst, &s1.id, offset, "Two", &w_hash, None)
        .unwrap();
    assert!(callbacks.load(Ordering::SeqCst) >= 1);

    let child_abs = p.root().join(&split.new_node.path);
    let mut modified = std::fs::read_to_string(&child_abs).unwrap();
    modified.push_str("\nEdited externally.\n");
    std::fs::write(&child_abs, modified).unwrap();
    let tok = split.undo_token.unwrap();
    assert!(p.scene_undo_last(&inst, &tok).is_err());

    let s2 = p
        .node_create(&ch.id, NodeKind::Doc, "Three", None, None)
        .unwrap();
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    let _ = p.doc_write(&s2.id, "Gamma para.\n", &h2).unwrap();
    let preview = p
        .scenes_merge_preview(&[s1.id.clone(), s2.id.clone()])
        .unwrap();
    let mut bh = BTreeMap::new();
    let mut fh = BTreeMap::new();
    for it in &preview.items {
        bh.insert(it.id.clone(), it.body_hash.clone());
        fh.insert(it.id.clone(), it.file_hash.clone());
    }
    let merged = p
        .scenes_merge(
            &inst,
            &preview.ordered_ids,
            MergeSeparator::BlankLine,
            None,
            &bh,
            &fh,
        )
        .unwrap();
    #[cfg_attr(not(unix), allow(unused_variables))]
    let merge_tok = merged.undo_token.expect("merge undo token");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let trash_dir = p.root().join("trash");
        let orig_perms = std::fs::metadata(&trash_dir).unwrap().permissions();
        let mut ro = orig_perms.clone();
        ro.set_mode(0o555);
        std::fs::set_permissions(&trash_dir, ro).unwrap();
        let undo_res = p.scene_undo_last(&inst, &merge_tok).unwrap();
        std::fs::set_permissions(&trash_dir, orig_perms).unwrap();

        assert!(
            !undo_res.partial_failures.is_empty(),
            "trash unlink should fail under read-only trash dir"
        );
        assert_eq!(undo_res.restored_ids.len(), 2);
        assert_eq!(undo_res.bodies.len(), 2);
        let mut live_ids = Vec::new();
        fn collect_doc_ids(n: &crate::model::BinderNode, out: &mut Vec<String>) {
            if n.kind == NodeKind::Doc {
                out.push(n.id.clone());
            }
            for c in &n.children {
                collect_doc_ids(c, out);
            }
        }
        collect_doc_ids(&undo_res.tree.manuscript, &mut live_ids);
        let mut trash_ids = Vec::new();
        for c in &undo_res.tree.trash {
            collect_doc_ids(c, &mut trash_ids);
        }
        for (id, body) in undo_res.restored_ids.iter().zip(undo_res.bodies.iter()) {
            assert_eq!(id, &body.id);
            assert!(
                live_ids.contains(id),
                "restored id {id} must exist in rescanned manuscript"
            );
            assert!(
                !trash_ids.contains(id),
                "restored id {id} must not point into trash"
            );
            assert_eq!(p.doc_read(id).unwrap().body, body.body);
        }
    }
}

#[test]
fn scrivener_snapshots_cap_newest_first_and_reject_invalid_date_field() {
    let src_tmp = TempDir::new().unwrap();
    let scriv = src_tmp.path().join("ManySnaps.scriv");
    let data = scriv.join("Files/Data/U1");
    let snaps = scriv.join("Snapshots/U1.snapshots");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&snaps).unwrap();

    let scrivx = r#"<?xml version="1.0" encoding="UTF-8"?>
<ScrivenerProject Identifier="TEST-CAP" Version="2.0">
  <Binder>
    <BinderItem UUID="DRAFT" Type="DraftFolder">
      <Title>Draft</Title>
      <Children>
        <BinderItem UUID="U1" Type="Text">
          <Title>Scene 1</Title>
          <MetaData>
            <CustomMetaData>
              <MetaDataItem><FieldID>good_d</FieldID><Value>2026-05-12 08:00:00 +0000</Value></MetaDataItem>
              <MetaDataItem><FieldID>leap_ok</FieldID><Value>2024-02-29 00:00:00 +0000</Value></MetaDataItem>
              <MetaDataItem><FieldID>leap_2000</FieldID><Value>2000-02-29</Value></MetaDataItem>
              <MetaDataItem><FieldID>leap_1900</FieldID><Value>1900-02-29</Value></MetaDataItem>
              <MetaDataItem><FieldID>leap_bad</FieldID><Value>2026-02-29</Value></MetaDataItem>
              <MetaDataItem><FieldID>apr_31</FieldID><Value>2026-04-31</Value></MetaDataItem>
              <MetaDataItem><FieldID>bad_d</FieldID><Value>not-a-date</Value></MetaDataItem>
            </CustomMetaData>
          </MetaData>
        </BinderItem>
      </Children>
    </BinderItem>
  </Binder>
  <CustomMetaDataSettings>
    <MetaDataField ID="good_d" Type="Date"><Title>Good Date</Title></MetaDataField>
    <MetaDataField ID="leap_ok" Type="Date"><Title>Leap Ok</Title></MetaDataField>
    <MetaDataField ID="leap_2000" Type="Date"><Title>Leap 2000</Title></MetaDataField>
    <MetaDataField ID="leap_1900" Type="Date"><Title>Leap 1900</Title></MetaDataField>
    <MetaDataField ID="leap_bad" Type="Date"><Title>Leap Bad</Title></MetaDataField>
    <MetaDataField ID="apr_31" Type="Date"><Title>Apr 31</Title></MetaDataField>
    <MetaDataField ID="bad_d" Type="Date"><Title>Bad Date</Title></MetaDataField>
  </CustomMetaDataSettings>
</ScrivenerProject>"#;
    std::fs::write(scriv.join("ManySnaps.scrivx"), scrivx).unwrap();
    std::fs::write(data.join("content.rtf"), r"{\rtf1\ansi Scene body.}").unwrap();
    for i in 0..505usize {
        let day = (i % 28) + 1;
        let month = ((i / 28) % 12) + 1;
        let year = 2020 + (i / 336);
        let name = format!("{year:04}-{month:02}-{day:02}-{:02}-00-00+0000.rtf", i % 24);
        std::fs::write(
            snaps.join(name),
            format!(r"{{\rtf1\ansi Snapshot body {i}.}}"),
        )
        .unwrap();
    }

    let dest_tmp = TempDir::new().unwrap();
    let dest = dest_tmp.path().join("ManySnaps");
    let report = import::import(
        Arc::new(StdFs),
        ImportKind::Scrivener,
        &scriv,
        &dest,
        "en",
        &mut |_, _, _| {},
    )
    .unwrap();
    assert_eq!(report.snapshots, 500);
    let cap_issue = report
        .issues
        .iter()
        .find(|i| i.kind == ImportIssueKind::Skipped && i.item == "snapshots_capped")
        .expect("truthful snapshots_capped issue");
    assert_eq!(cap_issue.detail.as_deref(), Some("500/505"));

    let p = Project::open(&dest).unwrap();
    let tree = p.binder_tree().unwrap();
    let doc_id = &tree.manuscript.children[0].id;
    let doc = p.doc_read(doc_id).unwrap();
    assert_eq!(
        doc.meta.meta.get("good_date"),
        Some(&serde_json::json!("2026-05-12"))
    );
    assert_eq!(
        doc.meta.meta.get("leap_ok"),
        Some(&serde_json::json!("2024-02-29"))
    );
    assert_eq!(
        doc.meta.meta.get("leap_2000"),
        Some(&serde_json::json!("2000-02-29"))
    );
    assert!(!doc.meta.meta.contains_key("leap_1900"));
    assert!(!doc.meta.meta.contains_key("leap_bad"));
    assert!(!doc.meta.meta.contains_key("apr_31"));
    assert!(!doc.meta.meta.contains_key("bad_date"));
}

#[cfg(feature = "sync")]
#[test]
fn cuttings_two_device_sync_convergence_and_rename_delete_conflict() {
    use kalem_sync_engine::local::{ApplyBatch, ApplyOp, Expect, Opaque, Outcome, TombProof};
    use kalem_sync_engine::model::{B3, Key};
    use kalem_sync_engine::remote::Body;

    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let proj_a = Project::create(dir_a.path(), "Book A").unwrap();
    let proj_b = Project::create(dir_b.path(), "Book B").unwrap();
    let inst_a = proj_a.open_instance();
    let inst_b = proj_b.open_instance();

    let created = proj_a
        .cutting_create(
            &inst_a,
            CuttingCreateRequest {
                kind: CuttingKind::Cutting,
                title: Some("Original Cut".to_string()),
                body: "Body synced across devices.".to_string(),
                source_scene_id: None,
                source_title: None,
            },
        )
        .unwrap();
    let rel = format!("cuttings/{}.md", created.id);
    let raw_v1 = std::fs::read(proj_a.root().join(&rel)).unwrap();

    let write_batch = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![ApplyOp::Write {
            path: rel.clone(),
            bytes: Body::inline(raw_v1.clone()),
            expect: Expect::Absent,
        }],
        opaque: Opaque::new(),
    };
    let outcomes = proj_b.shared().sync_apply(&write_batch).unwrap();
    assert!(matches!(outcomes[0], Outcome::Done(_)));
    let b_read = proj_b.cutting_read(&created.id).unwrap();
    assert_eq!(b_read.item.title, "Original Cut");
    assert_eq!(b_read.body, "Body synced across devices.");

    let _ = proj_b
        .cutting_rename(&inst_b, &created.id, "Renamed on B")
        .unwrap();
    let raw_b_renamed = std::fs::read(proj_b.root().join(&rel)).unwrap();
    assert_ne!(raw_b_renamed, raw_v1);

    let remove_stale = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![ApplyOp::Remove {
            path: rel.clone(),
            expect: B3::of(&raw_v1),
            proof: TombProof::for_tests(&Key::parse(&format!("f/{}", "a".repeat(26))).unwrap()),
        }],
        opaque: Opaque::new(),
    };
    let conflict_outcomes = proj_b.shared().sync_apply(&remove_stale).unwrap();
    assert!(!matches!(conflict_outcomes[0], Outcome::Done(_)));
    assert_eq!(
        proj_b.cutting_read(&created.id).unwrap().item.title,
        "Renamed on B"
    );

    let remove_exact = ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: false,
        ops: vec![ApplyOp::Remove {
            path: rel.clone(),
            expect: B3::of(&raw_b_renamed),
            proof: TombProof::for_tests(&Key::parse(&format!("f/{}", "a".repeat(26))).unwrap()),
        }],
        opaque: Opaque::new(),
    };
    let del_outcomes = proj_b.shared().sync_apply(&remove_exact).unwrap();
    assert!(matches!(del_outcomes[0], Outcome::Done(_)));
    assert!(proj_b.cutting_read(&created.id).is_err());
}

#[test]
fn merge_refuses_when_target_parent_folder_changed_on_disk() {
    let (_d, _h, mut p) = fresh_project_with_history();
    let inst = p.open_instance();
    let tree = p.binder_tree().unwrap();
    let ch1 = p
        .node_create(&tree.manuscript.id, NodeKind::Folder, "Ch 1", None, None)
        .unwrap();
    let ch2 = p
        .node_create(&tree.manuscript.id, NodeKind::Folder, "Ch 2", None, None)
        .unwrap();
    let s1 = p
        .node_create(&ch1.id, NodeKind::Doc, "Target", None, None)
        .unwrap();
    let s2 = p
        .node_create(&ch2.id, NodeKind::Doc, "Source", None, None)
        .unwrap();
    let h1 = p.doc_read(&s1.id).unwrap().hash;
    let h2 = p.doc_read(&s2.id).unwrap().hash;
    let _ = p.doc_write(&s1.id, "Target body.\n", &h1).unwrap();
    let _ = p.doc_write(&s2.id, "Source body.\n", &h2).unwrap();

    let preview = p
        .scenes_merge_preview(&[s1.id.clone(), s2.id.clone()])
        .unwrap();
    let mut bh = BTreeMap::new();
    let mut fh = BTreeMap::new();
    for it in &preview.items {
        bh.insert(it.id.clone(), it.body_hash.clone());
        fh.insert(it.id.clone(), it.file_hash.clone());
    }
    let ch1_path = p
        .binder_tree()
        .unwrap()
        .manuscript
        .children
        .into_iter()
        .find(|n| n.id == ch1.id)
        .unwrap()
        .path;
    let ch1_yaml = p.root().join(&ch1_path).join("_folder.yaml");
    assert!(ch1_yaml.exists());
    let ch1_yaml_hook = ch1_yaml.clone();
    let fired = Arc::new(AtomicUsize::new(0));
    let fired_cb = fired.clone();
    *p.shared().hook.lock().unwrap() = Some(Arc::new(move || {
        if fired_cb.fetch_add(1, Ordering::SeqCst) == 0 {
            let mut cur = std::fs::read_to_string(&ch1_yaml_hook).unwrap();
            cur.push_str("# concurrent edit\n");
            std::fs::write(&ch1_yaml_hook, cur).unwrap();
        }
    }));
    let err = p
        .scenes_merge(
            &inst,
            &preview.ordered_ids,
            MergeSeparator::BlankLine,
            None,
            &bh,
            &fh,
        )
        .unwrap_err();
    *p.shared().hook.lock().unwrap() = None;
    assert!(
        matches!(err, crate::Error::Conflict(ref m) if m == "folder_order_changed")
            || matches!(err, crate::Error::Invalid(ref m) if m == "checkpoint_incomplete"),
        "expected folder_order_changed or checkpoint_incomplete, got {err:?}"
    );
    assert_eq!(p.doc_read(&s1.id).unwrap().body, "Target body.\n");
    assert_eq!(p.doc_read(&s2.id).unwrap().body, "Source body.\n");
}
