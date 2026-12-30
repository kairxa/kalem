mod align;
mod analyze;
mod apply;
mod compose;
mod fallback;
mod hunks;

use self::analyze::analyze_manifest_scene;
use self::compose::compose_scene_body;
use self::fallback::analyze_fallback_scene;
use self::hunks::{link_moves, norm_title};
pub use apply::{ApplyOutcome, apply_docx_review, apply_docx_review_checked};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::export::docx_manifest::{
    DocxExportManifest, DocxManifestScene, load_manifest, segment_by_scene_bookmarks,
};
use crate::model::{
    DocxApplyMode, DocxChangeKind, DocxChapterRename, DocxReviewPlan, DocxReviewScene,
    DocxSceneMatch, NodeKind,
};
use crate::ooxml::md::{RenderMode, plain_text, render_paragraph_budgeted};
use crate::ooxml::{
    self, DocxInline, DocxPara, DocxParaKind, DocxReadOptions, MAX_MD_OUTPUT_BYTES, OutputBudget,
    ParsedDocx,
};
use crate::project::Project;
use crate::project::frontmatter;
use crate::project::history::Slot;
use crate::store::hash;
use crate::{Error, Result};

pub(super) const PER_SCENE_DIFF_BUDGET: Duration = Duration::from_millis(250);
const TOTAL_DIFF_BUDGET: Duration = Duration::from_secs(5);
pub(super) const MAX_REVIEW_HUNKS: usize = 5_000;

#[derive(Debug, Clone)]
pub enum CommentTarget {
    Para(usize),
    Insert(String),
}

#[derive(Debug, Clone)]
pub enum SessionChangeOp {
    InlineReplace {
        para_idx: usize,
        byte_start: usize,
        byte_end: usize,
        old_text: String,
        new_text: String,
    },
    ParagraphInsert {
        after_para_idx: Option<usize>,
        text: String,
    },
    ParagraphDelete {
        para_idx: usize,
    },
    ParagraphSplit {
        para_idx: usize,
        parts: Vec<String>,
    },
    ParagraphMerge {
        para_idx: usize,
        end_para_idx: usize,
        merged_text: String,
    },
    SameSceneMove {
        from_para_idx: usize,
        from_start: usize,
        from_end: usize,
        from_whole_para: bool,
        to_para_idx: Option<usize>,
        to_after_para_idx: Option<usize>,
        to_offset: usize,
        to_whole_para: bool,
        to_doc_order: usize,
        text: String,
    },
    MoveOut {
        para_idx: usize,
        byte_start: usize,
        byte_end: usize,
        whole_para: bool,
        text: String,
        move_group: String,
    },
    MoveIn {
        para_idx: Option<usize>,
        after_para_idx: Option<usize>,
        byte_offset: usize,
        whole_para: bool,
        text: String,
        move_group: String,
    },
    Comment {
        target: CommentTarget,
        anchor_span: Option<(usize, usize)>,
        anchor_text: Option<String>,
        comment_body: String,
    },
    ConflictTakeEditor {
        para_idx: usize,
        editor_text: String,
    },
    Advisory,
}

#[derive(Debug, Clone)]
pub struct SessionChange {
    pub id: String,
    pub doc_order: usize,
    pub kind: DocxChangeKind,
    pub lossy: bool,
    pub structural: bool,
    pub advisory_only: bool,
    pub move_group: Option<String>,
    pub op: SessionChangeOp,
}

#[derive(Debug, Clone)]
pub struct SessionBlockMap {
    pub live_block_index: Option<usize>,
    pub live_range: Option<(usize, usize)>,
    pub live_text: String,
    pub base_text: String,
    pub reversible_prose: bool,
}

#[derive(Debug, Clone)]
pub struct SessionScene {
    pub key: String,
    pub scene_id: Option<String>,
    pub title: String,
    pub path: Option<String>,
    pub expected_file_hash: Option<String>,
    pub match_kind: DocxSceneMatch,
    pub can_apply_direct: bool,
    pub blocks: Vec<SessionBlockMap>,
    pub changes: HashMap<String, SessionChange>,
    pub valid_change_ids: HashSet<String>,
    pub unmatched_body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionChapterRename {
    pub id: String,
    pub node_id: String,
    pub kind: NodeKind,
    pub node_path: String,
    pub path: String,
    pub expected_file_hash: String,
    pub current_title: String,
    pub new_title: String,
}

#[derive(Debug, Clone)]
pub struct SessionMoveGroup {
    pub move_group: String,
    pub source_scene_key: String,
    pub source_scene_title: String,
    pub dest_scene_key: String,
    pub dest_scene_title: String,
    pub source_change_id: String,
    pub dest_change_id: String,
}

#[derive(Debug, Clone)]
pub struct DocxReviewSession {
    pub review_token: String,
    pub project_instance: String,
    pub source_name: String,
    pub source_blake3: String,
    pub manifest_found: bool,
    pub project_mismatch: bool,
    pub scenes: HashMap<String, SessionScene>,
    pub returned_scene_order: Vec<String>,
    pub chapter_renames: HashMap<String, SessionChapterRename>,
    pub move_groups: HashMap<String, SessionMoveGroup>,
}

#[derive(Debug, Clone)]
pub struct LiveSceneSnap {
    pub id: String,
    pub title: String,
    pub parent_title: Option<String>,
    pub path: String,
    pub body: String,
    pub file_hash: String,
    pub is_special: bool,
}

#[derive(Debug, Clone)]
pub struct LiveChapterSnap {
    pub id: String,
    pub kind: NodeKind,
    pub title: String,
    pub node_path: String,
    pub path: String,
    pub file_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DocxInspectSnapshot {
    pub project_id: String,
    pub project_instance: String,
    pub project_root: PathBuf,
    pub history_enabled: bool,
    pub live_scenes: HashMap<String, LiveSceneSnap>,
    pub live_order: Vec<String>,
    pub live_chapters: HashMap<String, LiveChapterSnap>,
}

pub fn new_review_token() -> String {
    use rand::RngExt;
    let bytes: [u8; 16] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn snapshot_for_docx_review(project: &Project) -> Result<DocxInspectSnapshot> {
    let history_enabled = {
        let shared = project.shared();
        let slot = shared.store();
        !matches!(*slot, Slot::Off(_))
    };
    let g = project.lock();
    let mut live_scenes = HashMap::new();
    let mut live_chapters = HashMap::new();
    let mut live_order = Vec::new();
    let ms_id = g.store.manuscript.clone();

    fn walk_order(store: &crate::store::DocStore, folder_id: &str, out: &mut Vec<String>) {
        let Ok(folder) = store.get(folder_id) else {
            return;
        };
        for cid in &folder.children {
            let Ok(child) = store.get(cid) else {
                continue;
            };
            if child.in_trash {
                continue;
            }
            match child.kind() {
                NodeKind::Doc => out.push(cid.clone()),
                NodeKind::Folder => walk_order(store, cid, out),
            }
        }
    }
    walk_order(&g.store, &ms_id, &mut live_order);

    for node in g.store.nodes.values() {
        if node.in_trash || !node.path.starts_with("manuscript/") {
            continue;
        }
        match node.kind() {
            NodeKind::Doc => {
                let Some(file_bytes) = g.disk.read_regular_max_opt(
                    &node.path,
                    super::guarded_write::MAX_GUARDED_READ_BYTES,
                )?
                else {
                    return Err(Error::Invalid("scene_unreadable".into()));
                };
                let (split, front) = frontmatter::parse(&file_bytes)
                    .map_err(|m| g.disk.format_err(&node.path, m))?;
                if front.id.as_deref() != Some(node.id.as_str()) {
                    return Err(Error::Invalid("scene_id_mismatch".into()));
                }
                let body = std::str::from_utf8(split.body)
                    .map_err(|_| g.disk.format_err(&node.path, "body is not UTF-8".into()))?
                    .to_string();
                let file_hash = hash(&file_bytes);
                let disk_title = front
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| node.title());
                let is_special = matches!(front.doc_type().as_deref(), Some("comic" | "vn"));
                let parent_title = node
                    .parent
                    .as_deref()
                    .filter(|pid| *pid != ms_id)
                    .and_then(|pid| g.store.get(pid).ok())
                    .map(|p| p.title());
                live_scenes.insert(
                    node.id.clone(),
                    LiveSceneSnap {
                        id: node.id.clone(),
                        title: disk_title.clone(),
                        parent_title,
                        path: node.path.clone(),
                        body,
                        file_hash: file_hash.clone(),
                        is_special,
                    },
                );
                live_chapters.insert(
                    node.id.clone(),
                    LiveChapterSnap {
                        id: node.id.clone(),
                        kind: NodeKind::Doc,
                        title: disk_title,
                        node_path: node.path.clone(),
                        path: node.path.clone(),
                        file_hash: Some(file_hash),
                    },
                );
            }
            NodeKind::Folder => {
                let fpath = format!("{}/{}", node.path, super::format::FOLDER_FILE);
                let fbytes_opt = g
                    .disk
                    .read_regular_max_opt(&fpath, super::guarded_write::MAX_GUARDED_READ_BYTES)?;
                let (disk_title, fhash) = match fbytes_opt {
                    Some(fbytes) => {
                        let parsed_folder =
                            super::format::from_yaml::<super::format::FolderFile>(&fbytes).ok();
                        let id_ok = parsed_folder
                            .as_ref()
                            .is_some_and(|f| f.front.id.as_deref() == Some(node.id.as_str()));
                        let title = parsed_folder
                            .as_ref()
                            .and_then(|f| f.front.title.as_deref())
                            .map(str::trim)
                            .filter(|t| !t.is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| node.title());
                        (title, id_ok.then(|| hash(&fbytes)))
                    }
                    None => (node.title(), None),
                };
                live_chapters.insert(
                    node.id.clone(),
                    LiveChapterSnap {
                        id: node.id.clone(),
                        kind: NodeKind::Folder,
                        title: disk_title,
                        node_path: node.path.clone(),
                        path: fpath,
                        file_hash: fhash,
                    },
                );
            }
        }
    }

    Ok(DocxInspectSnapshot {
        project_id: g.config.id.clone(),
        project_instance: g.open.instance.clone(),
        project_root: g.disk.root.clone(),
        history_enabled,
        live_scenes,
        live_order,
        live_chapters,
    })
}

pub fn inspect_docx(project: &Project, path: &Path) -> Result<(DocxReviewPlan, DocxReviewSession)> {
    let snap = snapshot_for_docx_review(project)?;
    let parsed = ooxml::read_docx_file(path, DocxReadOptions { load_media: false })?;
    let source_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "edited.docx".into());
    inspect_snapshot(&snap, &parsed, &source_name)
}

pub fn inspect_parsed(
    project: &Project,
    parsed: &ParsedDocx,
    source_name: &str,
) -> Result<(DocxReviewPlan, DocxReviewSession)> {
    let snap = snapshot_for_docx_review(project)?;
    inspect_snapshot(&snap, parsed, source_name)
}

pub fn inspect_snapshot(
    snap: &DocxInspectSnapshot,
    parsed: &ParsedDocx,
    source_name: &str,
) -> Result<(DocxReviewPlan, DocxReviewSession)> {
    let (export_id, segments, conflicted_tokens) = segment_by_scene_bookmarks(parsed);
    let manifest = match export_id.as_deref() {
        Some(eid) => load_manifest(&snap.project_root, eid)?,
        None => None,
    };
    let manifest_found = manifest.is_some();
    let project_mismatch = manifest
        .as_ref()
        .is_some_and(|m| m.project_id != snap.project_id);

    let review_token = new_review_token();
    let deadline = Instant::now() + TOTAL_DIFF_BUDGET;
    let mut budget = OutputBudget::new(MAX_MD_OUTPUT_BYTES);
    let mut warnings: Vec<String> = Vec::new();
    for w in &parsed.warnings {
        match w.kind {
            ooxml::DocxWarningKind::Tables => push_unique(&mut warnings, "tables_flattened"),
            ooxml::DocxWarningKind::TextBoxesOrObjects => {
                push_unique(&mut warnings, "text_boxes_skipped")
            }
            _ => {}
        }
    }

    let mut review_scenes = Vec::new();
    let mut session_scenes = HashMap::new();
    let mut chapter_renames = Vec::new();
    let mut session_renames = HashMap::new();
    let mut order_advisories = Vec::new();
    let mut returned_positions: Vec<(usize, usize, String)> = Vec::new();
    let mut total_hunks = 0usize;

    let para_index: HashMap<*const DocxPara, usize> = parsed
        .paras
        .iter()
        .enumerate()
        .map(|(i, p)| (p as *const DocxPara, i))
        .collect();
    let first_para_pos = |paras: &[&DocxPara]| -> usize {
        paras
            .first()
            .and_then(|p| para_index.get(&(*p as *const DocxPara)).copied())
            .unwrap_or(usize::MAX)
    };

    if let Some(ref m) = manifest {
        collect_chapter_renames(
            m,
            parsed,
            &snap.live_chapters,
            project_mismatch,
            &mut budget,
            &mut chapter_renames,
            &mut session_renames,
            &mut order_advisories,
        )?;
        let footnote_edits = diff_footnotes(&m.footnotes, &parsed.footnotes);
        let unanchored_paras = collect_unanchored_paras(parsed, &segments);
        let mut claimed_unanchored: HashSet<usize> = HashSet::new();

        for ms in &m.scenes {
            let live = snap.live_scenes.get(&ms.scene_id).filter(|l| !l.is_special);
            let (match_kind, paras_opt) = if conflicted_tokens.contains(&ms.anchor_token) {
                (
                    DocxSceneMatch::AnchorLost,
                    realign_lost_scene(ms, &unanchored_paras, &mut claimed_unanchored),
                )
            } else if let Some(seg) = segments.get(&ms.anchor_token) {
                (DocxSceneMatch::Anchored, Some(seg.clone()))
            } else {
                (
                    DocxSceneMatch::AnchorLost,
                    realign_lost_scene(ms, &unanchored_paras, &mut claimed_unanchored),
                )
            };

            let Some(live_snap) = live else {
                if let Some(paras) = paras_opt {
                    let pos = first_para_pos(&paras);
                    let body = render_unmatched_body(&paras, parsed, &mut budget)?;
                    if !body.trim().is_empty() {
                        let key = format!("deleted-{}", review_scenes.len());
                        returned_positions.push((pos, returned_positions.len(), key.clone()));
                        push_unmatched_scene(
                            &mut review_scenes,
                            &mut session_scenes,
                            key,
                            ms.title.clone(),
                            DocxSceneMatch::DeletedInKalem,
                            body,
                        );
                    }
                }
                continue;
            };

            let paras = paras_opt.unwrap_or_default();
            let pos = first_para_pos(&paras);
            let (ui_scene, sess_scene) = analyze_manifest_scene(
                ms,
                live_snap,
                &paras,
                parsed,
                match_kind,
                project_mismatch,
                &footnote_edits,
                deadline,
                &mut total_hunks,
                &mut budget,
            )?;
            returned_positions.push((pos, returned_positions.len(), ui_scene.key.clone()));
            session_scenes.insert(sess_scene.key.clone(), sess_scene);
            review_scenes.push(ui_scene);
        }

        let leftover: Vec<&DocxPara> = unanchored_paras
            .iter()
            .enumerate()
            .filter(|(i, _)| !claimed_unanchored.contains(i))
            .map(|(_, p)| *p)
            .collect();
        if !leftover.is_empty() {
            let pos = first_para_pos(&leftover);
            let body = render_unmatched_body(&leftover, parsed, &mut budget)?;
            if !body.trim().is_empty() {
                returned_positions.push((
                    pos,
                    returned_positions.len(),
                    "outside-any-scene".into(),
                ));
                push_unmatched_scene(
                    &mut review_scenes,
                    &mut session_scenes,
                    "outside-any-scene".into(),
                    "Text outside any scene".into(),
                    DocxSceneMatch::Unmatched,
                    body,
                );
            }
        }
    } else {
        inspect_fallback(
            snap,
            parsed,
            deadline,
            &mut total_hunks,
            &mut budget,
            &mut review_scenes,
            &mut session_scenes,
        )?;
        for (seq, sc) in review_scenes.iter().enumerate() {
            returned_positions.push((seq, seq, sc.key.clone()));
        }
    }

    let move_groups = link_moves(&mut review_scenes, &mut session_scenes);
    returned_positions.sort_by_key(|(pos, seq, _)| (*pos, *seq));
    let returned_scene_order: Vec<String> =
        returned_positions.into_iter().map(|(_, _, k)| k).collect();

    let plan = DocxReviewPlan {
        review_token: review_token.clone(),
        project_instance: snap.project_instance.clone(),
        source_name: source_name.to_string(),
        manifest_found,
        project_mismatch,
        history_enabled: snap.history_enabled,
        exported_at: manifest.as_ref().map(|m| m.exported_at.clone()),
        scenes: review_scenes,
        chapter_renames,
        order_advisories,
        warnings,
        resolved_comments_skipped: parsed.resolved_comments_count,
    };
    let session = DocxReviewSession {
        review_token,
        project_instance: snap.project_instance.clone(),
        source_name: source_name.to_string(),
        source_blake3: parsed.blake3.clone(),
        manifest_found,
        project_mismatch,
        scenes: session_scenes,
        returned_scene_order,
        chapter_renames: session_renames,
        move_groups,
    };
    Ok((plan, session))
}

fn push_unique(list: &mut Vec<String>, code: &str) {
    if !list.iter().any(|x| x == code) {
        list.push(code.to_string());
    }
}

fn push_unmatched_scene(
    review_scenes: &mut Vec<DocxReviewScene>,
    session_scenes: &mut HashMap<String, SessionScene>,
    key: String,
    title: String,
    match_kind: DocxSceneMatch,
    body: String,
) {
    review_scenes.push(DocxReviewScene {
        key: key.clone(),
        scene_id: None,
        title: title.clone(),
        source_title: title.clone(),
        match_kind,
        default_mode: DocxApplyMode::ImportAsCriticMarkup,
        can_apply_direct: false,
        live_changed_since_export: false,
        has_conflicts: false,
        changes: Vec::new(),
        preview_body: Some(body.clone()),
    });
    session_scenes.insert(
        key.clone(),
        SessionScene {
            key,
            scene_id: None,
            title,
            path: None,
            expected_file_hash: None,
            match_kind,
            can_apply_direct: false,
            blocks: Vec::new(),
            changes: HashMap::new(),
            valid_change_ids: HashSet::new(),
            unmatched_body: Some(body),
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_chapter_renames(
    m: &DocxExportManifest,
    parsed: &ParsedDocx,
    live_chapters: &HashMap<String, LiveChapterSnap>,
    project_mismatch: bool,
    budget: &mut OutputBudget,
    chapter_renames: &mut Vec<DocxChapterRename>,
    session_renames: &mut HashMap<String, SessionChapterRename>,
    order_advisories: &mut Vec<String>,
) -> Result<()> {
    let mut heading_before_token: HashMap<String, usize> = HashMap::new();
    let mut returned_headings: Vec<String> = Vec::new();
    for para in &parsed.paras {
        for bm in &para.bookmarks_before {
            if bm.is_start && bm.name.starts_with("_kalem_s_") && !returned_headings.is_empty() {
                heading_before_token
                    .entry(bm.name.clone())
                    .or_insert(returned_headings.len() - 1);
            }
        }
        for inl in &para.inlines {
            if let DocxInline::BookmarkStart { name, .. } = inl
                && name.starts_with("_kalem_s_")
                && !returned_headings.is_empty()
            {
                heading_before_token
                    .entry(name.clone())
                    .or_insert(returned_headings.len() - 1);
            }
        }
        if let DocxParaKind::Heading(_) = para.kind {
            let text = plain_text(&para.inlines).trim().to_string();
            if !text.is_empty() {
                budget.charge(text.len() + 32)?;
                returned_headings.push(text);
            }
        }
    }

    let mut by_manifest_heading: HashMap<usize, HashSet<usize>> = HashMap::new();
    let mut seen_order: Vec<(usize, usize)> = Vec::new();
    for ms in &m.scenes {
        if let Some(mh_idx) = ms.heading_index
            && let Some(&ret_hi) = heading_before_token.get(&ms.anchor_token)
        {
            by_manifest_heading
                .entry(mh_idx)
                .or_default()
                .insert(ret_hi);
            seen_order.push((mh_idx, ret_hi));
        }
    }

    let reordered = seen_order
        .windows(2)
        .any(|w| (w[0].0 < w[1].0 && w[0].1 > w[1].1) || (w[0].0 > w[1].0 && w[0].1 < w[1].1));
    if reordered || returned_headings.len() != m.headings.len() {
        let orig_titles: Vec<&str> = m.headings.iter().map(|h| h.title.as_str()).collect();
        let ret_refs: Vec<&str> = returned_headings.iter().map(String::as_str).collect();
        if !m.headings.is_empty() && orig_titles != ret_refs {
            push_unique(order_advisories, "chapter_order_changed");
        }
    }

    if reordered {
        return Ok(());
    }

    let mut ret_hi_claimants: HashMap<usize, usize> = HashMap::new();
    for cands in by_manifest_heading.values() {
        for &ret_hi in cands {
            *ret_hi_claimants.entry(ret_hi).or_insert(0) += 1;
        }
    }

    for (mh_idx, mh) in m.headings.iter().enumerate() {
        let Some(cands) = by_manifest_heading.get(&mh_idx) else {
            continue;
        };
        if cands.len() != 1 {
            push_unique(order_advisories, "chapter_order_changed");
            continue;
        }
        let &ret_hi = cands.iter().next().expect("checked len == 1");
        if ret_hi_claimants.get(&ret_hi).copied().unwrap_or(0) != 1 {
            push_unique(order_advisories, "chapter_order_changed");
            continue;
        }
        let ret_title = &returned_headings[ret_hi];
        if mh.title.trim() != ret_title.trim()
            && let Some(node_id) = &mh.node_id
            && let Some(live_ch) = live_chapters.get(node_id)
            && let Some(file_hash) = live_ch.file_hash.as_ref()
            && !project_mismatch
            && live_ch.title == mh.title
        {
            budget.charge(ret_title.len() * 2 + 64)?;
            let rid = format!("ch-{mh_idx}");
            chapter_renames.push(DocxChapterRename {
                id: rid.clone(),
                node_id: node_id.clone(),
                current_title: live_ch.title.clone(),
                new_title: ret_title.clone(),
                default_included: false,
            });
            session_renames.insert(
                rid.clone(),
                SessionChapterRename {
                    id: rid,
                    node_id: node_id.clone(),
                    kind: live_ch.kind,
                    node_path: live_ch.node_path.clone(),
                    path: live_ch.path.clone(),
                    expected_file_hash: file_hash.clone(),
                    current_title: live_ch.title.clone(),
                    new_title: ret_title.clone(),
                },
            );
        }
    }
    Ok(())
}

fn inspect_fallback(
    snap: &DocxInspectSnapshot,
    parsed: &ParsedDocx,
    deadline: Instant,
    total_hunks: &mut usize,
    budget: &mut OutputBudget,
    review_scenes: &mut Vec<DocxReviewScene>,
    session_scenes: &mut HashMap<String, SessionScene>,
) -> Result<()> {
    let (titles, sections) = segment_by_headings_fallback(parsed, budget)?;
    let norm_titles: Vec<String> = titles.iter().map(|t| norm_title(t)).collect();
    let mut by_norm_title: HashMap<String, Vec<&LiveSceneSnap>> = HashMap::new();
    let mut by_chapter_scenes: HashMap<String, Vec<&LiveSceneSnap>> = HashMap::new();

    for sid in &snap.live_order {
        let Some(s) = snap.live_scenes.get(sid).filter(|s| !s.is_special) else {
            continue;
        };
        by_norm_title
            .entry(norm_title(&s.title))
            .or_default()
            .push(s);
        if let Some(pt) = s.parent_title.as_deref() {
            by_chapter_scenes.entry(norm_title(pt)).or_default().push(s);
        }
    }

    let mut chapter_cursor: HashMap<String, usize> = HashMap::new();
    let mut used_ids = HashSet::new();

    for (idx, (title_idx, paras)) in sections.into_iter().enumerate() {
        let sec_title = title_idx
            .and_then(|ti| titles.get(ti))
            .map(String::as_str)
            .unwrap_or("");
        let norm = title_idx
            .and_then(|ti| norm_titles.get(ti))
            .map(String::as_str)
            .unwrap_or("");
        let matched = if let Some(ch_list) = by_chapter_scenes.get(norm) {
            let ci = chapter_cursor.entry(norm.to_string()).or_insert(0);
            let hit = ch_list
                .get(*ci)
                .copied()
                .filter(|s| used_ids.insert(s.id.clone()));
            *ci += 1;
            hit
        } else {
            None
        }
        .or_else(|| {
            by_norm_title
                .get(norm)
                .filter(|v| v.len() == 1)
                .and_then(|v| v.first().copied())
                .filter(|s| used_ids.insert(s.id.clone()))
        });

        if let Some(live_snap) = matched {
            budget.charge(sec_title.len() + 32)?;
            let (ui_scene, sess_scene) = analyze_fallback_scene(
                live_snap,
                sec_title,
                &paras,
                parsed,
                deadline,
                total_hunks,
                budget,
            )?;
            session_scenes.insert(sess_scene.key.clone(), sess_scene);
            review_scenes.push(ui_scene);
        } else {
            let body = render_unmatched_body(&paras, parsed, budget)?;
            if body.trim().is_empty() {
                continue;
            }
            let key = format!("unmatched-{idx}");
            let title = if sec_title.trim().is_empty() {
                format!("Section {}", idx + 1)
            } else {
                budget.charge(sec_title.len() + 32)?;
                sec_title.to_string()
            };
            push_unmatched_scene(
                review_scenes,
                session_scenes,
                key,
                title,
                DocxSceneMatch::Unmatched,
                body,
            );
        }
    }
    Ok(())
}

fn diff_footnotes(
    base: &HashMap<String, String>,
    returned: &HashMap<String, ooxml::DocxFootnote>,
) -> Vec<(String, String, String)> {
    let mut edits = Vec::new();
    for (id, ret) in returned {
        if let Some(orig) = base.get(id)
            && orig.trim() != ret.text.trim()
        {
            edits.push((id.clone(), orig.clone(), ret.text.clone()));
        }
    }
    edits
}

fn collect_unanchored_paras<'a>(
    parsed: &'a ParsedDocx,
    segments: &HashMap<String, Vec<&'a DocxPara>>,
) -> Vec<&'a DocxPara> {
    let anchored_ptrs: HashSet<*const DocxPara> = segments
        .values()
        .flatten()
        .map(|p| *p as *const DocxPara)
        .collect();
    parsed
        .paras
        .iter()
        .filter(|p| {
            !anchored_ptrs.contains(&(*p as *const DocxPara))
                && !matches!(
                    p.kind,
                    DocxParaKind::Title
                        | DocxParaKind::Subtitle
                        | DocxParaKind::Heading(_)
                        | DocxParaKind::SceneBreak
                )
        })
        .collect()
}

fn realign_lost_scene<'a>(
    ms: &DocxManifestScene,
    unanchored: &[&'a DocxPara],
    claimed: &mut HashSet<usize>,
) -> Option<Vec<&'a DocxPara>> {
    let first_non_empty = ms
        .blocks
        .iter()
        .find(|b| !b.plain.trim().is_empty())
        .map(|b| b.plain.trim())?;
    let prefix: String = first_non_empty.chars().take(32).collect();
    let best = unanchored.iter().enumerate().find(|(i, p)| {
        if claimed.contains(i) {
            return false;
        }
        let pt = plain_text(&p.inlines);
        let t = pt.trim();
        !t.is_empty() && (t == first_non_empty || t.starts_with(prefix.as_str()))
    })?;
    let end = (best.0 + ms.blocks.len()).min(unanchored.len());
    for idx in best.0..end {
        claimed.insert(idx);
    }
    Some(unanchored[best.0..end].to_vec())
}

type FallbackSections<'a> = (Vec<String>, Vec<(Option<usize>, Vec<&'a DocxPara>)>);

fn segment_by_headings_fallback<'a>(
    parsed: &'a ParsedDocx,
    budget: &mut OutputBudget,
) -> Result<FallbackSections<'a>> {
    let mut titles: Vec<String> = Vec::new();
    let mut cur_title_idx: Option<usize> = if let Some(t) = parsed.title.as_deref() {
        let trimmed = t.trim();
        if trimmed.is_empty() {
            None
        } else {
            budget.charge(trimmed.len() + 32)?;
            titles.push(trimmed.to_string());
            Some(0)
        }
    } else {
        None
    };
    let mut out: Vec<(Option<usize>, Vec<&'a DocxPara>)> = Vec::new();
    let mut cur_paras: Vec<&'a DocxPara> = Vec::new();
    for p in &parsed.paras {
        match p.kind {
            DocxParaKind::Title | DocxParaKind::Subtitle => continue,
            DocxParaKind::Heading(_) => {
                if !cur_paras.is_empty() {
                    out.push((cur_title_idx, std::mem::take(&mut cur_paras)));
                }
                let t = plain_text(&p.inlines).trim().to_string();
                if t.is_empty() {
                    cur_title_idx = None;
                } else {
                    budget.charge(t.len() + 32)?;
                    titles.push(t);
                    cur_title_idx = Some(titles.len() - 1);
                }
            }
            DocxParaKind::SceneBreak => {
                if !cur_paras.is_empty() {
                    out.push((cur_title_idx, std::mem::take(&mut cur_paras)));
                }
            }
            _ => cur_paras.push(p),
        }
    }
    if !cur_paras.is_empty() {
        out.push((cur_title_idx, cur_paras));
    }
    Ok((titles, out))
}

fn render_unmatched_body(
    paras: &[&DocxPara],
    parsed: &ParsedDocx,
    budget: &mut OutputBudget,
) -> Result<String> {
    let empty_img = HashMap::new();
    let mut used_notes = Vec::new();
    let mut warns = Vec::new();
    let mut parts = Vec::new();
    for p in paras {
        let rendered = render_paragraph_budgeted(
            p,
            RenderMode::CriticMarkup,
            &parsed.comments,
            &empty_img,
            &mut used_notes,
            &mut warns,
            budget,
        )?;
        if !rendered.is_empty() {
            parts.push(rendered);
        }
    }
    let mut body = parts.join("\n\n");
    ooxml::md::append_notes_section_budgeted(
        &mut body,
        &used_notes,
        &parsed.footnotes,
        &parsed.endnotes,
        budget,
    )?;
    Ok(body)
}
