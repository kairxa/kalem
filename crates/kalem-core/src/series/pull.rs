use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use serde_json::Value as JsonValue;

use super::fold_name;
use super::fs_scan::MAX_PORTRAIT_BYTES;
use super::scan::{
    MAX_CODEX_BYTES_PER_BOOK, RawCodexEntry, inspect_book_dir, read_validated_portrait,
    scan_sibling_codex_entries,
};
use crate::codex::kinds::{self, KindRef};
use crate::codex::{self, EntryYaml, aliases_line, kind_label, portrait_focus_line};
use crate::model::{
    CheckpointReason, CodexKind, CodexKindDef, DocChange, FamilyLink, Ink, NodeKind,
    SeriesBookStatus, SeriesPullMode, SeriesPullRequest, SeriesPullResult, SeriesRecord,
};
use crate::project::Shared;
use crate::project::format::{Front, PROJECT_FILE, ProjectFile};
use crate::project::frontmatter;
use crate::project::guarded_write::{
    GuardedOutcome, create_new_guarded, replace_guarded, verify_doc_disk_target,
    verify_raw_disk_target,
};
use crate::project::ids;
use crate::project::naming::{stem_for_title, unique_name};
use crate::project::scene_ops::ensure_checkpoint_covers;
use crate::store::hash;
use crate::watch::CoreEvent;
use crate::{Error, Result};

struct PullOutcomeState {
    kind_registered: bool,
    portrait_imported: bool,
    portrait_landed: bool,
    dir_created: bool,
    portrait_skipped: bool,
    durability_warnings: Vec<String>,
    dropped_family_links: Vec<String>,
}

impl PullOutcomeState {
    fn any_landed(&self) -> bool {
        self.kind_registered || self.portrait_imported || self.portrait_landed || self.dir_created
    }
}

pub fn pull_codex_entry(
    shared: &Arc<Shared>,
    record: &SeriesRecord,
    req: &SeriesPullRequest,
) -> Result<SeriesPullResult> {
    pull_codex_entry_guarded(shared, record, req, &|| true)
}

pub fn pull_codex_entry_guarded(
    shared: &Arc<Shared>,
    record: &SeriesRecord,
    req: &SeriesPullRequest,
    is_authorized: &dyn Fn() -> bool,
) -> Result<SeriesPullResult> {
    if !req.fields.any() {
        return Err(Error::Invalid("no fields selected".into()));
    }
    if !is_authorized() {
        return Err(Error::Conflict("project_changed".into()));
    }
    let source_link = record
        .books
        .iter()
        .find(|b| b.project_id == req.source_project_id)
        .ok_or_else(|| Error::NotFound(format!("source book {}", req.source_project_id)))?;

    let mut slot = shared.store();
    let mut checkpoint_events: Vec<CoreEvent> = Vec::new();

    let result = pull_codex_inner(
        shared,
        &mut slot,
        source_link,
        req,
        is_authorized,
        &mut checkpoint_events,
    );
    drop(slot);
    shared.flush_deferred(checkpoint_events);
    shared.emit_codex();
    result
}

fn load_verified_source(
    source_link: &crate::model::SeriesBookLink,
    req: &SeriesPullRequest,
) -> Result<(std::path::PathBuf, RawCodexEntry, Vec<RawCodexEntry>)> {
    let insp = inspect_book_dir(
        Path::new(&source_link.path),
        Some(&source_link.project_id),
        &source_link.last_known_title,
    );
    if insp.status != SeriesBookStatus::Available {
        return Err(Error::NotFound("source book is unavailable".into()));
    }
    let source_root = insp.canonical_root.expect("available");
    let source_cfg = insp.config.expect("available");
    let mut scan_budget = MAX_CODEX_BYTES_PER_BOOK;
    let mut scan_trunc = false;
    let all = scan_sibling_codex_entries(
        &source_root,
        &source_cfg,
        source_link,
        &insp.title,
        &mut scan_budget,
        &mut scan_trunc,
    );
    let source = all
        .iter()
        .find(|e| e.entry_id == req.source_entry_id)
        .cloned()
        .ok_or_else(|| Error::NotFound(format!("source entry {}", req.source_entry_id)))?;
    if source.file_hash != req.expected_source_file_hash {
        return Err(Error::Conflict("entry_changed".into()));
    }
    Ok((source_root, source, all))
}

fn remap_family_links(
    source: &RawCodexEntry,
    source_all: &[RawCodexEntry],
    dest_entries: &[crate::model::CodexEntry],
) -> (Vec<FamilyLink>, Vec<String>) {
    let source_meta: HashMap<&str, (&str, CodexKind, Option<&str>)> = source_all
        .iter()
        .map(|s| {
            (
                s.entry_id.as_str(),
                (s.title.as_str(), s.kind, s.custom_kind.as_deref()),
            )
        })
        .collect();
    let mut remapped = Vec::new();
    let mut dropped = Vec::new();
    for fl in &source.family {
        if dest_entries.iter().any(|e| e.id == fl.of) {
            remapped.push(fl.clone());
            continue;
        }
        if let Some((src_title, src_kind, src_custom)) = source_meta.get(fl.of.as_str()) {
            let folded = fold_name(src_title);
            let want_label = kind_label(*src_kind, *src_custom);
            let matches: Vec<&str> = dest_entries
                .iter()
                .filter(|e| {
                    kind_label(e.kind, e.custom_kind.as_deref()) == want_label
                        && fold_name(&e.title) == folded
                })
                .map(|e| e.id.as_str())
                .collect();
            if matches.len() == 1 {
                remapped.push(FamilyLink {
                    of: matches[0].to_string(),
                    relation: fl.relation,
                });
            } else {
                dropped.push((*src_title).to_string());
            }
        } else {
            dropped.push(fl.of.clone());
        }
    }
    (remapped, dropped)
}

struct TargetAndKind {
    kalem_raw: Vec<u8>,
    kalem_hash: String,
    disk_cfg: ProjectFile,
    target_info: Option<(String, String, String, Vec<u8>)>,
    kind_ref: KindRef,
    need_kind: Option<CodexKindDef>,
}

fn resolve_target_and_kind(
    g: &crate::project::Inner,
    source: &RawCodexEntry,
    req: &SeriesPullRequest,
) -> Result<TargetAndKind> {
    g.disk.verify_no_symlink_ancestors(PROJECT_FILE)?;
    let kalem_raw = g
        .disk
        .read_regular_max_opt(
            PROJECT_FILE,
            crate::project::backup::zip_check::MAX_YAML_BYTES,
        )?
        .ok_or_else(|| Error::NotFound(PROJECT_FILE.to_string()))?;
    let kalem_hash = hash(&kalem_raw);
    let disk_cfg =
        crate::project::disk_io::parse_config(&g.disk, &kalem_raw).map_err(|e| match e {
            Error::UnsupportedVersion(_) => e,
            other => Error::Invalid(format!("kalem.yaml invalid: {other}")),
        })?;
    let target_info = match req.mode {
        SeriesPullMode::Copy => None,
        SeriesPullMode::Update => {
            let tid = req
                .target_entry_id
                .as_deref()
                .ok_or_else(|| Error::Invalid("missing target_entry_id".into()))?;
            let exp_hash = req
                .expected_target_file_hash
                .as_deref()
                .ok_or_else(|| Error::Invalid("missing expected_target_file_hash".into()))?;
            let node = g.store.get(tid)?;
            if node.in_trash
                || node.kind() != NodeKind::Doc
                || KindRef::of_path(&node.path).is_none()
            {
                return Err(Error::Invalid("target is not a live Codex entry".into()));
            }
            g.disk.verify_no_symlink_ancestors(&node.path)?;
            let Some(t_bytes) = verify_doc_disk_target(&g.disk, &node.path, exp_hash, tid)? else {
                return Err(Error::Conflict("entry_changed".into()));
            };
            Some((
                tid.to_string(),
                node.path.clone(),
                exp_hash.to_string(),
                t_bytes,
            ))
        }
    };

    let existing_kinds = disk_cfg.codex_kind_defs();
    let (kind_ref, need_kind) = match (&req.mode, &target_info) {
        (SeriesPullMode::Update, Some((_, path, _, _))) => {
            let kr = KindRef::of_path(path)
                .ok_or_else(|| Error::Invalid("target kind unknown".into()))?;
            (kr, None)
        }
        _ => {
            if source.kind == CodexKind::Custom {
                let cid = source
                    .custom_kind
                    .as_deref()
                    .ok_or_else(|| Error::Invalid("source custom kind missing".into()))?;
                if existing_kinds.iter().any(|k| k.id == cid) {
                    (KindRef::Custom(cid.to_string()), None)
                } else {
                    let raw_name = source.custom_kind_name.as_deref().unwrap_or(cid);
                    let valid_name =
                        kinds::check_name(raw_name, &existing_kinds).unwrap_or_else(|_| {
                            let alt = format!("{raw_name} (Series)");
                            kinds::check_name(&alt, &existing_kinds)
                                .unwrap_or_else(|_| cid.to_string())
                        });
                    let def = CodexKindDef {
                        id: cid.to_string(),
                        name: valid_name,
                        color: source.custom_kind_color.unwrap_or(Ink::Ai),
                        listed: true,
                    };
                    (KindRef::Custom(cid.to_string()), Some(def))
                }
            } else {
                (KindRef::Builtin(source.kind), None)
            }
        }
    };
    Ok(TargetAndKind {
        kalem_raw,
        kalem_hash,
        disk_cfg,
        target_info,
        kind_ref,
        need_kind,
    })
}

fn pull_codex_inner(
    shared: &Arc<Shared>,
    slot: &mut crate::project::history::Slot,
    source_link: &crate::model::SeriesBookLink,
    req: &SeriesPullRequest,
    is_authorized: &dyn Fn() -> bool,
    checkpoint_events: &mut Vec<CoreEvent>,
) -> Result<SeriesPullResult> {
    let (_, pre_source, _) = load_verified_source(source_link, req)?;

    let (kalem_pre_bytes, target_pre, need_kind_pre) = {
        let g = shared.lock_inner();
        if !is_authorized() || !shared.is_open() || g.open.instance != req.expected_instance {
            return Err(Error::Conflict("project_changed".into()));
        }
        if g.config.id == req.source_project_id {
            return Err(Error::Invalid("cannot pull from the same book".into()));
        }
        let pre = resolve_target_and_kind(&g, &pre_source, req)?;
        (pre.kalem_raw, pre.target_info, pre.need_kind.is_some())
    };

    let mut required: Vec<(&str, &[u8])> = Vec::new();
    if need_kind_pre {
        required.push((PROJECT_FILE, &kalem_pre_bytes));
    }
    if let Some((_, ref path, _, ref bytes)) = target_pre {
        required.push((path.as_str(), bytes.as_slice()));
    }
    if !required.is_empty() {
        ensure_checkpoint_covers(
            shared,
            slot,
            CheckpointReason::BeforeSeriesUpdate,
            &required,
            checkpoint_events,
        )?;
    }

    let (source_root, source, source_all) = load_verified_source(source_link, req)?;

    let mut g = shared.lock_inner();
    if !is_authorized() || !shared.is_open() || g.open.instance != req.expected_instance {
        return Err(Error::Conflict("project_changed".into()));
    }
    if g.config.id == req.source_project_id {
        return Err(Error::Invalid("cannot pull from the same book".into()));
    }

    let TargetAndKind {
        kalem_raw: kalem_now_bytes,
        kalem_hash: kalem_now_hash,
        disk_cfg,
        target_info,
        kind_ref,
        need_kind,
    } = resolve_target_and_kind(&g, &source, req)?;
    if need_kind.is_some() && kalem_now_bytes != kalem_pre_bytes {
        return Err(Error::Conflict("config_changed".into()));
    }

    let (remapped_family, dropped_family_links) = if req.fields.family {
        remap_family_links(&source, &source_all, &g.codex.entries)
    } else {
        (Vec::new(), Vec::new())
    };

    let mut state = PullOutcomeState {
        kind_registered: false,
        portrait_imported: false,
        portrait_landed: false,
        dir_created: false,
        portrait_skipped: false,
        durability_warnings: Vec::new(),
        dropped_family_links,
    };

    if let Some(def) = need_kind {
        let mut list = disk_cfg.codex_kind_defs();
        if !list.iter().any(|k| k.id == def.id) {
            list.push(def);
            let (out_bytes, new_cfg) = g.codex_kinds_serialize(&kalem_now_bytes, &list)?;
            if out_bytes.len() as u64 > crate::project::backup::zip_check::MAX_YAML_BYTES {
                return Err(Error::Invalid(
                    "kalem.yaml exceeds the 1 MB safety limit".into(),
                ));
            }
            if out_bytes != kalem_now_bytes {
                match replace_guarded(&mut g.disk, PROJECT_FILE, &out_bytes, &mut |d| {
                    is_authorized()
                        && d.verify_no_symlink_ancestors(PROJECT_FILE).is_ok()
                        && verify_raw_disk_target(d, PROJECT_FILE, &kalem_now_hash)
                            .ok()
                            .flatten()
                            .is_some()
                })? {
                    GuardedOutcome::Written { durability_warning } => {
                        g.config = new_cfg;
                        state.kind_registered = true;
                        if durability_warning {
                            state
                                .durability_warnings
                                .push("kalem.yaml durability warning".into());
                        }
                    }
                    GuardedOutcome::Stale => {
                        return Err(Error::Conflict("config_changed".into()));
                    }
                }
            }
        }
    }

    let mut imported_portrait: Option<String> = None;
    if req.fields.portrait
        && let Some(src_portrait) = source.portrait.as_deref()
    {
        let mut portrait_budget = MAX_PORTRAIT_BYTES;
        match read_validated_portrait(&source_root, src_portrait, &mut portrait_budget) {
            Ok(Some((fname, bytes))) => {
                let (add_res, landed, dur_warn) =
                    g.asset_add_for_pull(&fname, &bytes, is_authorized);
                if landed {
                    state.portrait_landed = true;
                }
                if dur_warn {
                    state
                        .durability_warnings
                        .push("portrait asset durability warning".into());
                }
                match add_res {
                    Ok(added) => {
                        imported_portrait = Some(added.asset.path);
                        state.portrait_imported = true;
                    }
                    Err(Error::Conflict(msg)) if msg == "project_changed" => {
                        if state.any_landed() {
                            return Ok(partial_recovery(
                                &mut g,
                                &state,
                                format!("portrait_import_failed: {msg}"),
                            ));
                        }
                        return Err(Error::Conflict(msg));
                    }
                    Err(err) => {
                        if state.any_landed() {
                            return Ok(partial_recovery(
                                &mut g,
                                &state,
                                format!("portrait_import_failed: {err}"),
                            ));
                        }
                        state.portrait_skipped = true;
                    }
                }
            }
            Ok(None) => {
                state.portrait_skipped = true;
            }
            Err(err) => {
                if state.any_landed() {
                    return Ok(partial_recovery(
                        &mut g,
                        &state,
                        format!("portrait_read_failed: {err}"),
                    ));
                }
                state.portrait_skipped = true;
            }
        }
    }

    let write_res: Result<(String, Option<String>)> = (|| match req.mode {
        SeriesPullMode::Copy => {
            let id = if !g.store.nodes.contains_key(&source.entry_id) {
                source.entry_id.clone()
            } else {
                ids::new_id(|cand| g.store.nodes.contains_key(cand))
            };
            let title = source.title.clone();
            let aliases = if req.fields.aliases {
                source.aliases.clone()
            } else {
                Vec::new()
            };
            let summary = if req.fields.summary {
                source.summary.clone()
            } else {
                None
            };
            let portrait = if req.fields.portrait {
                imported_portrait.clone()
            } else {
                None
            };
            let portrait_focus = if req.fields.portrait && portrait.is_some() {
                source.portrait_focus
            } else {
                None
            };
            let link = if req.fields.link { source.link } else { true };
            let family = if req.fields.family {
                remapped_family.clone()
            } else {
                Vec::new()
            };
            let meta = if req.fields.meta {
                source.meta.clone()
            } else {
                BTreeMap::new()
            };
            let body = if req.fields.body {
                source.body.clone()
            } else {
                String::new()
            };
            let name_val = if req.fields.name {
                source
                    .name
                    .as_ref()
                    .and_then(|n| serde_json::to_value(n).ok())
            } else {
                None
            };

            let file_bytes = build_entry_file(
                &id,
                &title,
                kind_ref.kind(),
                &aliases,
                summary.as_deref(),
                source.tint,
                portrait.as_deref(),
                portrait_focus,
                link,
                name_val.as_ref(),
                &family,
                &meta,
                &body,
            )?;

            let dir = kind_ref.folder();
            if !is_authorized() {
                return Err(Error::Conflict("project_changed".into()));
            }
            g.disk.verify_no_symlink_ancestors(&dir)?;
            let dir_existed = g.disk.stat(&dir)?.is_some();
            g.ensure_dir(&dir)?;
            if !dir_existed {
                state.dir_created = true;
            }
            g.disk.verify_no_symlink_ancestors(&dir)?;
            let fname = unique_name(&stem_for_title(&title), ".md", &g.disk.names(&dir)?);
            let rel_path = format!("{dir}/{fname}");
            g.disk.verify_no_symlink_ancestors(&rel_path)?;
            match create_new_guarded(&mut g.disk, &rel_path, &file_bytes, &mut |d| {
                is_authorized()
                    && d.verify_no_symlink_ancestors(&rel_path).is_ok()
                    && d.stat(&rel_path).ok().flatten().is_none()
            })? {
                GuardedOutcome::Written { durability_warning } => {
                    if durability_warning {
                        state
                            .durability_warnings
                            .push(format!("{rel_path} durability warning"));
                    }
                }
                GuardedOutcome::Stale => {
                    return Err(Error::Conflict("target_file_exists".into()));
                }
            }
            Ok((id, None))
        }
        SeriesPullMode::Update => {
            let (tid, rel_path, exp_hash, t_bytes) =
                target_info.as_ref().expect("update has target");
            let (split, old_front) = frontmatter::parse(t_bytes)
                .map_err(|m| Error::Invalid(format!("target entry invalid: {m}")))?;
            let fallback_title = Path::new(rel_path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| tid.to_string());
            let mut next_front = old_front.clone();
            next_front.id = Some(tid.clone());
            if req.fields.title {
                next_front.title = Some(source.title.clone());
            }
            if req.fields.aliases {
                if source.aliases.is_empty() {
                    next_front.extra.remove("aliases");
                } else {
                    next_front
                        .extra
                        .insert("aliases".into(), aliases_to_json(&source.aliases));
                }
            }
            if req.fields.summary {
                match source.summary.as_ref() {
                    Some(s) if !s.is_empty() => {
                        next_front
                            .extra
                            .insert("summary".into(), JsonValue::String(s.clone()));
                    }
                    _ => {
                        next_front.extra.remove("summary");
                    }
                }
            }
            if req.fields.portrait && !state.portrait_skipped {
                match imported_portrait.as_ref() {
                    Some(p) => {
                        next_front
                            .extra
                            .insert("portrait".into(), JsonValue::String(p.clone()));
                        match source.portrait_focus {
                            Some([x, y]) => {
                                next_front
                                    .extra
                                    .insert("portrait_focus".into(), serde_json::json!([x, y]));
                            }
                            None => {
                                next_front.extra.remove("portrait_focus");
                            }
                        }
                    }
                    None => {
                        next_front.extra.remove("portrait");
                        next_front.extra.remove("portrait_focus");
                    }
                }
            }
            if req.fields.link {
                if source.link {
                    next_front.extra.remove("link");
                } else {
                    next_front
                        .extra
                        .insert("link".into(), JsonValue::Bool(false));
                }
            }
            if req.fields.family {
                if remapped_family.is_empty() {
                    next_front.extra.remove("family");
                } else {
                    next_front
                        .extra
                        .insert("family".into(), family_to_json(&remapped_family));
                }
            }
            if req.fields.meta {
                next_front.meta = source.meta.clone();
            }
            if req.fields.name {
                match source
                    .name
                    .as_ref()
                    .and_then(|n| serde_json::to_value(n).ok())
                {
                    Some(v) => {
                        next_front.extra.insert("name".into(), v);
                    }
                    None => {
                        next_front.extra.remove("name");
                    }
                }
            }
            let body_bytes: Vec<u8> = if req.fields.body {
                source.body.as_bytes().to_vec()
            } else {
                split.body.to_vec()
            };

            let file_bytes = build_updated_entry_file(
                &next_front,
                kind_ref.kind(),
                &fallback_title,
                &body_bytes,
            )?;

            match replace_guarded(&mut g.disk, rel_path, &file_bytes, &mut |d| {
                is_authorized()
                    && d.verify_no_symlink_ancestors(rel_path).is_ok()
                    && verify_doc_disk_target(d, rel_path, exp_hash, tid)
                        .ok()
                        .flatten()
                        .is_some()
            })? {
                GuardedOutcome::Written { durability_warning } => {
                    if durability_warning {
                        state
                            .durability_warnings
                            .push(format!("{rel_path} durability warning"));
                    }
                }
                GuardedOutcome::Stale => {
                    return Err(Error::Conflict("entry_changed".into()));
                }
            }
            let expected_body_hash = hash(&body_bytes);
            Ok((tid.clone(), Some(expected_body_hash)))
        }
    })();

    match write_res {
        Ok((entry_id, expected_body_hash)) => {
            let rescanned = g.rescan().is_some() && !g.is_stale();
            g.sync_codex(true);
            let entry = g.codex_entry(&entry_id).ok();
            let doc_change = match expected_body_hash.as_deref() {
                Some(want_hash) => g.store.get(&entry_id).ok().and_then(|n| {
                    n.doc()
                        .ok()
                        .filter(|d| d.hash == want_hash)
                        .map(|d| DocChange {
                            id: entry_id.clone(),
                            hash: d.hash.clone(),
                            counts: d.counts,
                        })
                }),
                None => None,
            };
            let refresh_ok = rescanned
                && entry.is_some()
                && (expected_body_hash.is_none() || doc_change.is_some());
            let partial_failure = (!refresh_ok).then(|| "rescan_incomplete".into());
            let proj_info =
                (state.kind_registered || partial_failure.is_some()).then(|| g.snapshot().project);
            Ok(SeriesPullResult {
                entry,
                doc_change,
                partial_failure,
                durability_warnings: state.durability_warnings,
                portrait_skipped: state.portrait_skipped,
                portrait_imported: state.portrait_imported,
                dropped_family_links: state.dropped_family_links,
                kind_registered: state.kind_registered,
                project: proj_info,
            })
        }
        Err(err) if state.any_landed() => Ok(partial_recovery(&mut g, &state, err.to_string())),
        Err(err) => Err(err),
    }
}

fn partial_recovery(
    g: &mut crate::project::Inner,
    state: &PullOutcomeState,
    message: String,
) -> SeriesPullResult {
    let _ = g.rescan();
    g.sync_codex(true);
    let proj_info = g.snapshot().project;
    SeriesPullResult {
        entry: None,
        doc_change: None,
        partial_failure: Some(message),
        durability_warnings: state.durability_warnings.clone(),
        portrait_skipped: state.portrait_skipped || !state.portrait_imported,
        portrait_imported: state.portrait_imported,
        dropped_family_links: state.dropped_family_links.clone(),
        kind_registered: state.kind_registered,
        project: Some(proj_info),
    }
}

fn aliases_to_json(aliases: &[crate::model::Alias]) -> JsonValue {
    JsonValue::Array(
        aliases
            .iter()
            .map(|a| {
                if a.case == crate::model::AliasCase::Insensitive {
                    JsonValue::String(a.text.clone())
                } else {
                    serde_json::json!({ "text": a.text, "case": a.case })
                }
            })
            .collect(),
    )
}

fn family_to_json(links: &[FamilyLink]) -> JsonValue {
    JsonValue::Array(
        links
            .iter()
            .map(|l| serde_json::json!({ "relation": l.relation, "of": l.of }))
            .collect(),
    )
}

fn build_updated_entry_file(
    expected: &Front,
    kind: CodexKind,
    fallback_title: &str,
    body_bytes: &[u8],
) -> Result<Vec<u8>> {
    let file = [
        codex::entry_block_exact(expected, kind, fallback_title),
        body_bytes.to_vec(),
    ]
    .concat();
    let (parsed_split, parsed_front) = frontmatter::parse(&file)
        .map_err(|m| Error::Invalid(format!("serialised codex entry did not parse: {m}")))?;
    if parsed_front.id != expected.id || parsed_split.body != body_bytes {
        return Err(Error::Invalid(
            "serialised codex entry verification failed".into(),
        ));
    }
    if parsed_front.label != expected.label
        || parsed_front.status != expected.status
        || parsed_front.synopsis != expected.synopsis
        || parsed_front.keywords != expected.keywords
        || parsed_front.target != expected.target
        || parsed_front.trashed_from != expected.trashed_from
        || parsed_front.meta != expected.meta
    {
        return Err(Error::Invalid(
            "serialised codex entry frontmatter mismatch".into(),
        ));
    }
    for (k, exp_val) in &expected.extra {
        if parsed_front.extra.get(k) != Some(exp_val) {
            return Err(Error::Invalid(format!(
                "serialised codex entry changed frontmatter key `{k}`"
            )));
        }
    }
    Ok(file)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_entry_file(
    id: &str,
    title: &str,
    kind: CodexKind,
    aliases: &[crate::model::Alias],
    summary: Option<&str>,
    tint: Option<Ink>,
    portrait: Option<&str>,
    portrait_focus: Option<[f32; 2]>,
    link: bool,
    name_val: Option<&JsonValue>,
    family: &[FamilyLink],
    meta: &BTreeMap<String, JsonValue>,
    body: &str,
) -> Result<Vec<u8>> {
    let summary_val = summary.map(|s| JsonValue::String(s.to_string()));
    let tint_val = tint.and_then(|t| serde_json::to_value(t).ok());
    let portrait_val = portrait.map(|p| JsonValue::String(p.to_string()));
    let name_line = name_val.map(|v| {
        codex::key_yaml("name", v)
            .trim_end_matches('\n')
            .to_string()
    });
    let yaml = EntryYaml {
        id,
        title,
        kind,
        aliases: aliases_line(aliases),
        summary: summary_val.as_ref(),
        tint: tint_val.as_ref(),
        portrait: portrait_val.as_ref(),
        portrait_focus: portrait_focus.map(portrait_focus_line),
        link: (!link).then(|| "link: false".to_string()),
        family: codex::family_line(family),
        name: name_line,
        meta,
        rest: Vec::new(),
    }
    .render();
    let body_bytes = body.as_bytes();
    let file = [frontmatter::block(&yaml), body_bytes.to_vec()].concat();
    let (parsed_split, parsed_front) = frontmatter::parse(&file)
        .map_err(|m| Error::Invalid(format!("serialised codex entry did not parse: {m}")))?;
    if parsed_front.id.as_deref() != Some(id) || parsed_split.body != body_bytes {
        return Err(Error::Invalid(
            "serialised codex entry verification failed".into(),
        ));
    }
    Ok(file)
}
