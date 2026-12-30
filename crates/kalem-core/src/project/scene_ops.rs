use std::collections::{BTreeMap, HashMap};

use super::binder::join;
use super::format::{
    AUTHOR_NOTE_AFTER_KEY, COMPILE_KEY, FOLDER_FILE, FolderFile, Front, from_yaml,
    replace_order_line,
};
use super::guarded_write::{
    GuardedOutcome, MAX_GUARDED_READ_BYTES, create_new_guarded, head_contains_exact,
    replace_guarded, verify_doc_disk_target, verify_raw_disk_target,
};
use super::history::Slot;
use super::naming::{stem_for_title, unique_name};
use super::{Inner, Project, Shared, clean_title, codex, frontmatter, ids, research};
use crate::footnotes::{cm_utf16_to_body_byte, split_body_with_footnotes};
use crate::model::{BinderNode, CheckpointReason, NodeKind, SceneSplitResult, VersionKind};
use crate::safe_io::{dir_identity, file_identity, remove_file_verified_in};
use crate::store::{DocStore, Node, NodeData, hash};
use crate::watch::Expect;
use crate::{Error, Result};

#[path = "scene_ops_merge.rs"]
mod merge;
#[path = "scene_ops_undo.rs"]
mod undo;

pub(super) const MAX_MERGE_INPUT_BYTES: u64 = 32 * 1024 * 1024;
pub(super) const MAX_MERGE_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
pub(super) const AUTHOR_NOTE_MAX_CHARS: usize = 4_000;
const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Debug, Clone)]
pub(super) struct SceneUndoRecord {
    pub(super) token: String,
    pub(super) op: SceneUndoOp,
}

#[derive(Debug, Clone)]
pub(super) enum SceneUndoOp {
    Split(SplitUndo),
    Merge(MergeUndo),
}

#[derive(Debug, Clone)]
pub(super) struct SplitUndo {
    pub(super) original_id: String,
    pub(super) original_path: String,
    pub(super) original_pre_bytes: Vec<u8>,
    pub(super) original_post_hash: String,
    pub(super) new_id: String,
    pub(super) new_path: String,
    pub(super) new_post_hash: String,
    pub(super) parent_id: String,
    pub(super) parent_folder_path: String,
    pub(super) parent_folder_pre_bytes: Option<Vec<u8>>,
    pub(super) parent_folder_post_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct MergedSourceUndo {
    pub(super) id: String,
    pub(super) original_path: String,
    pub(super) trashed_path: String,
    pub(super) pre_bytes: Vec<u8>,
    pub(super) trashed_post_hash: String,
    pub(super) parent_id: String,
    pub(super) parent_folder_path: String,
    pub(super) parent_folder_pre_bytes: Option<Vec<u8>>,
    pub(super) parent_folder_post_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct MergeUndo {
    pub(super) target_id: String,
    pub(super) target_path: String,
    pub(super) target_pre_bytes: Vec<u8>,
    pub(super) target_post_hash: String,
    pub(super) sources: Vec<MergedSourceUndo>,
    pub(super) collections_pre_bytes: Option<Vec<u8>>,
    pub(super) collections_post_hash: Option<String>,
}

pub(super) fn is_prose_manuscript_doc(store: &DocStore, node: &Node) -> bool {
    if node.in_trash || node.kind() != NodeKind::Doc {
        return false;
    }
    if !store.is_within(&node.id, &store.manuscript) {
        return false;
    }
    if codex::is_entry(node) || research::is_research_node(node) {
        return false;
    }
    node.front()
        .doc_type()
        .is_none_or(|t| t.eq_ignore_ascii_case("prose"))
}

pub(super) fn ancestor_folder_excluded(store: &DocStore, doc_id: &str) -> bool {
    let mut cur = store.nodes.get(doc_id).and_then(|n| n.parent.as_deref());
    while let Some(pid) = cur {
        if let Some(node) = store.nodes.get(pid) {
            if !node.front().compile_included() {
                return true;
            }
            if pid == store.manuscript {
                break;
            }
            cur = node.parent.as_deref();
        } else {
            break;
        }
    }
    false
}

pub(super) fn manuscript_reading_order(store: &DocStore) -> HashMap<String, usize> {
    fn walk(store: &DocStore, id: &str, out: &mut HashMap<String, usize>) {
        let Some(node) = store.nodes.get(id) else {
            return;
        };
        match &node.data {
            NodeData::Doc(_) => {
                let idx = out.len();
                out.insert(node.id.clone(), idx);
            }
            NodeData::Folder { .. } => {
                for child in &node.children {
                    walk(store, child, out);
                }
            }
        }
    }
    let mut out = HashMap::new();
    walk(store, &store.manuscript, &mut out);
    out
}

fn find_binder_node(root: &BinderNode, target_id: &str) -> Option<BinderNode> {
    if root.id == target_id {
        return Some(root.clone());
    }
    for child in &root.children {
        if let Some(found) = find_binder_node(child, target_id) {
            return Some(found);
        }
    }
    None
}

pub(super) fn serialize_doc(
    orig_bytes: &[u8],
    old_front: &Front,
    new_front: &Front,
    new_body: &str,
) -> Result<Vec<u8>> {
    let has_bom = orig_bytes.starts_with(BOM);
    let s = frontmatter::split_doc(orig_bytes);
    let gap = if s.has_frontmatter && !s.prefix.ends_with(b"\n") && !new_body.is_empty() {
        s.newline.as_bytes()
    } else {
        b""
    };
    let with_body = [s.prefix, gap, new_body.as_bytes()].concat();
    if old_front == new_front && s.has_frontmatter {
        return Ok(with_body);
    }
    if let Some(edited) = frontmatter::edit_doc_lines(&with_body, old_front, new_front) {
        return Ok(edited);
    }
    let block = new_front.to_block();
    let mut out = Vec::with_capacity((if has_bom { 3 } else { 0 }) + block.len() + new_body.len());
    if has_bom {
        out.extend_from_slice(BOM);
    }
    out.extend_from_slice(&block);
    out.extend_from_slice(new_body.as_bytes());
    let (back_s, back_front) = frontmatter::parse(&out)
        .map_err(|m| Error::Invalid(format!("serialized document failed verification: {m}")))?;
    if back_front != *new_front || back_s.body != new_body.as_bytes() {
        return Err(Error::Invalid(
            "serialized document failed round-trip verification".into(),
        ));
    }
    Ok(out)
}

pub(super) fn ensure_folder_ready(
    g: &Inner,
    folder_id: &str,
) -> Result<Option<(String, Vec<u8>, String)>> {
    let node = g.store.get(folder_id)?;
    let path = format!("{}/{FOLDER_FILE}", node.path);
    match g.disk.read_regular_max_opt(&path, MAX_GUARDED_READ_BYTES)? {
        Some(raw) => {
            let h = hash(&raw);
            Ok(Some((path, raw, h)))
        }
        None => {
            if g.holds_missing_folder_file() {
                return Err(Error::Waiting("waiting_for_first_sync"));
            }
            Ok(None)
        }
    }
}

pub(super) fn build_folder_order_bytes(
    g: &Inner,
    folder_id: &str,
    order: &[String],
    preimage: Option<&[u8]>,
) -> Result<Vec<u8>> {
    match preimage {
        Some(raw) => match replace_order_line(raw, order) {
            Some(b) => Ok(b),
            None => {
                let mut file: FolderFile =
                    from_yaml(raw).map_err(|m| g.disk.format_err(FOLDER_FILE, m))?;
                file.order = order.to_vec();
                Ok(file.to_bytes())
            }
        },
        None => {
            let node = g.store.get(folder_id)?;
            let NodeData::Folder { file, .. } = &node.data else {
                return Err(Error::Invalid(format!("{folder_id} is not a folder")));
            };
            let next = FolderFile {
                order: order.to_vec(),
                ..file.clone()
            };
            Ok(next.to_bytes())
        }
    }
}

pub(super) fn write_folder_order_guarded(
    g: &mut Inner,
    folder_id: &str,
    pre_hash: Option<&str>,
    out_bytes: &[u8],
) -> Result<GuardedOutcome> {
    let node = g.store.get(folder_id)?;
    let path = format!("{}/{FOLDER_FILE}", node.path);
    let outcome = match pre_hash {
        Some(expected) => replace_guarded(&mut g.disk, &path, out_bytes, &mut |d| {
            verify_raw_disk_target(d, &path, expected)
                .ok()
                .flatten()
                .is_some()
        })?,
        None => create_new_guarded(&mut g.disk, &path, out_bytes, &mut |d| {
            d.stat(&path).ok().flatten().is_none()
        })?,
    };
    if matches!(outcome, GuardedOutcome::Written { .. })
        && let Some(NodeData::Folder { synthetic, .. }) =
            g.store.nodes.get_mut(folder_id).map(|n| &mut n.data)
    {
        *synthetic = false;
    }
    Ok(outcome)
}

pub(super) fn ensure_checkpoint_covers(
    shared: &Shared,
    slot: &mut Slot,
    reason: CheckpointReason,
    required: &[(&str, &[u8])],
    events: &mut Vec<crate::watch::CoreEvent>,
) -> Result<()> {
    if matches!(slot, Slot::On(_)) {
        shared.inner().flush_past_rows();
        let _ = shared.commit_with(
            slot,
            VersionKind::Checkpoint,
            Some(reason),
            None,
            (None, false),
            Some(events),
        )?;
    }
    if let Slot::On(ref mut store) = *slot {
        let all_ok = |s: &mut crate::git::Store| -> bool {
            required
                .iter()
                .all(|(path, bytes)| head_contains_exact(s, path, bytes))
        };
        if !all_ok(store) {
            let _ = shared.commit_with(
                slot,
                VersionKind::Checkpoint,
                Some(reason),
                None,
                (None, true),
                Some(events),
            )?;
        }
        if let Slot::On(ref mut store) = *slot
            && !all_ok(store)
        {
            return Err(Error::Invalid("checkpoint_incomplete".into()));
        }
    }
    Ok(())
}

pub(super) fn remove_file_by_verified_identity(
    g: &mut Inner,
    rel: &str,
    expected_file: (u64, u64),
) -> Result<()> {
    let abs = g.disk.checked_abs(rel)?;
    let parent = abs
        .parent()
        .ok_or_else(|| Error::Invalid("missing parent path".into()))?;
    let name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::Invalid("invalid filename".into()))?;
    let dir_id = dir_identity(parent).map_err(|source| Error::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    remove_file_verified_in(parent, name, dir_id, expected_file).map_err(|source| Error::Io {
        path: abs.clone(),
        source,
    })?;
    g.disk.writes.record(abs, Expect::Absent);
    g.disk.changed();
    g.disk.notify(rel);
    Ok(())
}

pub(super) fn make_undo_token(g: &Inner) -> String {
    format!("undo_{}", ids::new_id(|s| g.store.nodes.contains_key(s)))
}

struct PreparedSplit {
    original_id: String,
    original_path: String,
    original_pre_bytes: Vec<u8>,
    original_file_hash: String,
    original_out_bytes: Vec<u8>,
    original_body: String,
    original_body_hash: String,
    new_id: String,
    new_path: String,
    new_out_bytes: Vec<u8>,
    new_body: String,
    new_body_hash: String,
    parent_id: String,
    parent_folder_path: String,
    parent_folder_pre: Option<(Vec<u8>, String)>,
    parent_folder_out: Vec<u8>,
}

fn prepare_split(
    g: &Inner,
    expected_instance: &str,
    id: &str,
    split_utf16: u32,
    new_title: &str,
    expected_body_hash: &str,
    expected_file_hash: Option<&str>,
) -> Result<PreparedSplit> {
    if g.open.instance != expected_instance {
        return Err(Error::Invalid("project_changed".into()));
    }
    let clean_new_title = clean_title(new_title)?;
    let node = g.store.get(id)?;
    if !is_prose_manuscript_doc(&g.store, node) {
        return Err(Error::Invalid("split_requires_prose_scene".into()));
    }
    let parent_id = node
        .parent
        .clone()
        .ok_or_else(|| Error::Invalid("split_requires_parent_folder".into()))?;
    let parent_node = g.live_folder(&parent_id)?;
    let folder_pre = ensure_folder_ready(g, &parent_id)?;
    let original_path = node.path.clone();
    let Some(pre_bytes) = g
        .disk
        .read_regular_max_opt(&original_path, MAX_GUARDED_READ_BYTES)?
    else {
        return Err(Error::NotFound(id.to_owned()));
    };
    let actual_file_hash = hash(&pre_bytes);
    if let Some(expected_fh) = expected_file_hash
        && actual_file_hash != expected_fh
    {
        return Err(Error::Conflict("scene_changed".into()));
    }
    let (split_ref, orig_front) =
        frontmatter::parse(&pre_bytes).map_err(|m| g.disk.format_err(&original_path, m))?;
    if orig_front.id.as_deref() != Some(id) {
        return Err(Error::Conflict("scene_changed".into()));
    }
    if hash(split_ref.body) != expected_body_hash {
        return Err(Error::Conflict("scene_changed".into()));
    }
    let body_str = std::str::from_utf8(split_ref.body).map_err(|_| {
        g.disk
            .format_err(&original_path, "body is not valid UTF-8".into())
    })?;
    let split_byte = cm_utf16_to_body_byte(body_str, split_utf16)?;
    let (first_body, second_body) = split_body_with_footnotes(body_str, split_byte)?;

    let mut kept_front = orig_front.clone();
    let moved_after_note = kept_front.extra.remove(AUTHOR_NOTE_AFTER_KEY);

    let new_id = ids::new_id(|s| g.store.nodes.contains_key(s));
    let mut new_meta = orig_front.meta.clone();
    new_meta.remove("beat");
    let mut new_extra = BTreeMap::new();
    if let Some(compile_val) = orig_front.extra.get(COMPILE_KEY) {
        new_extra.insert(COMPILE_KEY.to_owned(), compile_val.clone());
    }
    if let Some(after_val) = moved_after_note {
        new_extra.insert(AUTHOR_NOTE_AFTER_KEY.to_owned(), after_val);
    }
    let new_front = Front {
        id: Some(new_id.clone()),
        title: Some(clean_new_title.clone()),
        label: orig_front.label.clone(),
        status: orig_front.status.clone(),
        synopsis: None,
        keywords: orig_front.keywords.clone(),
        target: None,
        meta: new_meta,
        trashed_from: None,
        extra: new_extra,
    };

    let original_out_bytes = serialize_doc(&pre_bytes, &orig_front, &kept_front, &first_body)?;
    let mut new_out_bytes = Vec::new();
    if pre_bytes.starts_with(BOM) {
        new_out_bytes.extend_from_slice(BOM);
    }
    new_out_bytes.extend_from_slice(&new_front.to_block());
    new_out_bytes.extend_from_slice(second_body.as_bytes());

    let siblings = g.disk.names(&parent_node.path)?;
    let new_path = join(
        &parent_node.path,
        &unique_name(&stem_for_title(&clean_new_title), ".md", &siblings),
    );
    let mut parent_order = parent_node.children.clone();
    let pos = parent_order
        .iter()
        .position(|c| c == id)
        .map_or(parent_order.len(), |i| i + 1);
    parent_order.insert(pos, new_id.clone());
    let parent_folder_path = format!("{}/{FOLDER_FILE}", parent_node.path);
    let parent_folder_pre = folder_pre.map(|(_, bytes, h)| (bytes, h));
    let parent_folder_out = build_folder_order_bytes(
        g,
        &parent_id,
        &parent_order,
        parent_folder_pre.as_ref().map(|(b, _)| b.as_slice()),
    )?;
    let original_body_hash = hash(first_body.as_bytes());
    let new_body_hash = hash(second_body.as_bytes());

    Ok(PreparedSplit {
        original_id: id.to_owned(),
        original_path,
        original_pre_bytes: pre_bytes,
        original_file_hash: actual_file_hash,
        original_out_bytes,
        original_body: first_body,
        original_body_hash,
        new_id,
        new_path,
        new_out_bytes,
        new_body: second_body,
        new_body_hash,
        parent_id,
        parent_folder_path,
        parent_folder_pre,
        parent_folder_out,
    })
}

impl Shared {
    pub fn scene_split(
        &self,
        expected_instance: &str,
        id: &str,
        split_utf16: u32,
        new_title: &str,
        expected_body_hash: &str,
        expected_file_hash: Option<&str>,
    ) -> Result<SceneSplitResult> {
        let mut slot = self.store();
        let prepared = {
            let g = self.inner();
            if !self.is_open() {
                return Err(Error::NoProject);
            }
            prepare_split(
                &g,
                expected_instance,
                id,
                split_utf16,
                new_title,
                expected_body_hash,
                expected_file_hash,
            )?
        };

        let mut checkpoint_events = Vec::new();
        let result: Result<SceneSplitResult> = (|| {
            {
                let mut required: Vec<(&str, &[u8])> = vec![(
                    prepared.original_path.as_str(),
                    prepared.original_pre_bytes.as_slice(),
                )];
                if let Some((ref bytes, _)) = prepared.parent_folder_pre {
                    required.push((prepared.parent_folder_path.as_str(), bytes.as_slice()));
                }
                ensure_checkpoint_covers(
                    self,
                    &mut slot,
                    CheckpointReason::SceneSplit,
                    &required,
                    &mut checkpoint_events,
                )?;
            }
            let mut g = self.inner();
            if !self.is_open() || g.open.instance != expected_instance {
                return Err(Error::Invalid("project_changed".into()));
            }
            if verify_doc_disk_target(
                &g.disk,
                &prepared.original_path,
                &prepared.original_file_hash,
                &prepared.original_id,
            )?
            .is_none()
            {
                return Err(Error::Conflict("scene_changed".into()));
            }

            let new_outcome = create_new_guarded(
                &mut g.disk,
                &prepared.new_path,
                &prepared.new_out_bytes,
                &mut |d| d.stat(&prepared.new_path).ok().flatten().is_none(),
            )?;
            let new_durability_warn = match new_outcome {
                GuardedOutcome::Written { durability_warning } => durability_warning,
                GuardedOutcome::Stale => {
                    return Err(Error::Conflict("split_destination_exists".into()));
                }
            };
            if new_durability_warn {
                g.rescan();
                return Err(Error::Io {
                    path: g.disk.abs(&prepared.new_path),
                    source: std::io::Error::other("split new scene durability warning"),
                });
            }
            let new_abs = g.disk.checked_abs(&prepared.new_path)?;
            let new_file_id = file_identity(&new_abs).ok();

            let orig_outcome = replace_guarded(
                &mut g.disk,
                &prepared.original_path,
                &prepared.original_out_bytes,
                &mut |d| {
                    verify_doc_disk_target(
                        d,
                        &prepared.original_path,
                        &prepared.original_file_hash,
                        &prepared.original_id,
                    )
                    .ok()
                    .flatten()
                    .is_some()
                },
            );
            let mut durability_warnings = Vec::new();
            match orig_outcome {
                Ok(GuardedOutcome::Written { durability_warning }) => {
                    if durability_warning {
                        durability_warnings.push(prepared.original_path.clone());
                    }
                }
                Ok(GuardedOutcome::Stale) => {
                    if let Some(fid) = new_file_id {
                        let _ = remove_file_by_verified_identity(&mut g, &prepared.new_path, fid);
                    }
                    g.rescan();
                    return Err(Error::Conflict("scene_changed".into()));
                }
                Err(e) => {
                    let orig_intact = verify_doc_disk_target(
                        &g.disk,
                        &prepared.original_path,
                        &prepared.original_file_hash,
                        &prepared.original_id,
                    )
                    .ok()
                    .flatten()
                    .is_some_and(|b| b == prepared.original_pre_bytes);
                    if orig_intact && let Some(fid) = new_file_id {
                        let _ = remove_file_by_verified_identity(&mut g, &prepared.new_path, fid);
                    }
                    g.rescan();
                    return Err(e);
                }
            }

            let mut order_post_hash = None;
            if durability_warnings.is_empty() {
                let pre_hash = prepared.parent_folder_pre.as_ref().map(|(_, h)| h.as_str());
                match write_folder_order_guarded(
                    &mut g,
                    &prepared.parent_id,
                    pre_hash,
                    &prepared.parent_folder_out,
                ) {
                    Ok(GuardedOutcome::Written { durability_warning }) => {
                        order_post_hash = Some(hash(&prepared.parent_folder_out));
                        if durability_warning {
                            durability_warnings.push(prepared.parent_folder_path.clone());
                        }
                    }
                    Ok(GuardedOutcome::Stale) | Err(_) => {
                        durability_warnings.push(prepared.parent_folder_path.clone());
                    }
                }
            }

            g.rescan();
            let undo_token = if durability_warnings.is_empty() {
                let tok = make_undo_token(&g);
                g.scene_undo = Some(SceneUndoRecord {
                    token: tok.clone(),
                    op: SceneUndoOp::Split(SplitUndo {
                        original_id: prepared.original_id.clone(),
                        original_path: prepared.original_path.clone(),
                        original_pre_bytes: prepared.original_pre_bytes,
                        original_post_hash: hash(&prepared.original_out_bytes),
                        new_id: prepared.new_id.clone(),
                        new_path: prepared.new_path.clone(),
                        new_post_hash: hash(&prepared.new_out_bytes),
                        parent_id: prepared.parent_id.clone(),
                        parent_folder_path: prepared.parent_folder_path.clone(),
                        parent_folder_pre_bytes: prepared.parent_folder_pre.map(|(b, _)| b),
                        parent_folder_post_hash: order_post_hash,
                    }),
                });
                Some(tok)
            } else {
                g.scene_undo = None;
                None
            };
            let tree = g.store.tree();
            let new_node = find_binder_node(&tree.manuscript, &prepared.new_id)
                .ok_or_else(|| Error::NotFound(prepared.new_id.clone()))?;
            Ok(SceneSplitResult {
                original_id: prepared.original_id,
                new_node,
                original_body: prepared.original_body,
                original_hash: prepared.original_body_hash,
                new_body: prepared.new_body,
                new_hash: prepared.new_body_hash,
                undo_token,
                durability_warnings,
                tree,
            })
        })();

        drop(slot);
        for ev in checkpoint_events {
            self.emit(ev);
        }
        let result = result?;
        self.emit_codex();
        Ok(result)
    }
}

impl Project {
    pub fn scene_split(
        &self,
        expected_instance: &str,
        id: &str,
        split_utf16: u32,
        new_title: &str,
        expected_body_hash: &str,
        expected_file_hash: Option<&str>,
    ) -> Result<SceneSplitResult> {
        self.shared.scene_split(
            expected_instance,
            id,
            split_utf16,
            new_title,
            expected_body_hash,
            expected_file_hash,
        )
    }
}
