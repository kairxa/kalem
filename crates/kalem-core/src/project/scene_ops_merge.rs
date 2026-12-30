use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value as JsonValue;

use super::{
    AUTHOR_NOTE_MAX_CHARS, MAX_MERGE_INPUT_BYTES, MAX_MERGE_OUTPUT_BYTES, MergeUndo,
    MergedSourceUndo, SceneUndoOp, SceneUndoRecord, ancestor_folder_excluded,
    build_folder_order_bytes, ensure_checkpoint_covers, ensure_folder_ready,
    is_prose_manuscript_doc, make_undo_token, manuscript_reading_order, serialize_doc,
    write_folder_order_guarded,
};
use crate::counts;
use crate::footnotes::disambiguate_footnotes_for_merge;
use crate::model::{
    CheckpointReason, MergeCompileChoice, MergePreviewItem, MergeSeparator, ScenesMergePreview,
    ScenesMergeResult,
};
use crate::project::binder::{join, split_name};
use crate::project::collections::COLLECTIONS_FILE;
use crate::project::format::{
    AUTHOR_NOTE_AFTER_KEY, AUTHOR_NOTE_BEFORE_KEY, COMPILE_KEY, FOLDER_FILE, Front, TRASH,
};
use crate::project::guarded_write::{
    GuardedOutcome, MAX_GUARDED_READ_BYTES, replace_guarded, verify_doc_disk_target,
    verify_raw_disk_target,
};
use crate::project::naming::unique_name;
use crate::project::{Inner, Project, Shared, frontmatter};
use crate::store::{DocStore, Node, hash};
use crate::watch::CoreEvent;
use crate::{Error, Result};

fn collect_ordered_merge_ids(store: &DocStore, raw_ids: &[String]) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut dedup = Vec::new();
    for id in raw_ids {
        if seen.insert(id.clone()) {
            let node = store.get(id)?;
            if !is_prose_manuscript_doc(store, node) {
                return Err(Error::Invalid("merge_requires_prose_scenes".into()));
            }
            dedup.push(id.clone());
        }
    }
    if dedup.len() < 2 {
        return Err(Error::Invalid("merge_needs_two_scenes".into()));
    }
    let order = manuscript_reading_order(store);
    dedup.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
    Ok(dedup)
}

fn is_non_adjacent(store: &DocStore, ordered_ids: &[String]) -> bool {
    let Some(first_parent) = store
        .nodes
        .get(&ordered_ids[0])
        .and_then(|n| n.parent.as_deref())
    else {
        return true;
    };
    if ordered_ids
        .iter()
        .any(|id| store.nodes.get(id).and_then(|n| n.parent.as_deref()) != Some(first_parent))
    {
        return true;
    }
    let Some(children) = store.nodes.get(first_parent).map(|n| &n.children) else {
        return true;
    };
    let positions: Vec<usize> = ordered_ids
        .iter()
        .filter_map(|id| children.iter().position(|c| c == id))
        .collect();
    if positions.len() != ordered_ids.len() {
        return true;
    }
    positions.windows(2).any(|w| w[1] != w[0] + 1)
}

fn compute_metadata_diffs(fronts: &[&Front]) -> Vec<String> {
    let mut diffs = Vec::new();
    let first = fronts[0];
    if fronts.iter().skip(1).any(|f| f.status != first.status) {
        diffs.push("status".into());
    }
    if fronts.iter().skip(1).any(|f| f.label != first.label) {
        diffs.push("label".into());
    }
    if fronts.iter().skip(1).any(|f| f.target != first.target) {
        diffs.push("target".into());
    }
    for key in ["pov", "story_date", "beat"] {
        let first_val = first.meta.get(key);
        if fronts.iter().skip(1).any(|f| f.meta.get(key) != first_val) {
            diffs.push(key.into());
        }
    }
    let before_notes: Vec<String> = fronts
        .iter()
        .filter_map(|f| f.author_note_before())
        .collect();
    if before_notes.len() > 1 && before_notes.join("\n\n").chars().count() > AUTHOR_NOTE_MAX_CHARS {
        diffs.push("author_note_before".into());
    }
    let after_notes: Vec<String> = fronts
        .iter()
        .filter_map(|f| f.author_note_after())
        .collect();
    if after_notes.len() > 1 && after_notes.join("\n\n").chars().count() > AUTHOR_NOTE_MAX_CHARS {
        diffs.push("author_note_after".into());
    }
    diffs
}

fn merge_fronts(fronts: &[&Front], compile_choice: Option<MergeCompileChoice>) -> Front {
    let mut out = fronts[0].clone();
    let synopses: Vec<&str> = fronts
        .iter()
        .filter_map(|f| f.synopsis.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    out.synopsis = (!synopses.is_empty()).then(|| synopses.join("\n\n"));

    let mut kw_seen = HashSet::new();
    let mut keywords = Vec::new();
    for f in fronts {
        for k in &f.keywords {
            if kw_seen.insert(k.clone()) {
                keywords.push(k.clone());
            }
        }
    }
    out.keywords = keywords;

    let mut pl_seen = HashSet::new();
    let mut plotlines = Vec::new();
    for f in fronts {
        if let Some(JsonValue::Array(arr)) = f.meta.get("plotlines") {
            for item in arr {
                if let Some(s) = item.as_str()
                    && pl_seen.insert(s.to_owned())
                {
                    plotlines.push(JsonValue::String(s.to_owned()));
                }
            }
        }
    }
    if !plotlines.is_empty() {
        out.meta
            .insert("plotlines".into(), JsonValue::Array(plotlines));
    }

    let before_notes: Vec<String> = fronts
        .iter()
        .filter_map(|f| f.author_note_before())
        .collect();
    if !before_notes.is_empty() {
        let joined = before_notes.join("\n\n");
        let chosen = if joined.chars().count() <= AUTHOR_NOTE_MAX_CHARS {
            joined
        } else {
            before_notes[0].clone()
        };
        out.extra
            .insert(AUTHOR_NOTE_BEFORE_KEY.into(), JsonValue::String(chosen));
    }

    let after_notes: Vec<String> = fronts
        .iter()
        .filter_map(|f| f.author_note_after())
        .collect();
    if !after_notes.is_empty() {
        let joined = after_notes.join("\n\n");
        let chosen = if joined.chars().count() <= AUTHOR_NOTE_MAX_CHARS {
            joined
        } else {
            after_notes[after_notes.len() - 1].clone()
        };
        out.extra
            .insert(AUTHOR_NOTE_AFTER_KEY.into(), JsonValue::String(chosen));
    }

    match compile_choice {
        Some(MergeCompileChoice::Include) => {
            out.extra.remove(COMPILE_KEY);
        }
        Some(MergeCompileChoice::Exclude) => {
            out.extra.insert(COMPILE_KEY.into(), JsonValue::Bool(false));
        }
        None => {}
    }
    out
}

struct PreparedMergeSource {
    id: String,
    path: String,
    parent_id: String,
    pre_bytes: Vec<u8>,
    file_hash: String,
    front: Front,
    body: String,
}

type FolderPreimageEntry = (String, Option<(Vec<u8>, String)>);
type TrashedSourceOutcome = (String, String, Option<Vec<u8>>, Option<String>, bool);

struct PreparedMerge {
    target: PreparedMergeSource,
    sources: Vec<PreparedMergeSource>,
    target_out_bytes: Vec<u8>,
    target_body: String,
    target_body_hash: String,
    renamed_footnotes: u32,
    collections_plan: Option<crate::project::collections::CollectionsMergePlan>,
    folder_preimages: HashMap<String, FolderPreimageEntry>,
}

fn prepare_merge(
    g: &Inner,
    expected_instance: &str,
    ids: &[String],
    separator: MergeSeparator,
    compile_choice: Option<MergeCompileChoice>,
    expected_body_hashes: &BTreeMap<String, String>,
    expected_file_hashes: &BTreeMap<String, String>,
) -> Result<PreparedMerge> {
    if g.open.instance != expected_instance {
        return Err(Error::Invalid("project_changed".into()));
    }
    let ordered_ids = collect_ordered_merge_ids(&g.store, ids)?;
    let mut loaded = Vec::with_capacity(ordered_ids.len());
    let mut total_bytes = 0u64;
    let mut any_included = false;
    let mut any_excluded = false;
    let mut target_folder_excluded = false;

    for (idx, id) in ordered_ids.iter().enumerate() {
        let node = g.store.get(id)?;
        let parent_id = node
            .parent
            .clone()
            .ok_or_else(|| Error::Invalid("merge_requires_parent_folder".into()))?;
        let folder_excluded = ancestor_folder_excluded(&g.store, id);
        if idx == 0 {
            target_folder_excluded = folder_excluded;
        }
        let Some(bytes) = g
            .disk
            .read_regular_max_opt(&node.path, MAX_GUARDED_READ_BYTES)?
        else {
            return Err(Error::NotFound(id.clone()));
        };
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        if total_bytes > MAX_MERGE_INPUT_BYTES {
            return Err(Error::Invalid("merge_exceeds_size_cap".into()));
        }
        let actual_file_hash = hash(&bytes);
        if expected_file_hashes.get(id).map(String::as_str) != Some(actual_file_hash.as_str()) {
            return Err(Error::Conflict("scene_changed".into()));
        }
        let (split_ref, front) =
            frontmatter::parse(&bytes).map_err(|m| g.disk.format_err(&node.path, m))?;
        if front.id.as_deref() != Some(id.as_str()) {
            return Err(Error::Conflict("scene_changed".into()));
        }
        let actual_body_hash = hash(split_ref.body);
        if expected_body_hashes.get(id).map(String::as_str) != Some(actual_body_hash.as_str()) {
            return Err(Error::Conflict("scene_changed".into()));
        }
        let body = std::str::from_utf8(split_ref.body)
            .map_err(|_| {
                g.disk
                    .format_err(&node.path, "body is not valid UTF-8".into())
            })?
            .to_owned();
        let compile_effective = front.compile_included() && !folder_excluded;
        if compile_effective {
            any_included = true;
        } else {
            any_excluded = true;
        }
        loaded.push(PreparedMergeSource {
            id: id.clone(),
            path: node.path.clone(),
            parent_id,
            pre_bytes: bytes,
            file_hash: actual_file_hash,
            front,
            body,
        });
    }

    let mixed_compile = any_included && any_excluded;
    if target_folder_excluded && compile_choice == Some(MergeCompileChoice::Include) {
        return Err(Error::Invalid("merge_target_folder_excluded".into()));
    }
    if mixed_compile && compile_choice.is_none() {
        return Err(Error::Invalid("merge_mixed_compile".into()));
    }

    let mut folder_preimages = HashMap::new();
    for src in &loaded {
        if !folder_preimages.contains_key(&src.parent_id) {
            let folder_node = g.live_folder(&src.parent_id)?;
            let pre = ensure_folder_ready(g, &src.parent_id)?;
            let folder_path = format!("{}/{FOLDER_FILE}", folder_node.path);
            folder_preimages.insert(
                src.parent_id.clone(),
                (folder_path, pre.map(|(_, bytes, h)| (bytes, h))),
            );
        }
    }

    let raw_bodies: Vec<String> = loaded.iter().map(|s| s.body.clone()).collect();
    let (disambiguated, renamed_footnotes) = disambiguate_footnotes_for_merge(&raw_bodies)?;
    let sep = match separator {
        MergeSeparator::BlankLine => "\n\n",
        MergeSeparator::SceneBreak => "\n\n* * *\n\n",
    };
    let non_empty: Vec<&str> = disambiguated
        .iter()
        .map(|s| s.trim_matches(['\r', '\n']))
        .filter(|s| !s.trim().is_empty())
        .collect();
    let target_body = non_empty.join(sep);
    if target_body.len() > MAX_MERGE_OUTPUT_BYTES {
        return Err(Error::Invalid("merge_exceeds_size_cap".into()));
    }

    let fronts: Vec<&Front> = loaded.iter().map(|s| &s.front).collect();
    let merged_front = merge_fronts(&fronts, compile_choice);
    let target_out_bytes = serialize_doc(
        &loaded[0].pre_bytes,
        &loaded[0].front,
        &merged_front,
        &target_body,
    )?;
    let target_body_hash = hash(target_body.as_bytes());
    let absorbed_ids: Vec<String> = loaded.iter().skip(1).map(|s| s.id.clone()).collect();
    let collections_plan = g.prepare_collections_merge(&loaded[0].id, &absorbed_ids)?;

    let mut iter = loaded.into_iter();
    let target = iter.next().expect("at least 2 scenes");
    let sources: Vec<PreparedMergeSource> = iter.collect();
    Ok(PreparedMerge {
        target,
        sources,
        target_out_bytes,
        target_body,
        target_body_hash,
        renamed_footnotes,
        collections_plan,
        folder_preimages,
    })
}

fn trash_source_checked(g: &mut Inner, src: &PreparedMergeSource) -> Result<TrashedSourceOutcome> {
    if verify_doc_disk_target(&g.disk, &src.path, &src.file_hash, &src.id)?.is_none() {
        return Err(Error::Conflict("scene_changed".into()));
    }
    let node = g.store.get(&src.id)?;
    let (stem, ext) = split_name(node);
    let stem = stem.to_owned();
    let from = node.path.clone();
    let parent_id = src.parent_id.clone();
    if g.disk.stat(TRASH)?.is_none() {
        g.disk.mkdir(TRASH)?;
    }
    let to = join(TRASH, &unique_name(&stem, ext, &g.disk.names(TRASH)?));
    let order: Vec<String> = g
        .store
        .get(&parent_id)?
        .children
        .iter()
        .filter(|c| *c != &src.id)
        .cloned()
        .collect();
    let parent_pre = ensure_folder_ready(g, &parent_id)?;
    let parent_pre_bytes = parent_pre.as_ref().map(|(_, b, _)| b.clone());
    let parent_pre_hash = parent_pre.as_ref().map(|(_, _, h)| h.clone());
    let parent_out = build_folder_order_bytes(g, &parent_id, &order, parent_pre_bytes.as_deref())?;

    let mut trashed_front = src.front.clone();
    trashed_front.trashed_from = Some(parent_id.clone());
    let trashed_bytes = serialize_doc(&src.pre_bytes, &src.front, &trashed_front, &src.body)?;

    g.disk.rename(&from, &to)?;
    #[cfg(feature = "sync")]
    Inner::remember_titles(&mut g.titles_memo, g.store.titles_at_or_below(&from));

    let front_outcome = replace_guarded(&mut g.disk, &to, &trashed_bytes, &mut |d| {
        verify_doc_disk_target(d, &to, &src.file_hash, &src.id)
            .ok()
            .flatten()
            .is_some()
    });
    let front_warn = match front_outcome {
        Ok(GuardedOutcome::Written { durability_warning }) => durability_warning,
        Ok(GuardedOutcome::Stale) => {
            let _ = g.disk.rename(&to, &from);
            g.rescan();
            return Err(Error::Conflict("scene_changed".into()));
        }
        Err(e) => {
            let _ = g.disk.rename(&to, &from);
            g.rescan();
            return Err(e);
        }
    };
    let trashed_post_hash = hash(&trashed_bytes);
    if front_warn {
        g.rescan();
        return Ok((to, trashed_post_hash, parent_pre_bytes, None, true));
    }

    let order_outcome =
        write_folder_order_guarded(g, &parent_id, parent_pre_hash.as_deref(), &parent_out);
    let order_warn = match order_outcome {
        Ok(GuardedOutcome::Written { durability_warning }) => durability_warning,
        Ok(GuardedOutcome::Stale) => {
            g.rescan();
            return Err(Error::Conflict("folder_order_changed".into()));
        }
        Err(e) => {
            g.rescan();
            return Err(e);
        }
    };
    g.store.relocate(&src.id, &to, true);
    g.store.reparent(&src.id, None);
    g.store.set_children(&parent_id, &order);
    if let Ok(n) = g.store.get_mut(&src.id) {
        n.front_mut().trashed_from = Some(parent_id);
    }
    Ok((
        to,
        trashed_post_hash,
        parent_pre_bytes,
        Some(hash(&parent_out)),
        order_warn,
    ))
}

fn partition_merge_sources(
    g: &Inner,
    sources: &[PreparedMergeSource],
) -> (Vec<String>, Vec<String>) {
    let mut trashed = Vec::new();
    let mut remaining = Vec::new();
    for src in sources {
        if g.store.nodes.get(&src.id).is_some_and(|n| n.in_trash) {
            trashed.push(src.id.clone());
        } else {
            remaining.push(src.id.clone());
        }
    }
    (trashed, remaining)
}

fn execute_merge_locked(
    g: &mut Inner,
    prepared: PreparedMerge,
    collections_event: &mut Option<CoreEvent>,
) -> Result<ScenesMergeResult> {
    if verify_doc_disk_target(
        &g.disk,
        &prepared.target.path,
        &prepared.target.file_hash,
        &prepared.target.id,
    )?
    .is_none()
    {
        return Err(Error::Conflict("scene_changed".into()));
    }
    for src in &prepared.sources {
        if verify_doc_disk_target(&g.disk, &src.path, &src.file_hash, &src.id)?.is_none() {
            return Err(Error::Conflict("scene_changed".into()));
        }
    }
    for (folder_path, pre) in prepared.folder_preimages.values() {
        let ok = match pre {
            Some((_, expected_hash)) => {
                verify_raw_disk_target(&g.disk, folder_path, expected_hash)?.is_some()
            }
            None => g.disk.stat(folder_path)?.is_none(),
        };
        if !ok {
            return Err(Error::Conflict("folder_order_changed".into()));
        }
    }

    let mut durability_warnings = Vec::new();

    let target_outcome = replace_guarded(
        &mut g.disk,
        &prepared.target.path,
        &prepared.target_out_bytes,
        &mut |d| {
            verify_doc_disk_target(
                d,
                &prepared.target.path,
                &prepared.target.file_hash,
                &prepared.target.id,
            )
            .ok()
            .flatten()
            .is_some()
        },
    )?;
    let target_warn = match target_outcome {
        GuardedOutcome::Written { durability_warning } => durability_warning,
        GuardedOutcome::Stale => return Err(Error::Conflict("scene_changed".into())),
    };
    if target_warn {
        durability_warnings.push(prepared.target.path.clone());
        g.rescan();
        g.scene_undo = None;
        let (trashed_ids, remaining_ids) = partition_merge_sources(g, &prepared.sources);
        return Ok(ScenesMergeResult {
            target_id: prepared.target.id,
            target_body: prepared.target_body,
            target_hash: prepared.target_body_hash,
            collections_failed: false,
            renamed_footnotes: prepared.renamed_footnotes,
            trashed_ids,
            remaining_ids,
            undo_token: None,
            durability_warnings,
            tree: g.store.tree(),
        });
    }

    let mut collections_post_hash = None;
    let mut collections_pre_bytes = None;
    if let Some((pre_bytes, pre_hash, out_bytes)) = prepared.collections_plan {
        collections_pre_bytes = Some(pre_bytes);
        match replace_guarded(&mut g.disk, COLLECTIONS_FILE, &out_bytes, &mut |d| {
            verify_raw_disk_target(d, COLLECTIONS_FILE, &pre_hash)
                .ok()
                .flatten()
                .is_some()
        }) {
            Ok(GuardedOutcome::Written { durability_warning }) => {
                collections_post_hash = Some(hash(&out_bytes));
                if let Ok(list) = g.collections_list() {
                    *collections_event = Some(CoreEvent::Collections(list));
                }
                if durability_warning {
                    durability_warnings.push(COLLECTIONS_FILE.to_owned());
                    g.rescan();
                    g.scene_undo = None;
                    let (trashed_ids, remaining_ids) =
                        partition_merge_sources(g, &prepared.sources);
                    return Ok(ScenesMergeResult {
                        target_id: prepared.target.id,
                        target_body: prepared.target_body,
                        target_hash: prepared.target_body_hash,
                        collections_failed: true,
                        renamed_footnotes: prepared.renamed_footnotes,
                        trashed_ids,
                        remaining_ids,
                        undo_token: None,
                        durability_warnings,
                        tree: g.store.tree(),
                    });
                }
            }
            Ok(GuardedOutcome::Stale) | Err(_) => {
                g.rescan();
                g.scene_undo = None;
                let (trashed_ids, remaining_ids) = partition_merge_sources(g, &prepared.sources);
                return Ok(ScenesMergeResult {
                    target_id: prepared.target.id,
                    target_body: prepared.target_body,
                    target_hash: prepared.target_body_hash,
                    collections_failed: true,
                    renamed_footnotes: prepared.renamed_footnotes,
                    trashed_ids,
                    remaining_ids,
                    undo_token: None,
                    durability_warnings,
                    tree: g.store.tree(),
                });
            }
        }
    }

    let mut undo_sources = Vec::new();
    let mut stopped = false;
    let mut had_source_error = false;
    for src in &prepared.sources {
        if stopped {
            continue;
        }
        match trash_source_checked(g, src) {
            Ok((to, trashed_post_hash, parent_pre_bytes, parent_post_hash, warn)) => {
                let folder_path = g
                    .store
                    .nodes
                    .get(&src.parent_id)
                    .map(|n| format!("{}/{FOLDER_FILE}", n.path))
                    .unwrap_or_default();
                undo_sources.push(MergedSourceUndo {
                    id: src.id.clone(),
                    original_path: src.path.clone(),
                    trashed_path: to,
                    pre_bytes: src.pre_bytes.clone(),
                    trashed_post_hash,
                    parent_id: src.parent_id.clone(),
                    parent_folder_path: folder_path,
                    parent_folder_pre_bytes: parent_pre_bytes,
                    parent_folder_post_hash: parent_post_hash,
                });
                if warn {
                    durability_warnings.push(src.path.clone());
                    stopped = true;
                }
            }
            Err(_) => {
                durability_warnings.push(src.path.clone());
                had_source_error = true;
                stopped = true;
            }
        }
    }

    g.rescan();
    let (trashed_ids, remaining_ids) = partition_merge_sources(g, &prepared.sources);
    let undo_token =
        if !had_source_error && remaining_ids.is_empty() && durability_warnings.is_empty() {
            let tok = make_undo_token(g);
            g.scene_undo = Some(SceneUndoRecord {
                token: tok.clone(),
                op: SceneUndoOp::Merge(MergeUndo {
                    target_id: prepared.target.id.clone(),
                    target_path: prepared.target.path.clone(),
                    target_pre_bytes: prepared.target.pre_bytes,
                    target_post_hash: hash(&prepared.target_out_bytes),
                    sources: undo_sources,
                    collections_pre_bytes,
                    collections_post_hash,
                }),
            });
            Some(tok)
        } else {
            g.scene_undo = None;
            None
        };
    Ok(ScenesMergeResult {
        target_id: prepared.target.id,
        target_body: prepared.target_body,
        target_hash: prepared.target_body_hash,
        collections_failed: false,
        renamed_footnotes: prepared.renamed_footnotes,
        trashed_ids,
        remaining_ids,
        undo_token,
        durability_warnings,
        tree: g.store.tree(),
    })
}

impl Inner {
    pub(super) fn scenes_merge_preview(&self, ids: &[String]) -> Result<ScenesMergePreview> {
        let ordered_ids = collect_ordered_merge_ids(&self.store, ids)?;
        let non_adjacent = is_non_adjacent(&self.store, &ordered_ids);
        let mut items = Vec::with_capacity(ordered_ids.len());
        let mut fronts = Vec::with_capacity(ordered_ids.len());
        let mut total_bytes = 0u64;
        let mut total_body_bytes = 0usize;

        for id in &ordered_ids {
            let node = self.store.get(id)?;
            let parent_title = node
                .parent
                .as_deref()
                .and_then(|pid| self.store.nodes.get(pid))
                .map(Node::title);
            let folder_excluded = ancestor_folder_excluded(&self.store, id);
            let Some(bytes) = self
                .disk
                .read_regular_max_opt(&node.path, MAX_GUARDED_READ_BYTES)?
            else {
                return Err(Error::NotFound(id.clone()));
            };
            total_bytes = total_bytes.saturating_add(bytes.len() as u64);
            let file_hash = hash(&bytes);
            let (split_ref, front) =
                frontmatter::parse(&bytes).map_err(|m| self.disk.format_err(&node.path, m))?;
            let body_hash = hash(split_ref.body);
            let body = std::str::from_utf8(split_ref.body).map_err(|_| {
                self.disk
                    .format_err(&node.path, "body is not valid UTF-8".into())
            })?;
            total_body_bytes = total_body_bytes.saturating_add(body.len());
            let words = counts::count(body).words;
            let compile_effective = front.compile_included() && !folder_excluded;
            items.push(MergePreviewItem {
                id: id.clone(),
                title: front.title_or(&node.title()),
                parent_title,
                words,
                body_hash,
                file_hash,
                compile_effective,
                folder_excluded,
            });
            fronts.push(front);
        }
        let target_folder_excluded = items.first().is_some_and(|i| i.folder_excluded);
        let mixed_compile =
            items.iter().any(|i| i.compile_effective) && items.iter().any(|i| !i.compile_effective);
        let front_refs: Vec<&Front> = fronts.iter().collect();
        let metadata_diffs = compute_metadata_diffs(&front_refs);
        let exceeded_cap =
            total_bytes > MAX_MERGE_INPUT_BYTES || total_body_bytes > MAX_MERGE_OUTPUT_BYTES;
        Ok(ScenesMergePreview {
            ordered_ids,
            items,
            mixed_compile,
            target_folder_excluded,
            non_adjacent,
            metadata_diffs,
            total_bytes,
            exceeded_cap,
        })
    }
}

impl Shared {
    pub fn scenes_merge_preview(&self, ids: &[String]) -> Result<ScenesMergePreview> {
        self.inner().scenes_merge_preview(ids)
    }

    pub fn scenes_merge(
        &self,
        expected_instance: &str,
        ids: &[String],
        separator: MergeSeparator,
        compile_choice: Option<MergeCompileChoice>,
        expected_body_hashes: &BTreeMap<String, String>,
        expected_file_hashes: &BTreeMap<String, String>,
    ) -> Result<ScenesMergeResult> {
        let mut slot = self.store();
        let prepared = {
            let g = self.inner();
            if !self.is_open() {
                return Err(Error::NoProject);
            }
            prepare_merge(
                &g,
                expected_instance,
                ids,
                separator,
                compile_choice,
                expected_body_hashes,
                expected_file_hashes,
            )?
        };

        let mut checkpoint_events = Vec::new();
        let mut collections_event = None;
        let result: Result<ScenesMergeResult> = (|| {
            {
                let mut required: Vec<(&str, &[u8])> = vec![(
                    prepared.target.path.as_str(),
                    prepared.target.pre_bytes.as_slice(),
                )];
                for src in &prepared.sources {
                    required.push((src.path.as_str(), src.pre_bytes.as_slice()));
                }
                if let Some((ref bytes, _, _)) = prepared.collections_plan {
                    required.push((COLLECTIONS_FILE, bytes.as_slice()));
                }
                for (folder_path, pre) in prepared.folder_preimages.values() {
                    if let Some((bytes, _)) = pre {
                        required.push((folder_path.as_str(), bytes.as_slice()));
                    }
                }
                ensure_checkpoint_covers(
                    self,
                    &mut slot,
                    CheckpointReason::SceneMerge,
                    &required,
                    &mut checkpoint_events,
                )?;
            }
            let mut g = self.inner();
            if !self.is_open() || g.open.instance != expected_instance {
                return Err(Error::Invalid("project_changed".into()));
            }
            execute_merge_locked(&mut g, prepared, &mut collections_event)
        })();

        drop(slot);
        for ev in checkpoint_events {
            self.emit(ev);
        }
        let result = result?;
        if let Some(ev) = collections_event {
            self.emit(ev);
        }
        self.emit_codex();
        Ok(result)
    }
}

impl Project {
    pub fn scenes_merge_preview(&self, ids: &[String]) -> Result<ScenesMergePreview> {
        self.shared.scenes_merge_preview(ids)
    }

    pub fn scenes_merge(
        &self,
        expected_instance: &str,
        ids: &[String],
        separator: MergeSeparator,
        compile_choice: Option<MergeCompileChoice>,
        expected_body_hashes: &BTreeMap<String, String>,
        expected_file_hashes: &BTreeMap<String, String>,
    ) -> Result<ScenesMergeResult> {
        self.shared.scenes_merge(
            expected_instance,
            ids,
            separator,
            compile_choice,
            expected_body_hashes,
            expected_file_hashes,
        )
    }
}
