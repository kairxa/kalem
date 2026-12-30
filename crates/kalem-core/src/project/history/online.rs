use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use git2::Oid;

use super::super::assets::doc_rough_assets;
use super::super::conflicts::safe_path;
use super::super::format::{FOLDER_FILE, Front};
use super::super::frontmatter;
use super::super::ids;
use super::super::naming::{plain_segment, stem_for_title};
use super::super::syncapply::in_scope;
use super::{Shared, Slot, all_docs};
use crate::Error;
use crate::diff::diff_bounded;
use crate::model::{
    CheckpointReason, DiffGranularity, DocChange, NodeKind, RestoreResult, VersionKind,
};
use crate::store::DocStore;
use crate::sync_model::{
    SyncOnlineBrowseFail, SyncOnlineFileKind, SyncOnlineFileState, SyncOnlineHistoryCompare,
    SyncOnlineHistoryFile, SyncOnlineHistoryRestoreResult, SyncOnlineRestoreFail,
    SyncOnlineRestoreMode,
};

pub const MAX_ONLINE_TEXT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SNAPSHOT_FILES: usize = 2_000;
pub const MAX_SNAPSHOT_OMITTED: usize = 200;
const MAX_LIVE_READ_BYTES: u64 = 24 * 1024 * 1024;
const MAX_DIFF_WORD_BYTES: usize = 256 * 1024;
const MAX_DIFF_CHAR_BYTES: usize = 64 * 1024;
const MAX_DIFF_TOKENS: usize = 40_000;
const MAX_DIFF_OPS: usize = 20_000;
const DIFF_DEADLINE: Duration = Duration::from_millis(250);
const MAX_TITLE_CHARS: usize = 120;
const MAX_SUFFIX_CHARS: usize = 48;
const MAX_LABEL_CHARS: usize = 120;

#[derive(Clone, Debug)]
pub struct ArchiveEntrySummary {
    pub size: u64,
    pub ident: Option<String>,
    pub blob_available: bool,
}

pub struct OnlineCompareInput<'a> {
    pub archive_path: &'a str,
    pub raw_bytes: &'a [u8],
    pub ident: Option<&'a str>,
    pub blob_id: &'a str,
    pub snapshot_fingerprint: &'a str,
    pub granularity: DiffGranularity,
}

pub struct OnlineRestoreInput<'a> {
    pub expected_instance: &'a str,
    pub archive_path: &'a str,
    pub raw_bytes: &'a [u8],
    pub ident: Option<&'a str>,
    pub actual_blob_id: &'a str,
    pub actual_snapshot_fingerprint: &'a str,
    pub expected_blob_id: &'a str,
    pub expected_snapshot_fingerprint: &'a str,
    pub mode: SyncOnlineRestoreMode,
    pub target_doc_id: Option<&'a str>,
    pub expected_live_hash: Option<&'a str>,
    pub allow_without_checkpoint: bool,
    pub copy_title_suffix: &'a str,
    pub version_label: &'a str,
}

fn is_markdown_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn classify_path(path: &str) -> Option<SyncOnlineFileKind> {
    if !in_scope(path) || !is_markdown_path(path) {
        return None;
    }
    if path.starts_with("manuscript/") && path.ends_with(".md") {
        Some(SyncOnlineFileKind::Scene)
    } else if path.starts_with("codex/") && path.ends_with(".md") {
        Some(SyncOnlineFileKind::Codex)
    } else if path.starts_with("research/") {
        Some(SyncOnlineFileKind::Research)
    } else {
        Some(SyncOnlineFileKind::Other)
    }
}

fn stem_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".markdown") {
        name[..name.len() - 9].to_string()
    } else if lower.ends_with(".md") {
        name[..name.len() - 3].to_string()
    } else {
        name.to_string()
    }
}

fn sanitize_line(text: &str, max_chars: usize) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

fn is_manuscript_path(path: &str) -> bool {
    path.starts_with("manuscript/") && path.ends_with(".md") && in_scope(path)
}

fn resolve_live_doc(
    store: &DocStore,
    archive_path: &str,
    ident: Option<&str>,
    kind: SyncOnlineFileKind,
) -> (SyncOnlineFileState, Option<String>, String) {
    if let Some(id) = ident
        && let Some(node) = store.nodes.get(id)
        && node.kind() == NodeKind::Doc
    {
        let kind_ok = match kind {
            SyncOnlineFileKind::Scene => {
                node.path.starts_with("manuscript/") || node.path.starts_with("trash/")
            }
            SyncOnlineFileKind::Codex => node.path.starts_with("codex/"),
            SyncOnlineFileKind::Research => node.path.starts_with("research/"),
            SyncOnlineFileKind::Other => true,
        };
        if kind_ok {
            let state = if node.in_trash {
                SyncOnlineFileState::Trashed
            } else {
                SyncOnlineFileState::Live
            };
            return (state, Some(node.id.clone()), node.title());
        }
    }
    if ident.is_none()
        && let Some(node) = store
            .nodes
            .values()
            .find(|n| n.kind() == NodeKind::Doc && n.path == archive_path)
        && node
            .doc()
            .ok()
            .is_some_and(|d| d.front.id.as_deref().is_none())
    {
        let state = if node.in_trash {
            SyncOnlineFileState::Trashed
        } else {
            SyncOnlineFileState::Live
        };
        return (state, Some(node.id.clone()), node.title());
    }
    (SyncOnlineFileState::Deleted, None, stem_of(archive_path))
}

fn parse_archived_doc(raw_bytes: &[u8]) -> std::result::Result<(String, Front), ()> {
    if std::str::from_utf8(raw_bytes).is_err() {
        return Err(());
    }
    match frontmatter::parse(raw_bytes) {
        Ok((split, front)) => {
            let body = std::str::from_utf8(split.body).map_err(|_| ())?.to_string();
            Ok((body, front))
        }
        Err(_) => {
            let split = frontmatter::split(raw_bytes);
            if split.has_frontmatter {
                Err(())
            } else {
                let body = std::str::from_utf8(split.body).map_err(|_| ())?.to_string();
                Ok((body, Front::default()))
            }
        }
    }
}

fn assemble_live_replacement(live_raw: &[u8], live_id: &str, body: &str) -> Option<Vec<u8>> {
    let (split, live_front) = match frontmatter::parse(live_raw) {
        Ok(pair) => pair,
        Err(_) => return None,
    };
    let out = if split.has_frontmatter {
        let gap = if !split.prefix.ends_with(b"\n") && !body.is_empty() {
            split.newline.as_bytes()
        } else {
            b""
        };
        [split.prefix, gap, body.as_bytes()].concat()
    } else if body.starts_with("---\n") || body.starts_with("---\r\n") {
        let mut front = live_front;
        front.id = Some(live_id.to_string());
        let mut bytes = front.to_block();
        bytes.extend_from_slice(body.as_bytes());
        bytes
    } else {
        [split.prefix, body.as_bytes()].concat()
    };
    let (check_split, check_front) = frontmatter::parse(&out).ok()?;
    if split.has_frontmatter && check_front.id.as_deref() != Some(live_id) {
        return None;
    }
    if !split.has_frontmatter
        && check_split.has_frontmatter
        && check_front.id.as_deref() != Some(live_id)
    {
        return None;
    }
    if check_split.body != body.as_bytes() {
        return None;
    }
    Some(out)
}

fn build_new_scene_bytes(
    archived_front: &Front,
    id: &str,
    title: &str,
    body: &str,
) -> Option<Vec<u8>> {
    let mut front = archived_front.clone();
    front.id = Some(id.to_string());
    front.title = Some(title.to_string());
    front.trashed_from = None;
    let mut out = front.to_block();
    out.extend_from_slice(body.as_bytes());
    let (check_split, check_front) = frontmatter::parse(&out).ok()?;
    if check_front.id.as_deref() != Some(id) || check_split.body != body.as_bytes() {
        return None;
    }
    Some(out)
}

fn hash_raw(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn verify_disk_target(
    disk: &super::super::Disk,
    rel: &str,
    expected_hash: &str,
    expected_id: &str,
) -> std::result::Result<Vec<u8>, SyncOnlineRestoreFail> {
    if !safe_path(disk, rel).unwrap_or(false) {
        return Err(SyncOnlineRestoreFail::InvalidScene);
    }
    let Some(bytes) = disk
        .read_regular_max_opt(rel, MAX_LIVE_READ_BYTES)
        .map_err(|_| SyncOnlineRestoreFail::Io)?
    else {
        return Err(SyncOnlineRestoreFail::TargetTrashedOrMissing);
    };
    if hash_raw(&bytes) != expected_hash {
        return Err(SyncOnlineRestoreFail::ChangedSinceCompare);
    }
    if let Ok((split, front)) = frontmatter::parse(&bytes)
        && split.has_frontmatter
        && front.id.as_deref().is_some_and(|id| id != expected_id)
    {
        return Err(SyncOnlineRestoreFail::ChangedSinceCompare);
    }
    Ok(bytes)
}

fn head_contains_exact(store: &mut crate::git::Store, rel: &str, disk_bytes: &[u8]) -> bool {
    let Some(head) = store.head() else {
        return false;
    };
    let Ok(tree) = store.tree_of(head) else {
        return false;
    };
    let Ok(files) = store.files_at(tree) else {
        return false;
    };
    let Some((_, oid)) = files.into_iter().find(|(path, _)| path == rel) else {
        return false;
    };
    Oid::hash_object(git2::ObjectType::Blob, disk_bytes).ok() == Some(oid)
}

fn candidate_filename(stem: &str, attempt: u32) -> String {
    let base = if !stem.is_empty() && plain_segment(stem, true) {
        stem
    } else {
        "scene"
    };
    if attempt == 0 {
        format!("{base}.md")
    } else {
        format!("{base}-{}.md", attempt + 1)
    }
}

impl Shared {
    pub fn map_online_history_files(
        &self,
        archive: &BTreeMap<String, ArchiveEntrySummary>,
    ) -> (Vec<SyncOnlineHistoryFile>, bool) {
        let g = self.inner();
        let binder_rank: HashMap<String, usize> = all_docs(&g.store)
            .into_iter()
            .enumerate()
            .map(|(idx, id)| (id, idx))
            .collect();
        let mut out = Vec::new();
        for (path, summary) in archive {
            let Some(kind) = classify_path(path) else {
                continue;
            };
            let (state, live_doc_id, title) =
                resolve_live_doc(&g.store, path, summary.ident.as_deref(), kind);
            out.push(SyncOnlineHistoryFile {
                archive_path: path.clone(),
                title,
                kind,
                state,
                live_doc_id,
                size: summary.size,
                blob_available: summary.blob_available,
                too_large_for_preview: summary.size > MAX_ONLINE_TEXT_BYTES as u64,
            });
        }
        out.sort_by(|a, b| {
            let kind_rank = |k: SyncOnlineFileKind| match k {
                SyncOnlineFileKind::Scene => 0u8,
                SyncOnlineFileKind::Codex => 1,
                SyncOnlineFileKind::Research => 2,
                SyncOnlineFileKind::Other => 3,
            };
            let doc_rank = |f: &SyncOnlineHistoryFile| {
                f.live_doc_id
                    .as_ref()
                    .and_then(|id| binder_rank.get(id).copied())
                    .unwrap_or(usize::MAX)
            };
            (kind_rank(a.kind), doc_rank(a), &a.archive_path).cmp(&(
                kind_rank(b.kind),
                doc_rank(b),
                &b.archive_path,
            ))
        });
        let truncated = out.len() > MAX_SNAPSHOT_FILES;
        if truncated {
            out.truncate(MAX_SNAPSHOT_FILES);
        }
        (out, truncated)
    }

    pub fn compare_online_history_file(
        &self,
        input: OnlineCompareInput<'_>,
    ) -> std::result::Result<SyncOnlineHistoryCompare, SyncOnlineBrowseFail> {
        let Some(kind) = classify_path(input.archive_path) else {
            return Err(SyncOnlineBrowseFail::NotFound);
        };
        if input.raw_bytes.len() > MAX_ONLINE_TEXT_BYTES {
            return Err(SyncOnlineBrowseFail::TooLarge);
        }
        let (archived_body, archived_front) = parse_archived_doc(input.raw_bytes)
            .map_err(|_| SyncOnlineBrowseFail::BinaryOrInvalidUtf8)?;
        let archived_title = archived_front
            .title
            .as_deref()
            .map(|t| sanitize_line(t, MAX_TITLE_CHARS))
            .filter(|t| !t.is_empty());

        let local_history_on = self.history_on();
        let sync_paused = self.flush_refused();

        let (
            live_state,
            live_doc_id,
            live_title,
            live_body,
            expected_live_hash,
            missing_rough_refs,
        ) = {
            let g = self.inner();
            let (state, doc_id, title) =
                resolve_live_doc(&g.store, input.archive_path, input.ident, kind);
            let mut live_body = String::new();
            let mut expected_hash = None;
            if let Some(id) = doc_id.as_deref()
                && let Some(node) = g.store.nodes.get(id)
                && safe_path(&g.disk, &node.path).unwrap_or(false)
                && let Ok(Some(bytes)) =
                    g.disk.read_regular_max_opt(&node.path, MAX_LIVE_READ_BYTES)
            {
                expected_hash = Some(hash_raw(&bytes));
                let s = frontmatter::split_doc(&bytes);
                live_body = String::from_utf8_lossy(s.body).into_owned();
            }
            let roughs = doc_rough_assets(input.archive_path, &archived_body);
            let missing = roughs
                .into_iter()
                .filter(|rel| !matches!(g.disk.stat(rel), Ok(Some(e)) if e.is_file))
                .count() as u32;
            (
                state,
                doc_id,
                (state != SyncOnlineFileState::Deleted).then_some(title),
                live_body,
                expected_hash,
                missing,
            )
        };

        let max_diff_bytes = match input.granularity {
            DiffGranularity::Word => MAX_DIFF_WORD_BYTES,
            DiffGranularity::Char => MAX_DIFF_CHAR_BYTES,
        };
        let deadline = Instant::now() + DIFF_DEADLINE;
        let diff = diff_bounded(
            &archived_body,
            &live_body,
            input.granularity,
            max_diff_bytes,
            MAX_DIFF_TOKENS,
            MAX_DIFF_OPS,
            deadline,
        );
        let diff_skipped_too_large = diff.is_none();
        let archived_text = (diff_skipped_too_large
            || live_state != SyncOnlineFileState::Live
            || kind != SyncOnlineFileKind::Scene)
            .then_some(archived_body);
        Ok(SyncOnlineHistoryCompare {
            archive_path: input.archive_path.to_string(),
            archived_title,
            blob_id: input.blob_id.to_string(),
            snapshot_fingerprint: input.snapshot_fingerprint.to_string(),
            live_doc_id,
            live_title,
            live_state,
            expected_live_hash,
            local_history_on,
            sync_paused,
            missing_rough_refs,
            is_body_only_metadata_note: matches!(
                kind,
                SyncOnlineFileKind::Codex | SyncOnlineFileKind::Research
            ),
            diff,
            diff_skipped_too_large,
            archived_text,
        })
    }

    pub fn restore_online_history_scene(
        &self,
        input: OnlineRestoreInput<'_>,
        authorize: impl Fn() -> bool,
    ) -> SyncOnlineHistoryRestoreResult {
        if !self.is_open() {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse {
                    reason: SyncOnlineBrowseFail::StaleBinding,
                },
            };
        }
        if input.actual_blob_id != input.expected_blob_id
            || input.actual_snapshot_fingerprint != input.expected_snapshot_fingerprint
        {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::ChangedSinceCompare,
            };
        }
        if !is_manuscript_path(input.archive_path) {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::InvalidScene,
            };
        }
        if input.raw_bytes.len() > MAX_ONLINE_TEXT_BYTES {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse {
                    reason: SyncOnlineBrowseFail::TooLarge,
                },
            };
        }
        let Ok((archived_body, archived_front)) = parse_archived_doc(input.raw_bytes) else {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::InvalidScene,
            };
        };
        match input.mode {
            SyncOnlineRestoreMode::ReplaceScene => {
                self.restore_online_replace(&input, &archived_body, &authorize)
            }
            SyncOnlineRestoreMode::SaveAsNewScene => {
                self.restore_online_save_as_new(&input, &archived_front, &archived_body, &authorize)
            }
        }
    }

    fn restore_online_replace(
        &self,
        input: &OnlineRestoreInput<'_>,
        archived_body: &str,
        authorize: &impl Fn() -> bool,
    ) -> SyncOnlineHistoryRestoreResult {
        let Some(expected_hash) = input.expected_live_hash.filter(|h| !h.is_empty()) else {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::ChangedSinceCompare,
            };
        };
        let mut slot = self.store();
        let (doc_id, live_path, initial_bytes) = {
            let g = self.inner();
            let (state, resolved_id, _) = resolve_live_doc(
                &g.store,
                input.archive_path,
                input.ident,
                SyncOnlineFileKind::Scene,
            );
            if state != SyncOnlineFileState::Live {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::TargetTrashedOrMissing,
                };
            }
            let Some(doc_id) = resolved_id else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::TargetTrashedOrMissing,
                };
            };
            if input.target_doc_id.is_some_and(|want| want != doc_id) {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::ChangedSinceCompare,
                };
            }
            let Some(node) = g.store.nodes.get(&doc_id) else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::TargetTrashedOrMissing,
                };
            };
            if node.in_trash || !node.path.starts_with("manuscript/") {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::TargetTrashedOrMissing,
                };
            }
            let bytes = match verify_disk_target(&g.disk, &node.path, expected_hash, &doc_id) {
                Ok(b) => b,
                Err(reason) => return SyncOnlineHistoryRestoreResult::Fail { reason },
            };
            (doc_id, node.path.clone(), bytes)
        };
        if self.flush_refused() {
            return SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::SyncPaused,
            };
        }
        let checkpoint = match &mut *slot {
            Slot::On(_) => {
                let cp = match self.checkpoint_locked(&mut slot, CheckpointReason::BeforeRestore) {
                    Ok(v) => v,
                    Err(_) => {
                        return SyncOnlineHistoryRestoreResult::Fail {
                            reason: if self.flush_refused() {
                                SyncOnlineRestoreFail::SyncPaused
                            } else {
                                SyncOnlineRestoreFail::Io
                            },
                        };
                    }
                };
                let protected = slot
                    .on()
                    .is_ok_and(|store| head_contains_exact(store, &live_path, &initial_bytes));
                if !protected {
                    return SyncOnlineHistoryRestoreResult::Fail {
                        reason: SyncOnlineRestoreFail::UnprotectedTarget,
                    };
                }
                cp
            }
            Slot::Off(_) => {
                if !input.allow_without_checkpoint {
                    return SyncOnlineHistoryRestoreResult::Fail {
                        reason: SyncOnlineRestoreFail::CheckpointRequired,
                    };
                }
                None
            }
        };

        let mut durability_warning = false;
        let (changed, tree) = {
            let mut g = self.inner();
            if g.open.instance != input.expected_instance {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::Browse {
                        reason: SyncOnlineBrowseFail::StaleBinding,
                    },
                };
            }
            let Some(node) = g.store.nodes.get(&doc_id) else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::TargetTrashedOrMissing,
                };
            };
            if node.in_trash || node.path != live_path {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::ChangedSinceCompare,
                };
            }
            let current_bytes =
                match verify_disk_target(&g.disk, &live_path, expected_hash, &doc_id) {
                    Ok(b) => b,
                    Err(reason) => return SyncOnlineHistoryRestoreResult::Fail { reason },
                };
            let Some(out_bytes) = assemble_live_replacement(&current_bytes, &doc_id, archived_body)
            else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::InvalidScene,
                };
            };
            let abs = match g.disk.checked_abs(&live_path) {
                Ok(p) => p,
                Err(_) => {
                    return SyncOnlineHistoryRestoreResult::Fail {
                        reason: SyncOnlineRestoreFail::InvalidScene,
                    };
                }
            };
            let mut guard_denied = None;
            let write_res = g
                .disk
                .fs
                .write_replace_strict_guarded(&abs, &out_bytes, &mut || {
                    if let Err(reason) =
                        verify_disk_target(&g.disk, &live_path, expected_hash, &doc_id)
                    {
                        guard_denied = Some(reason);
                        return false;
                    }
                    if !authorize() {
                        guard_denied = Some(SyncOnlineRestoreFail::Browse {
                            reason: SyncOnlineBrowseFail::StaleBinding,
                        });
                        return false;
                    }
                    true
                });
            match write_res {
                Ok(true) => {}
                Ok(false) => {
                    return SyncOnlineHistoryRestoreResult::Fail {
                        reason: guard_denied.unwrap_or(SyncOnlineRestoreFail::ChangedSinceCompare),
                    };
                }
                Err(_) => {
                    let landed = g
                        .disk
                        .read_regular_max_opt(&live_path, MAX_LIVE_READ_BYTES)
                        .ok()
                        .flatten()
                        .is_some_and(|b| b == out_bytes);
                    if landed {
                        durability_warning = true;
                    } else {
                        return SyncOnlineHistoryRestoreResult::Fail {
                            reason: SyncOnlineRestoreFail::Io,
                        };
                    }
                }
            }
            g.disk.record_write(&live_path, abs, &out_bytes);
            if g.set_doc(&doc_id, &live_path, &out_bytes).is_err() {
                g.rescan();
            }
            let changed = g
                .store
                .get(&doc_id)
                .and_then(|n| n.doc())
                .ok()
                .map(|doc| {
                    vec![DocChange {
                        id: doc_id.clone(),
                        hash: doc.hash.clone(),
                        counts: doc.counts,
                    }]
                })
                .unwrap_or_default();
            (changed, g.store.tree())
        };

        let label = sanitize_line(input.version_label, MAX_LABEL_CHARS);
        let label_opt = (!label.is_empty()).then_some(label.as_str());
        let (version, post_commit_warning) = match &mut *slot {
            Slot::On(_) => {
                match self.commit_locked(&mut slot, VersionKind::Restore, None, label_opt, false) {
                    Ok(v) => (v, false),
                    Err(_) => (None, true),
                }
            }
            Slot::Off(_) => (None, false),
        };
        SyncOnlineHistoryRestoreResult::Ok {
            restore: Box::new(RestoreResult {
                checkpoint,
                version,
                changed,
                tree,
            }),
            restored_doc_id: doc_id,
            created_new: false,
            post_commit_warning,
            order_warning: false,
            durability_warning,
        }
    }

    fn restore_online_save_as_new(
        &self,
        input: &OnlineRestoreInput<'_>,
        archived_front: &Front,
        archived_body: &str,
        authorize: &impl Fn() -> bool,
    ) -> SyncOnlineHistoryRestoreResult {
        let mut slot = self.store();
        let base_title = archived_front
            .title
            .as_deref()
            .map(|t| sanitize_line(t, MAX_TITLE_CHARS))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| sanitize_line(&stem_of(input.archive_path), MAX_TITLE_CHARS));
        let suffix = sanitize_line(input.copy_title_suffix, MAX_SUFFIX_CHARS);
        let full_title = if suffix.is_empty() {
            base_title.clone()
        } else {
            sanitize_line(&format!("{base_title} ({suffix})"), MAX_TITLE_CHARS)
        };
        let title = if full_title.is_empty() {
            "Scene".to_string()
        } else {
            full_title
        };

        let mut durability_warning = false;
        let mut order_warning = false;
        let (new_id, changed, tree) = {
            let mut g = self.inner();
            if g.open.instance != input.expected_instance {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::Browse {
                        reason: SyncOnlineBrowseFail::StaleBinding,
                    },
                };
            }
            let manuscript_id = g.store.manuscript.clone();
            let Some(manuscript_dir) = g.store.nodes.get(&manuscript_id).map(|n| n.path.clone())
            else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::Io,
                };
            };
            let folder_yaml = format!("{manuscript_dir}/{FOLDER_FILE}");
            if !safe_path(&g.disk, &manuscript_dir).unwrap_or(false)
                || !safe_path(&g.disk, &folder_yaml).unwrap_or(false)
            {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::InvalidScene,
                };
            }
            let new_id = ids::new_id(|s| g.store.nodes.contains_key(s));
            let Some(out_bytes) =
                build_new_scene_bytes(archived_front, &new_id, &title, archived_body)
            else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::InvalidScene,
                };
            };
            let stem = stem_for_title(&title);
            let mut installed_rel = None;
            let mut installed_abs = None;
            for attempt in 0..999u32 {
                let rel = format!("{manuscript_dir}/{}", candidate_filename(&stem, attempt));
                if !safe_path(&g.disk, &rel).unwrap_or(false) {
                    return SyncOnlineHistoryRestoreResult::Fail {
                        reason: SyncOnlineRestoreFail::InvalidScene,
                    };
                }
                let abs = match g.disk.checked_abs(&rel) {
                    Ok(p) => p,
                    Err(_) => {
                        return SyncOnlineHistoryRestoreResult::Fail {
                            reason: SyncOnlineRestoreFail::InvalidScene,
                        };
                    }
                };
                let mut auth_failed = false;
                let res = g
                    .disk
                    .fs
                    .write_new_strict_guarded(&abs, &out_bytes, &mut || {
                        if !safe_path(&g.disk, &rel).unwrap_or(false) {
                            return false;
                        }
                        if !authorize() {
                            auth_failed = true;
                            return false;
                        }
                        true
                    });
                match res {
                    Ok(true) => {
                        installed_rel = Some(rel);
                        installed_abs = Some(abs);
                        break;
                    }
                    Ok(false) => {
                        return SyncOnlineHistoryRestoreResult::Fail {
                            reason: if auth_failed {
                                SyncOnlineRestoreFail::Browse {
                                    reason: SyncOnlineBrowseFail::StaleBinding,
                                }
                            } else {
                                SyncOnlineRestoreFail::InvalidScene
                            },
                        };
                    }
                    Err(Error::AlreadyExists(_)) => continue,
                    Err(_) => {
                        let landed = g
                            .disk
                            .read_regular_max_opt(&rel, MAX_LIVE_READ_BYTES)
                            .ok()
                            .flatten()
                            .is_some_and(|b| b == out_bytes);
                        if landed {
                            durability_warning = true;
                            installed_rel = Some(rel);
                            installed_abs = Some(abs);
                            break;
                        }
                        return SyncOnlineHistoryRestoreResult::Fail {
                            reason: SyncOnlineRestoreFail::Io,
                        };
                    }
                }
            }
            let (Some(rel), Some(abs)) = (installed_rel, installed_abs) else {
                return SyncOnlineHistoryRestoreResult::Fail {
                    reason: SyncOnlineRestoreFail::Io,
                };
            };
            g.disk.record_write(&rel, abs, &out_bytes);
            if let Some(mut order) = g
                .store
                .nodes
                .get(&manuscript_id)
                .map(|n| n.children.clone())
            {
                order.push(new_id.clone());
                if g.write_order(&manuscript_id, &order).is_err() {
                    order_warning = true;
                }
            }
            g.rescan();
            let changed = g
                .store
                .get(&new_id)
                .and_then(|n| n.doc())
                .ok()
                .map(|doc| {
                    vec![DocChange {
                        id: new_id.clone(),
                        hash: doc.hash.clone(),
                        counts: doc.counts,
                    }]
                })
                .unwrap_or_default();
            (new_id, changed, g.store.tree())
        };

        let (version, post_commit_warning) = match &mut *slot {
            Slot::On(_) if !self.flush_refused() => match self.commit_locked(
                &mut slot,
                VersionKind::Checkpoint,
                Some(CheckpointReason::Manual),
                None,
                false,
            ) {
                Ok(v) => (v, false),
                Err(_) => (None, true),
            },
            _ => (None, false),
        };
        SyncOnlineHistoryRestoreResult::Ok {
            restore: Box::new(RestoreResult {
                checkpoint: None,
                version,
                changed,
                tree,
            }),
            restored_doc_id: new_id,
            created_new: true,
            post_commit_warning,
            order_warning,
            durability_warning,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::project::{HistoryConfig, Project};

    fn open_project_with_history() -> (tempfile::TempDir, Project, String, String) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("book");
        let mut project = Project::create(&root, "Book").unwrap();
        let mut cfg = HistoryConfig::new(tmp.path().join("repos"));
        cfg.worker = false;
        cfg.env = Arc::new(|_| None);
        cfg.windows = false;
        project.set_history(cfg);
        let manuscript = project.binder_tree().unwrap().manuscript.id;
        let created = project
            .node_create(&manuscript, NodeKind::Doc, "Opening", None, None)
            .unwrap();
        let initial_hash = project.doc_read(&created.id).unwrap().hash;
        project
            .doc_write(&created.id, "Current live draft.", &initial_hash)
            .unwrap();
        let path = project.shared().sync_node_path(&created.id).unwrap();
        (tmp, project, created.id, path)
    }

    #[test]
    fn compare_and_replace_rejects_external_change_and_revoked_auth() {
        let (_tmp, mut project, doc_id, path) = open_project_with_history();
        let shared = project.shared();
        let archived = format!("---\nid: {doc_id}\ntitle: Opening\n---\nArchived older draft.");
        let cmp = shared
            .compare_online_history_file(OnlineCompareInput {
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&doc_id),
                blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                snapshot_fingerprint: "fp-1",
                granularity: DiffGranularity::Word,
            })
            .unwrap();
        let live_hash = cmp.expected_live_hash.clone().unwrap();
        assert_eq!(cmp.live_state, SyncOnlineFileState::Live);
        assert!(cmp.diff.is_some());

        let inst = shared.sync_save_stamp().instance;
        let revoked = shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: &inst,
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&doc_id),
                actual_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                actual_snapshot_fingerprint: "fp-1",
                expected_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                expected_snapshot_fingerprint: "fp-1",
                mode: SyncOnlineRestoreMode::ReplaceScene,
                target_doc_id: Some(&doc_id),
                expected_live_hash: Some(&live_hash),
                allow_without_checkpoint: false,
                copy_title_suffix: "from online History",
                version_label: "Draft 1",
            },
            || false,
        );
        assert!(matches!(
            revoked,
            SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse {
                    reason: SyncOnlineBrowseFail::StaleBinding
                }
            }
        ));

        let cur_hash = project.doc_read(&doc_id).unwrap().hash;
        project
            .doc_write(&doc_id, "Changed externally before restore.", &cur_hash)
            .unwrap();
        let stale = shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: &inst,
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&doc_id),
                actual_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                actual_snapshot_fingerprint: "fp-1",
                expected_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                expected_snapshot_fingerprint: "fp-1",
                mode: SyncOnlineRestoreMode::ReplaceScene,
                target_doc_id: Some(&doc_id),
                expected_live_hash: Some(&live_hash),
                allow_without_checkpoint: false,
                copy_title_suffix: "from online History",
                version_label: "Draft 1",
            },
            || true,
        );
        assert!(matches!(
            stale,
            SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::ChangedSinceCompare
            }
        ));
    }

    #[test]
    fn save_as_new_preserves_comic_frontmatter_and_handles_dash_body() {
        let (_tmp, project, _, _) = open_project_with_history();
        let shared = project.shared();
        let archived = "---\nid: deleted-comic-id\ntitle: Chapter 4\ntype: comic\ncompile: false\nstatus: draft\nsynopsis: Rooftop chase\nkeywords: [rain, night]\n---\n---\nnot frontmatter\n---\n## Page\n\n### Panel\nDialogue.";
        let inst = shared.sync_save_stamp().instance;
        let res = shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: &inst,
                archive_path: "manuscript/chapter-4.md",
                raw_bytes: archived.as_bytes(),
                ident: Some("deleted-comic-id"),
                actual_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                actual_snapshot_fingerprint: "fp-comic",
                expected_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                expected_snapshot_fingerprint: "fp-comic",
                mode: SyncOnlineRestoreMode::SaveAsNewScene,
                target_doc_id: None,
                expected_live_hash: None,
                allow_without_checkpoint: false,
                copy_title_suffix: "from online History",
                version_label: "Snapshot",
            },
            || true,
        );
        let SyncOnlineHistoryRestoreResult::Ok {
            restored_doc_id,
            created_new,
            ..
        } = res
        else {
            panic!("expected Ok restore, got {res:?}");
        };
        assert!(created_new);
        assert_ne!(restored_doc_id, "deleted-comic-id");
        let read = project.doc_read(&restored_doc_id).unwrap();
        assert!(read.body.starts_with("---\nnot frontmatter\n---"));
        let g = shared.inner();
        let node = g.store.get(&restored_doc_id).unwrap();
        let doc = node.doc().unwrap();
        assert_eq!(doc.front.doc_type().as_deref(), Some("comic"));
        assert_eq!(
            doc.front.extra.get("compile"),
            Some(&serde_json::Value::Bool(false))
        );
        assert_eq!(doc.front.status.as_deref(), Some("draft"));
        assert_eq!(
            doc.front.keywords,
            vec!["rain".to_string(), "night".to_string()]
        );
    }

    #[test]
    fn replace_without_history_requires_explicit_consent_and_diff_bounds_large_text() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("book-no-hist");
        let mut project = Project::create(&root, "Book").unwrap();
        let manuscript = project.binder_tree().unwrap().manuscript.id;
        let created = project
            .node_create(&manuscript, NodeKind::Doc, "Solo", None, None)
            .unwrap();
        let initial_hash = project.doc_read(&created.id).unwrap().hash;
        project
            .doc_write(&created.id, "Live text.", &initial_hash)
            .unwrap();
        let shared = project.shared();
        let path = shared.sync_node_path(&created.id).unwrap();
        let archived = format!("---\nid: {}\ntitle: Solo\n---\nOld text.", created.id);
        let cmp = shared
            .compare_online_history_file(OnlineCompareInput {
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&created.id),
                blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                snapshot_fingerprint: "fp-no-hist",
                granularity: DiffGranularity::Word,
            })
            .unwrap();
        assert!(!cmp.local_history_on);
        let live_hash = cmp.expected_live_hash.unwrap();

        let inst = shared.sync_save_stamp().instance;
        let refused = shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: &inst,
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&created.id),
                actual_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                actual_snapshot_fingerprint: "fp-no-hist",
                expected_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                expected_snapshot_fingerprint: "fp-no-hist",
                mode: SyncOnlineRestoreMode::ReplaceScene,
                target_doc_id: Some(&created.id),
                expected_live_hash: Some(&live_hash),
                allow_without_checkpoint: false,
                copy_title_suffix: "from online History",
                version_label: "Snapshot",
            },
            || true,
        );
        assert!(matches!(
            refused,
            SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::CheckpointRequired
            }
        ));

        let big = format!(
            "---\nid: {}\ntitle: Solo\n---\n{}",
            created.id,
            "word ".repeat(70_000)
        );
        let cmp_big = shared
            .compare_online_history_file(OnlineCompareInput {
                archive_path: &path,
                raw_bytes: big.as_bytes(),
                ident: Some(&created.id),
                blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                snapshot_fingerprint: "fp-big",
                granularity: DiffGranularity::Word,
            })
            .unwrap();
        assert!(cmp_big.diff.is_none());
        assert!(cmp_big.diff_skipped_too_large);
        assert!(cmp_big.archived_text.is_some());

        let allowed = shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: &inst,
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&created.id),
                actual_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                actual_snapshot_fingerprint: "fp-no-hist",
                expected_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                expected_snapshot_fingerprint: "fp-no-hist",
                mode: SyncOnlineRestoreMode::ReplaceScene,
                target_doc_id: Some(&created.id),
                expected_live_hash: Some(&live_hash),
                allow_without_checkpoint: true,
                copy_title_suffix: "from online History",
                version_label: "Snapshot",
            },
            || shared.is_open(),
        );
        assert!(matches!(
            allowed,
            SyncOnlineHistoryRestoreResult::Ok {
                created_new: false,
                ..
            }
        ));
        assert_eq!(project.doc_read(&created.id).unwrap().body, "Old text.");

        let wrong_inst = shared.restore_online_history_scene(
            OnlineRestoreInput {
                expected_instance: "wrong-instance",
                archive_path: &path,
                raw_bytes: archived.as_bytes(),
                ident: Some(&created.id),
                actual_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                actual_snapshot_fingerprint: "fp-no-hist",
                expected_blob_id: "b/aaaaaaaaaaaaaaaaaaaaaaaaaa",
                expected_snapshot_fingerprint: "fp-no-hist",
                mode: SyncOnlineRestoreMode::SaveAsNewScene,
                target_doc_id: None,
                expected_live_hash: None,
                allow_without_checkpoint: false,
                copy_title_suffix: "from online History",
                version_label: "Snapshot",
            },
            || shared.is_open(),
        );
        assert!(matches!(
            wrong_inst,
            SyncOnlineHistoryRestoreResult::Fail {
                reason: SyncOnlineRestoreFail::Browse {
                    reason: SyncOnlineBrowseFail::StaleBinding
                }
            }
        ));
    }
}
