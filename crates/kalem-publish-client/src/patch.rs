use std::collections::{BTreeMap, BTreeSet};

use crate::errors::PublishErrorCode;
use crate::wire::{
    ManifestNodeMove, ManifestNodeUpsert, PublishPreflightOps, ReleaseMode, ScopeKind,
    SiteMetadata, SiteSnapshotResponse, SnapshotNodeSummary,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeError {
    pub code: PublishErrorCode,
    pub reason: String,
}

pub fn apply_manifest_ops(
    base_nodes: &BTreeMap<String, ManifestNodeUpsert>,
    mode: ReleaseMode,
    ops: &PublishPreflightOps,
    max_nodes: usize,
) -> Result<BTreeMap<String, ManifestNodeUpsert>, TreeError> {
    if mode == ReleaseMode::Full && (!ops.moves.is_empty() || !ops.deletes.is_empty()) {
        return Err(TreeError {
            code: PublishErrorCode::InvalidTree,
            reason: "mode=\"full\" must not include moves or deletes".to_string(),
        });
    }

    let mut nodes: BTreeMap<String, ManifestNodeUpsert> = match mode {
        ReleaseMode::Patch => base_nodes.clone(),
        ReleaseMode::Full => BTreeMap::new(),
    };

    apply_deletes(&mut nodes, &ops.deletes)?;
    apply_upserts(&mut nodes, &ops.upserts)?;
    apply_moves(&mut nodes, &ops.moves)?;

    if nodes.len() > max_nodes {
        return Err(TreeError {
            code: PublishErrorCode::QuotaNodes,
            reason: format!("node count {} exceeds {max_nodes}", nodes.len()),
        });
    }

    validate_tree(&nodes)?;
    Ok(nodes)
}

fn apply_deletes(
    nodes: &mut BTreeMap<String, ManifestNodeUpsert>,
    deletes: &[String],
) -> Result<(), TreeError> {
    if deletes.is_empty() {
        return Ok(());
    }
    for target_id in deletes {
        if !nodes.contains_key(target_id) {
            return Err(TreeError {
                code: PublishErrorCode::InvalidTree,
                reason: format!("delete target missing: {target_id}"),
            });
        }
    }
    let mut children_by_parent: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, node) in nodes.iter() {
        if let Some(pid) = &node.parent_id {
            children_by_parent
                .entry(pid.clone())
                .or_default()
                .push(id.clone());
        }
    }
    let mut stack: Vec<String> = deletes.to_vec();
    while let Some(cur) = stack.pop() {
        if nodes.remove(&cur).is_none() {
            continue;
        }
        if let Some(children) = children_by_parent.get(&cur) {
            for child in children {
                stack.push(child.clone());
            }
        }
    }
    Ok(())
}

fn apply_upserts(
    nodes: &mut BTreeMap<String, ManifestNodeUpsert>,
    upserts: &[ManifestNodeUpsert],
) -> Result<(), TreeError> {
    let mut seen = BTreeSet::new();
    for upsert in upserts {
        if !seen.insert(upsert.node_id.as_str()) {
            return Err(TreeError {
                code: PublishErrorCode::InvalidTree,
                reason: format!("duplicate upsert nodeId: {}", upsert.node_id),
            });
        }
        nodes.insert(upsert.node_id.clone(), upsert.clone());
    }
    Ok(())
}

fn apply_moves(
    nodes: &mut BTreeMap<String, ManifestNodeUpsert>,
    moves: &[ManifestNodeMove],
) -> Result<(), TreeError> {
    let mut seen = BTreeSet::new();
    for mv in moves {
        if !seen.insert(mv.node_id.as_str()) {
            return Err(TreeError {
                code: PublishErrorCode::InvalidTree,
                reason: format!("duplicate move nodeId: {}", mv.node_id),
            });
        }
        let Some(existing) = nodes.get_mut(&mv.node_id) else {
            return Err(TreeError {
                code: PublishErrorCode::InvalidTree,
                reason: format!("move target missing: {}", mv.node_id),
            });
        };
        existing.parent_id = mv.parent_id.clone();
        existing.sort_order = mv.sort_order;
        if let Some(slug) = &mv.slug {
            existing.slug = slug.clone();
        }
    }
    Ok(())
}

fn validate_tree(nodes: &BTreeMap<String, ManifestNodeUpsert>) -> Result<(), TreeError> {
    let mut color: BTreeMap<&str, u8> = BTreeMap::new();
    let mut sibling_slugs: BTreeSet<(Option<&str>, &str)> = BTreeSet::new();

    for node in nodes.values() {
        if let Some(pid) = &node.parent_id
            && !nodes.contains_key(pid)
        {
            return Err(TreeError {
                code: PublishErrorCode::InvalidTree,
                reason: format!("missing parentId {pid} for node {}", node.node_id),
            });
        }
        let key = (node.parent_id.as_deref(), node.slug.as_str());
        if !sibling_slugs.insert(key) {
            return Err(TreeError {
                code: PublishErrorCode::InvalidTree,
                reason: format!(
                    "duplicate sibling slug \"{}\" under {}",
                    node.slug,
                    node.parent_id.as_deref().unwrap_or("root")
                ),
            });
        }
        detect_cycle(&node.node_id, nodes, &mut color)?;
    }
    Ok(())
}

fn detect_cycle<'a>(
    start_id: &'a str,
    nodes: &'a BTreeMap<String, ManifestNodeUpsert>,
    color: &mut BTreeMap<&'a str, u8>,
) -> Result<(), TreeError> {
    if color.get(start_id) == Some(&2) {
        return Ok(());
    }
    let mut trail = Vec::new();
    let mut cursor: Option<&str> = Some(start_id);
    while let Some(cur) = cursor {
        match color.get(cur) {
            Some(1) => {
                return Err(TreeError {
                    code: PublishErrorCode::InvalidTree,
                    reason: format!("cycle detected involving {cur}"),
                });
            }
            Some(2) => break,
            _ => {
                color.insert(cur, 1);
                trail.push(cur);
                cursor = nodes.get(cur).and_then(|n| n.parent_id.as_deref());
            }
        }
    }
    for id in trail {
        color.insert(id, 2);
    }
    Ok(())
}

#[must_use]
pub fn snapshot_node_to_upsert(node: &SnapshotNodeSummary) -> ManifestNodeUpsert {
    ManifestNodeUpsert {
        node_id: node.node_id.clone(),
        parent_id: node.parent_id.clone(),
        kind: node.kind.clone(),
        slug: node.slug.clone(),
        title: node.title.clone(),
        sort_order: node.sort_order,
        word_count: node.word_count,
        html_sha256: node.html_sha256.clone(),
        html_bytes: node.html_bytes,
        content_kind: if node.content_kind == "pages" {
            Some("pages".to_string())
        } else {
            None
        },
        pages_sha256: node.pages_sha256.clone(),
        page_count: if node.content_kind == "pages" {
            Some(node.page_count)
        } else {
            None
        },
        reading_mode: node.reading_mode.clone(),
        cover_offset: node.cover_offset,
        published_at: node.published_at,
        updated_at: node.updated_at,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltOps {
    pub mode: ReleaseMode,
    pub scope_kind: ScopeKind,
    pub ops: PublishPreflightOps,
}

pub fn build_minimal_ops(
    active_release_id: Option<&str>,
    live_kalem_nodes: &BTreeMap<String, ManifestNodeUpsert>,
    desired_nodes: &BTreeMap<String, ManifestNodeUpsert>,
    metadata_changed: bool,
) -> BuiltOps {
    if active_release_id.is_none() {
        let mut upserts: Vec<ManifestNodeUpsert> = desired_nodes.values().cloned().collect();
        upserts.sort_by(|a, b| a.node_id.cmp(&b.node_id));
        return BuiltOps {
            mode: ReleaseMode::Full,
            scope_kind: ScopeKind::Book,
            ops: PublishPreflightOps {
                upserts,
                moves: Vec::new(),
                deletes: Vec::new(),
            },
        };
    }

    let mut upserts = Vec::new();
    let mut moves = Vec::new();
    let mut deletes = Vec::new();
    let mut touched_arc = false;

    for (id, live) in live_kalem_nodes {
        if !desired_nodes.contains_key(id) {
            let parent_also_deleted = live
                .parent_id
                .as_ref()
                .is_some_and(|pid| !desired_nodes.contains_key(pid));
            if !parent_also_deleted {
                if live.kind == "arc" {
                    touched_arc = true;
                }
                deletes.push(id.clone());
            }
        }
    }

    for (id, desired) in desired_nodes {
        match live_kalem_nodes.get(id) {
            None => {
                if desired.kind == "arc" {
                    touched_arc = true;
                }
                upserts.push(desired.clone());
            }
            Some(live) => {
                let content_changed = live.title != desired.title
                    || live.kind != desired.kind
                    || live.word_count != desired.word_count
                    || live.html_sha256 != desired.html_sha256
                    || live.html_bytes != desired.html_bytes;
                let placement_changed = live.parent_id != desired.parent_id
                    || live.sort_order != desired.sort_order
                    || live.slug != desired.slug;
                if content_changed {
                    if desired.kind == "arc" {
                        touched_arc = true;
                    }
                    upserts.push(desired.clone());
                } else if placement_changed {
                    if desired.kind == "arc" {
                        touched_arc = true;
                    }
                    moves.push(ManifestNodeMove {
                        node_id: id.clone(),
                        parent_id: desired.parent_id.clone(),
                        sort_order: desired.sort_order,
                        slug: (live.slug != desired.slug).then(|| desired.slug.clone()),
                    });
                }
            }
        }
    }

    upserts.sort_by(|a, b| a.node_id.cmp(&b.node_id));
    moves.sort_by(|a, b| a.node_id.cmp(&b.node_id));
    deletes.sort();

    let scope_kind = if metadata_changed {
        ScopeKind::Book
    } else if touched_arc {
        ScopeKind::Arc
    } else {
        ScopeKind::Chapter
    };

    BuiltOps {
        mode: ReleaseMode::Patch,
        scope_kind,
        ops: PublishPreflightOps {
            upserts,
            moves,
            deletes,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBaseCache {
    pub state: String,
    pub active_release_id: Option<String>,
    pub metadata: Option<SiteMetadata>,
    pub kalem_nodes: BTreeMap<String, ManifestNodeUpsert>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClashedChapter {
    pub node_id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebaseRefusal {
    RemoteOfflineOrTakenDown { remote_state: String },
    UnhydratedLocalCache,
    MetadataChanged,
    StructuralClash(Vec<ClashedChapter>),
    DryRunConflict(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebasedPlan {
    pub new_base_release_id: Option<String>,
    pub ops: PublishPreflightOps,
    pub scope_kind: ScopeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebaseOutcome {
    Clean(RebasedPlan),
    Refused(RebaseRefusal),
}

pub fn analyze_stale_base_rebase(
    local_cache: &LocalBaseCache,
    remote: &SiteSnapshotResponse,
    attempted_ops: &PublishPreflightOps,
    attempted_scope_kind: ScopeKind,
    max_nodes: usize,
) -> RebaseOutcome {
    if remote.state != "published" || remote.state != local_cache.state {
        return RebaseOutcome::Refused(RebaseRefusal::RemoteOfflineOrTakenDown {
            remote_state: remote.state.clone(),
        });
    }

    if local_cache.active_release_id.is_none() {
        return RebaseOutcome::Refused(RebaseRefusal::UnhydratedLocalCache);
    }

    if remote.metadata != local_cache.metadata {
        return RebaseOutcome::Refused(RebaseRefusal::MetadataChanged);
    }

    let mut remote_kalem = BTreeMap::new();
    let mut studio_root_slugs = BTreeSet::new();
    for node in &remote.nodes {
        if node.source == "kalem" {
            remote_kalem.insert(node.node_id.clone(), snapshot_node_to_upsert(node));
        } else if node.parent_id.is_none() {
            studio_root_slugs.insert(node.slug.clone());
        }
    }

    let remotely_changed = compute_remotely_changed(&local_cache.kalem_nodes, &remote_kalem);
    let affected_local =
        compute_affected_local(attempted_ops, &local_cache.kalem_nodes, &remote_kalem);

    let overlap: Vec<String> = affected_local
        .intersection(&remotely_changed)
        .cloned()
        .collect();
    if !overlap.is_empty() {
        let chapters = overlap
            .into_iter()
            .map(|node_id| {
                let title = attempted_ops
                    .upserts
                    .iter()
                    .find(|u| u.node_id == node_id)
                    .map(|u| u.title.clone())
                    .or_else(|| remote_kalem.get(&node_id).map(|n| n.title.clone()))
                    .or_else(|| {
                        local_cache
                            .kalem_nodes
                            .get(&node_id)
                            .map(|n| n.title.clone())
                    })
                    .unwrap_or_else(|| node_id.clone());
                ClashedChapter { node_id, title }
            })
            .collect();
        return RebaseOutcome::Refused(RebaseRefusal::StructuralClash(chapters));
    }

    let dry_run =
        match apply_manifest_ops(&remote_kalem, ReleaseMode::Patch, attempted_ops, max_nodes) {
            Ok(merged) => merged,
            Err(err) => {
                return RebaseOutcome::Refused(RebaseRefusal::DryRunConflict(err.reason));
            }
        };

    if dry_run.len() + remote.studio_node_count as usize > max_nodes {
        return RebaseOutcome::Refused(RebaseRefusal::DryRunConflict(
            "merged node count exceeds site quota".to_string(),
        ));
    }

    let mut sort_orders: BTreeSet<(Option<&str>, u32)> = BTreeSet::new();
    for node in dry_run.values() {
        if node.parent_id.is_none() && studio_root_slugs.contains(&node.slug) {
            return RebaseOutcome::Refused(RebaseRefusal::DryRunConflict(format!(
                "root slug \"{}\" collides with a Studio chapter",
                node.slug
            )));
        }
        if !sort_orders.insert((node.parent_id.as_deref(), node.sort_order)) {
            return RebaseOutcome::Refused(RebaseRefusal::DryRunConflict(format!(
                "sortOrder {} conflict under {}",
                node.sort_order,
                node.parent_id.as_deref().unwrap_or("root")
            )));
        }
    }

    let new_base_release_id = remote
        .last_commit_release_kalem
        .clone()
        .or_else(|| remote.active_release_id.clone());

    RebaseOutcome::Clean(RebasedPlan {
        new_base_release_id,
        ops: attempted_ops.clone(),
        scope_kind: attempted_scope_kind,
    })
}

fn compute_remotely_changed(
    local_base: &BTreeMap<String, ManifestNodeUpsert>,
    remote_kalem: &BTreeMap<String, ManifestNodeUpsert>,
) -> BTreeSet<String> {
    let mut changed = BTreeSet::new();
    for (id, l) in local_base {
        match remote_kalem.get(id) {
            None => {
                changed.insert(id.clone());
            }
            Some(r) => {
                if l.html_sha256 != r.html_sha256
                    || l.title != r.title
                    || l.parent_id != r.parent_id
                    || l.slug != r.slug
                    || l.sort_order != r.sort_order
                {
                    changed.insert(id.clone());
                }
            }
        }
    }
    for id in remote_kalem.keys() {
        if !local_base.contains_key(id) {
            changed.insert(id.clone());
        }
    }
    changed
}

fn compute_affected_local(
    ops: &PublishPreflightOps,
    local_base: &BTreeMap<String, ManifestNodeUpsert>,
    remote_kalem: &BTreeMap<String, ManifestNodeUpsert>,
) -> BTreeSet<String> {
    let mut touched = BTreeSet::new();
    for u in &ops.upserts {
        touched.insert(u.node_id.clone());
        if let Some(pid) = &u.parent_id {
            touched.insert(pid.clone());
        }
    }
    for m in &ops.moves {
        touched.insert(m.node_id.clone());
        if let Some(pid) = &m.parent_id {
            touched.insert(pid.clone());
        }
    }
    for d in &ops.deletes {
        touched.insert(d.clone());
    }

    let mut affected = touched.clone();
    for id in &touched {
        collect_ancestors(id, local_base, &mut affected);
        collect_ancestors(id, remote_kalem, &mut affected);
    }

    let mut children_by_parent: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, n) in remote_kalem {
        if let Some(pid) = n.parent_id.as_deref() {
            children_by_parent.entry(pid).or_default().push(id.as_str());
        }
    }
    let mut stack: Vec<String> = ops.deletes.clone();
    while let Some(cur) = stack.pop() {
        if let Some(children) = children_by_parent.get(cur.as_str()) {
            for child in children {
                if affected.insert((*child).to_string()) {
                    stack.push((*child).to_string());
                }
            }
        }
    }

    affected
}

fn collect_ancestors(
    start: &str,
    nodes: &BTreeMap<String, ManifestNodeUpsert>,
    out: &mut BTreeSet<String>,
) {
    let mut cur = nodes.get(start).and_then(|n| n.parent_id.as_deref());
    let mut guard = 0usize;
    while let Some(pid) = cur {
        if guard > nodes.len() {
            break;
        }
        guard += 1;
        out.insert(pid.to_string());
        cur = nodes.get(pid).and_then(|n| n.parent_id.as_deref());
    }
}
