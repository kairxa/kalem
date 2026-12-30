use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value as JsonValue;
use unicode_normalization::UnicodeNormalization;

use super::fold_name;
pub use super::fs_scan::{
    InspectedBook, MAX_AGGREGATE_TIMELINE_ITEMS, MAX_CODEX_BYTES_PER_BOOK,
    MAX_CODEX_ENTRIES_PER_BOOK, MAX_CODEX_FILE_BYTES, MAX_MS_BYTES_PER_BOOK, MAX_PORTRAIT_BYTES,
    MAX_REQUEST_BYTES, MAX_SCENE_FRONT_BYTES, MAX_SCENES_PER_BOOK, MAX_TIMELINE_EVENTS_PER_BOOK,
    MAX_TIMELINE_YAML_BYTES, MAX_YAML_READ_BYTES, inspect_book_dir, inspect_book_dir_bounded,
};
pub(crate) use super::fs_scan::{
    collect_md_files_bounded, dir_fingerprint, read_regular_bounded, read_regular_prefix_bounded,
    read_validated_portrait,
};
use super::registry::same_book_path;
pub use super::scan_timeline::{scan_timeline, scan_timeline_shared};
use crate::codex::kinds::KindRef;
use crate::codex::{self, kind_label};
use crate::counts;
use crate::export::config::read_series_number;
use crate::model::{
    Alias, CodexKind, CodexKindDef, CountUnit, EntryName, FamilyLink, Ink, SeriesBookLink,
    SeriesBookOverview, SeriesBookStatus, SeriesBookSummary, SeriesCodexBookEntry,
    SeriesCodexDetail, SeriesCodexGroup, SeriesCodexMatchKind, SeriesCodexSnapshot, SeriesOverview,
    SeriesRecord, SeriesSummary,
};
use crate::project::format::ProjectFile;
use crate::project::plot::text_entry;
use crate::project::{Project, Shared, frontmatter};
use crate::store::hash;
use crate::{Error, Result};

#[derive(Default)]
pub struct ScanCache {
    entries: HashMap<(PathBuf, String, u64), CachedBookScan>,
}

#[derive(Clone)]
struct CachedBookScan {
    words: u32,
    chars: u32,
    words_truncated: bool,
}

impl ScanCache {
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub fn summarize_series(record: &SeriesRecord, open_project: Option<&Project>) -> SeriesSummary {
    let shared = open_project.map(|p| p.shared());
    summarize_series_shared(record, shared.as_ref())
}

pub fn summarize_series_shared(
    record: &SeriesRecord,
    open_shared: Option<&Arc<Shared>>,
) -> SeriesSummary {
    let open_info = open_shared.map(|s| s.lock_inner().snapshot().project);
    let mut books = Vec::with_capacity(record.books.len());
    for link in &record.books {
        let is_open = open_info
            .as_ref()
            .is_some_and(|oi| oi.id == link.project_id && same_book_path(&oi.root, &link.path));
        if is_open && let Some(oi) = &open_info {
            books.push(SeriesBookSummary {
                project_id: link.project_id.clone(),
                path: link.path.clone(),
                title: oi.title.clone(),
                book_number: link.book_number.clone(),
                status: SeriesBookStatus::Available,
                is_open: true,
            });
            continue;
        }
        let insp = inspect_book_dir(
            Path::new(&link.path),
            Some(&link.project_id),
            &link.last_known_title,
        );
        books.push(SeriesBookSummary {
            project_id: link.project_id.clone(),
            path: link.path.clone(),
            title: insp.title,
            book_number: link.book_number.clone(),
            status: insp.status,
            is_open: false,
        });
    }
    SeriesSummary {
        id: record.id.clone(),
        title: record.title.clone(),
        book_count: books.len() as u32,
        books,
    }
}

pub fn scan_overview(
    record: &SeriesRecord,
    open_project: Option<&Project>,
    cache: &mut ScanCache,
) -> SeriesOverview {
    let shared = open_project.map(|p| p.shared());
    scan_overview_shared(record, shared.as_ref(), cache)
}

pub fn scan_overview_shared(
    record: &SeriesRecord,
    open_shared: Option<&Arc<Shared>>,
    cache: &mut ScanCache,
) -> SeriesOverview {
    let open_snap = open_shared.map(|s| {
        let g = s.lock_inner();
        (g.snapshot().project, g.store.manuscript_counts())
    });
    let mut books = Vec::with_capacity(record.books.len());
    let mut total_words = 0u32;
    let mut words_truncated = false;
    let mut truncated = false;
    let mut req_budget = MAX_REQUEST_BYTES;

    for link in &record.books {
        let is_open = open_snap.as_ref().is_some_and(|(oi, _)| {
            oi.id == link.project_id && same_book_path(&oi.root, &link.path)
        });
        if is_open && let Some((oi, c)) = &open_snap {
            total_words = total_words.saturating_add(c.words);
            let meta_mismatch = oi.series.as_deref() != Some(record.title.as_str())
                || oi.series_number != link.book_number
                || oi.series_id.as_deref() != Some(record.id.as_str());
            books.push(SeriesBookOverview {
                project_id: link.project_id.clone(),
                path: link.path.clone(),
                title: oi.title.clone(),
                book_number: link.book_number.clone(),
                status: SeriesBookStatus::Available,
                is_open: true,
                words: c.words,
                chars: c.chars,
                target: oi.targets.project,
                target_unit: oi.targets.unit,
                meta_mismatch,
                file_series: oi.series.clone(),
                file_series_number: oi.series_number.clone(),
                file_series_id: oi.series_id.clone(),
            });
            continue;
        }
        if req_budget == 0 {
            truncated = true;
            words_truncated = true;
            continue;
        }
        let insp = inspect_book_dir_bounded(
            Path::new(&link.path),
            Some(&link.project_id),
            &link.last_known_title,
            req_budget,
        );
        req_budget = req_budget.saturating_sub(insp.yaml_bytes);
        if insp.status != SeriesBookStatus::Available {
            books.push(SeriesBookOverview {
                project_id: link.project_id.clone(),
                path: link.path.clone(),
                title: insp.title,
                book_number: link.book_number.clone(),
                status: insp.status,
                is_open: false,
                words: 0,
                chars: 0,
                target: None,
                target_unit: CountUnit::Words,
                meta_mismatch: false,
                file_series: None,
                file_series_number: None,
                file_series_id: None,
            });
            continue;
        }
        let canon = insp.canonical_root.expect("available has root");
        let cfg = insp.config.expect("available has config");
        let fp = dir_fingerprint(&canon);
        let key = (canon.clone(), link.project_id.clone(), fp);
        let (words, chars, w_trunc) = if let Some(hit) = cache.entries.get(&key) {
            (hit.words, hit.chars, hit.words_truncated)
        } else {
            let (w, ch, wt) = count_manuscript_on_disk(&canon, &mut req_budget);
            if !wt {
                cache.entries.insert(
                    key,
                    CachedBookScan {
                        words: w,
                        chars: ch,
                        words_truncated: false,
                    },
                );
            }
            (w, ch, wt)
        };
        if w_trunc {
            words_truncated = true;
            truncated = true;
        }
        total_words = total_words.saturating_add(words);
        let targets = cfg.targets();
        let file_series = text_entry(&cfg, "series");
        let file_series_number = read_series_number(&cfg);
        let file_series_id = text_entry(&cfg, "series_id").filter(|s| super::is_valid_series_id(s));
        books.push(SeriesBookOverview {
            project_id: link.project_id.clone(),
            path: link.path.clone(),
            title: insp.title,
            book_number: link.book_number.clone(),
            status: SeriesBookStatus::Available,
            is_open: false,
            words,
            chars,
            target: targets.project,
            target_unit: targets.unit,
            meta_mismatch: false,
            file_series,
            file_series_number,
            file_series_id,
        });
    }

    SeriesOverview {
        id: record.id.clone(),
        title: record.title.clone(),
        books,
        total_words,
        words_truncated,
        truncated,
    }
}

fn count_manuscript_on_disk(root: &Path, req_budget: &mut u64) -> (u32, u32, bool) {
    let ms = root.join("manuscript");
    if !ms.is_dir() {
        return (0, 0, false);
    }
    let mut files = Vec::new();
    let mut trunc = false;
    collect_md_files_bounded(&ms, root, MAX_SCENES_PER_BOOK, &mut files, &mut trunc);
    let mut words = 0u32;
    let mut chars = 0u32;
    let mut book_budget = MAX_MS_BYTES_PER_BOOK;
    for path in files {
        let cap = book_budget.min(*req_budget);
        if cap == 0 {
            trunc = true;
            break;
        }
        match read_regular_bounded(&path, cap) {
            Ok(Some(bytes)) => {
                let len = bytes.len() as u64;
                book_budget = book_budget.saturating_sub(len);
                *req_budget = req_budget.saturating_sub(len);
                let split = frontmatter::split_doc(&bytes);
                let body = String::from_utf8_lossy(split.body);
                let c = counts::count(&body);
                words = words.saturating_add(c.words);
                chars = chars.saturating_add(c.chars);
            }
            Ok(None) => {
                trunc = true;
            }
            Err(_) => {}
        }
    }
    (words, chars, trunc)
}

#[derive(Clone)]
pub(crate) struct RawCodexEntry {
    pub project_id: String,
    pub book_title: String,
    pub book_number: Option<String>,
    pub is_open: bool,
    pub entry_id: String,
    pub title: String,
    pub kind: CodexKind,
    pub custom_kind: Option<String>,
    pub custom_kind_name: Option<String>,
    pub custom_kind_color: Option<Ink>,
    pub aliases: Vec<Alias>,
    pub summary: Option<String>,
    pub tint: Option<Ink>,
    pub portrait: Option<String>,
    pub portrait_focus: Option<[f32; 2]>,
    pub link: bool,
    pub name: Option<EntryName>,
    pub family: Vec<FamilyLink>,
    pub meta: BTreeMap<String, JsonValue>,
    pub body: String,
    pub file_hash: String,
}

impl RawCodexEntry {
    fn to_book_entry(&self) -> SeriesCodexBookEntry {
        SeriesCodexBookEntry {
            project_id: self.project_id.clone(),
            book_title: self.book_title.clone(),
            book_number: self.book_number.clone(),
            is_open: self.is_open,
            entry_id: self.entry_id.clone(),
            title: self.title.clone(),
            kind: self.kind,
            custom_kind: self.custom_kind.clone(),
            custom_kind_name: self.custom_kind_name.clone(),
            custom_kind_color: self.custom_kind_color,
            aliases: self.aliases.clone(),
            summary: self.summary.clone(),
            tint: self.tint,
            portrait: self.portrait.clone(),
            portrait_focus: self.portrait_focus,
            link: self.link,
            has_family: !self.family.is_empty(),
            has_name: self.name.is_some(),
            file_hash: self.file_hash.clone(),
        }
    }
}

pub(crate) fn read_open_codex_entries_shared(
    shared: &Arc<Shared>,
    link: &SeriesBookLink,
) -> Vec<RawCodexEntry> {
    let g = shared.lock_inner();
    let snap = g.snapshot().project;
    let custom_defs = g.custom_kinds();
    let custom_map: HashMap<&str, &CodexKindDef> =
        custom_defs.iter().map(|d| (d.id.as_str(), d)).collect();
    let mut out = Vec::new();
    for e in &g.codex.entries {
        let Ok(node) = g.store.get(&e.id) else {
            continue;
        };
        let Some(kind_ref) = KindRef::of_path(&node.path) else {
            continue;
        };
        if g.disk.verify_no_symlink_ancestors(&node.path).is_err() {
            continue;
        }
        let Ok(Some(raw_bytes)) = g
            .disk
            .read_regular_max_opt(&node.path, MAX_CODEX_FILE_BYTES)
        else {
            continue;
        };
        let Ok((split, front)) = frontmatter::parse(&raw_bytes) else {
            continue;
        };
        if front.id.as_deref() != Some(e.id.as_str()) {
            continue;
        }
        let file_hash = hash(&raw_bytes);
        let fallback_title = Path::new(&node.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| e.id.clone());
        let title = front
            .title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_title);
        let mut warn = Vec::new();
        let parsed = codex::entry(
            &e.id,
            kind_ref.kind(),
            kind_ref.custom().map(str::to_string),
            title,
            node.path.clone(),
            &front,
            &mut warn,
        );
        let body = String::from_utf8_lossy(split.body).into_owned();
        let cdef = parsed
            .custom_kind
            .as_deref()
            .and_then(|id| custom_map.get(id));
        out.push(RawCodexEntry {
            project_id: link.project_id.clone(),
            book_title: snap.title.clone(),
            book_number: link.book_number.clone(),
            is_open: true,
            entry_id: parsed.id,
            title: parsed.title,
            kind: parsed.kind,
            custom_kind: parsed.custom_kind,
            custom_kind_name: cdef.map(|d| d.name.clone()),
            custom_kind_color: cdef.map(|d| d.color),
            aliases: parsed.aliases,
            summary: parsed.summary,
            tint: parsed.tint,
            portrait: parsed.portrait,
            portrait_focus: parsed.portrait_focus,
            link: parsed.link,
            name: parsed.name,
            family: parsed.family,
            meta: parsed.meta,
            body,
            file_hash,
        });
    }
    out
}

pub(crate) fn scan_sibling_codex_entries(
    canon_root: &Path,
    cfg: &ProjectFile,
    link: &SeriesBookLink,
    book_title: &str,
    req_budget: &mut u64,
    truncated: &mut bool,
) -> Vec<RawCodexEntry> {
    let codex_dir = canon_root.join("codex");
    if !codex_dir.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_md_files_bounded(
        &codex_dir,
        canon_root,
        MAX_CODEX_ENTRIES_PER_BOOK,
        &mut files,
        truncated,
    );
    let mut custom_dirs = Vec::new();
    for path in &files {
        if let Ok(rel) = path.strip_prefix(canon_root) {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if let Some(cid) = codex::custom_of_path(&rel_str) {
                custom_dirs.push(cid);
            }
        }
    }
    let custom_defs = crate::codex::kinds::resolve(&cfg.codex_kind_defs(), &custom_dirs);
    let custom_map: HashMap<&str, &CodexKindDef> =
        custom_defs.iter().map(|d| (d.id.as_str(), d)).collect();

    let mut book_budget = MAX_CODEX_BYTES_PER_BOOK;
    let mut out = Vec::new();
    for path in files {
        let Ok(rel) = path.strip_prefix(canon_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let Some(kind_ref) = KindRef::of_path(&rel_str) else {
            continue;
        };
        let cap = MAX_CODEX_FILE_BYTES.min(book_budget).min(*req_budget);
        if cap == 0 {
            *truncated = true;
            break;
        }
        let Ok(Some(bytes)) = read_regular_bounded(&path, cap) else {
            *truncated = true;
            continue;
        };
        let len = bytes.len() as u64;
        book_budget = book_budget.saturating_sub(len);
        *req_budget = req_budget.saturating_sub(len);
        let Ok((split, front)) = frontmatter::parse(&bytes) else {
            continue;
        };
        let Some(entry_id) = front.id.clone().filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let fallback_title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| entry_id.clone());
        let title = front
            .title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_title);
        let nfc_path: String = rel_str.nfc().collect();
        let mut warn = Vec::new();
        let parsed = codex::entry(
            &entry_id,
            kind_ref.kind(),
            kind_ref.custom().map(str::to_string),
            title,
            nfc_path,
            &front,
            &mut warn,
        );
        let body = String::from_utf8_lossy(split.body).into_owned();
        let file_hash = hash(&bytes);
        let cdef = parsed
            .custom_kind
            .as_deref()
            .and_then(|id| custom_map.get(id));
        out.push(RawCodexEntry {
            project_id: link.project_id.clone(),
            book_title: book_title.to_string(),
            book_number: link.book_number.clone(),
            is_open: false,
            entry_id: parsed.id,
            title: parsed.title,
            kind: parsed.kind,
            custom_kind: parsed.custom_kind,
            custom_kind_name: cdef.map(|d| d.name.clone()),
            custom_kind_color: cdef.map(|d| d.color),
            aliases: parsed.aliases,
            summary: parsed.summary,
            tint: parsed.tint,
            portrait: parsed.portrait,
            portrait_focus: parsed.portrait_focus,
            link: parsed.link,
            name: parsed.name,
            family: parsed.family,
            meta: parsed.meta,
            body,
            file_hash,
        });
    }
    out
}

pub(crate) fn compute_differing_fields(a: &RawCodexEntry, b: &RawCodexEntry) -> Vec<String> {
    let mut diff = Vec::new();
    if a.title != b.title {
        diff.push("title".into());
    }
    if a.aliases != b.aliases {
        diff.push("aliases".into());
    }
    if a.summary != b.summary {
        diff.push("summary".into());
    }
    if a.body.trim_end() != b.body.trim_end() {
        diff.push("body".into());
    }
    if a.meta != b.meta {
        diff.push("meta".into());
    }
    if a.family != b.family {
        diff.push("family".into());
    }
    if a.name != b.name {
        diff.push("name".into());
    }
    if a.link != b.link {
        diff.push("link".into());
    }
    if a.portrait != b.portrait || a.portrait_focus != b.portrait_focus {
        diff.push("portrait".into());
    }
    diff
}

pub fn scan_codex(record: &SeriesRecord, open_project: Option<&Project>) -> SeriesCodexSnapshot {
    let shared = open_project.map(|p| p.shared());
    scan_codex_shared(record, shared.as_ref())
}

pub fn scan_codex_shared(
    record: &SeriesRecord,
    open_shared: Option<&Arc<Shared>>,
) -> SeriesCodexSnapshot {
    let open_info = open_shared.map(|s| s.lock_inner().snapshot().project);
    let mut all_entries: Vec<RawCodexEntry> = Vec::new();
    let mut unavailable_books = Vec::new();
    let mut truncated = false;
    let mut req_budget = MAX_REQUEST_BYTES;

    for link in &record.books {
        let is_open = open_info
            .as_ref()
            .is_some_and(|oi| oi.id == link.project_id && same_book_path(&oi.root, &link.path));
        if is_open && let Some(shared) = open_shared {
            all_entries.extend(read_open_codex_entries_shared(shared, link));
            continue;
        }
        if req_budget == 0 {
            truncated = true;
            continue;
        }
        let insp = inspect_book_dir_bounded(
            Path::new(&link.path),
            Some(&link.project_id),
            &link.last_known_title,
            req_budget,
        );
        req_budget = req_budget.saturating_sub(insp.yaml_bytes);
        if insp.status != SeriesBookStatus::Available {
            unavailable_books.push(SeriesBookSummary {
                project_id: link.project_id.clone(),
                path: link.path.clone(),
                title: insp.title,
                book_number: link.book_number.clone(),
                status: insp.status,
                is_open: false,
            });
            continue;
        }
        let canon = insp.canonical_root.expect("available");
        let cfg = insp.config.expect("available");
        all_entries.extend(scan_sibling_codex_entries(
            &canon,
            &cfg,
            link,
            &insp.title,
            &mut req_budget,
            &mut truncated,
        ));
    }

    let groups_raw = group_codex_entries(all_entries);
    let mut groups: Vec<SeriesCodexGroup> = Vec::with_capacity(groups_raw.len());
    for (match_kind, list) in groups_raw {
        let primary = list.iter().find(|e| e.is_open).unwrap_or(&list[0]);
        let mut diff_set: Vec<String> = Vec::new();
        for other in &list {
            if other.project_id == primary.project_id && other.entry_id == primary.entry_id {
                continue;
            }
            for f in compute_differing_fields(primary, other) {
                if !diff_set.contains(&f) {
                    diff_set.push(f);
                }
            }
        }
        let key = match match_kind {
            SeriesCodexMatchKind::Id => format!("id:{}", primary.entry_id),
            SeriesCodexMatchKind::Name => format!(
                "name:{}:{}",
                kind_label(primary.kind, primary.custom_kind.as_deref()),
                fold_name(&primary.title)
            ),
        };
        groups.push(SeriesCodexGroup {
            key,
            title: primary.title.clone(),
            kind: primary.kind,
            custom_kind: primary.custom_kind.clone(),
            custom_kind_name: primary.custom_kind_name.clone(),
            custom_kind_color: primary.custom_kind_color,
            tint: primary.tint,
            match_kind,
            differs: !diff_set.is_empty(),
            differing_fields: diff_set,
            entries: list.iter().map(RawCodexEntry::to_book_entry).collect(),
        });
    }

    groups.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then_with(|| a.custom_kind.cmp(&b.custom_kind))
            .then_with(|| fold_name(&a.title).cmp(&fold_name(&b.title)))
            .then_with(|| a.key.cmp(&b.key))
    });

    SeriesCodexSnapshot {
        series_id: record.id.clone(),
        series_title: record.title.clone(),
        groups,
        unavailable_books,
        truncated,
    }
}

fn group_codex_entries(
    all_entries: Vec<RawCodexEntry>,
) -> Vec<(SeriesCodexMatchKind, Vec<RawCodexEntry>)> {
    let mut id_groups: Vec<(SeriesCodexMatchKind, Vec<RawCodexEntry>)> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for entry in all_entries {
        if let Some(&gi) = by_id.get(&entry.entry_id)
            && !id_groups[gi]
                .1
                .iter()
                .any(|e| e.project_id == entry.project_id)
        {
            id_groups[gi].1.push(entry);
            continue;
        }
        let idx = id_groups.len();
        by_id.entry(entry.entry_id.clone()).or_insert(idx);
        id_groups.push((SeriesCodexMatchKind::Id, vec![entry]));
    }

    let mut merged: Vec<(SeriesCodexMatchKind, Vec<RawCodexEntry>)> = Vec::new();
    let mut by_name: HashMap<(String, String), Vec<usize>> = HashMap::new();
    let mut next_slot: HashMap<(String, String, String), usize> = HashMap::new();
    for (kind, entries) in id_groups {
        let first = &entries[0];
        let name_key = (
            kind_label(first.kind, first.custom_kind.as_deref()).to_string(),
            fold_name(&first.title),
        );
        let start_pos = entries
            .iter()
            .filter_map(|e| {
                next_slot
                    .get(&(name_key.0.clone(), name_key.1.clone(), e.project_id.clone()))
                    .copied()
            })
            .max()
            .unwrap_or(0);
        let target = by_name.get(&name_key).and_then(|cands| {
            cands
                .iter()
                .enumerate()
                .skip(start_pos)
                .find(|&(_, &mi)| {
                    !entries
                        .iter()
                        .any(|e| merged[mi].1.iter().any(|m| m.project_id == e.project_id))
                })
                .map(|(pos, &mi)| (pos, mi))
        });
        if let Some((pos, mi)) = target {
            merged[mi].0 = SeriesCodexMatchKind::Name;
            for e in &entries {
                next_slot.insert(
                    (name_key.0.clone(), name_key.1.clone(), e.project_id.clone()),
                    pos + 1,
                );
            }
            merged[mi].1.extend(entries);
        } else {
            let mi = merged.len();
            let vec = by_name.entry(name_key.clone()).or_default();
            let pos = vec.len();
            vec.push(mi);
            for e in &entries {
                next_slot.insert(
                    (name_key.0.clone(), name_key.1.clone(), e.project_id.clone()),
                    pos + 1,
                );
            }
            merged.push((kind, entries));
        }
    }
    merged
}

fn kind_rank(kind: CodexKind) -> u8 {
    match kind {
        CodexKind::Character => 0,
        CodexKind::Place => 1,
        CodexKind::Item => 2,
        CodexKind::Lore => 3,
        CodexKind::Custom => 4,
    }
}

pub fn read_codex_detail(
    record: &SeriesRecord,
    project_id: &str,
    entry_id: &str,
    open_project: Option<&Project>,
) -> Result<SeriesCodexDetail> {
    let shared = open_project.map(|p| p.shared());
    read_codex_detail_shared(record, project_id, entry_id, shared.as_ref())
}

pub fn read_codex_detail_shared(
    record: &SeriesRecord,
    project_id: &str,
    entry_id: &str,
    open_shared: Option<&Arc<Shared>>,
) -> Result<SeriesCodexDetail> {
    let link = record
        .books
        .iter()
        .find(|b| b.project_id == project_id)
        .ok_or_else(|| Error::NotFound(format!("book {project_id}")))?;
    let open_info = open_shared.map(|s| s.lock_inner().snapshot().project);
    let is_open = open_info
        .as_ref()
        .is_some_and(|oi| oi.id == link.project_id && same_book_path(&oi.root, &link.path));

    let entry = if is_open && let Some(shared) = open_shared {
        read_open_codex_entries_shared(shared, link)
            .into_iter()
            .find(|e| e.entry_id == entry_id)
            .ok_or_else(|| Error::NotFound(format!("codex entry {entry_id}")))?
    } else {
        let insp = inspect_book_dir(
            Path::new(&link.path),
            Some(&link.project_id),
            &link.last_known_title,
        );
        if insp.status != SeriesBookStatus::Available {
            return Err(Error::NotFound(format!("book {project_id} unavailable")));
        }
        let canon = insp.canonical_root.expect("available");
        let cfg = insp.config.expect("available");
        let mut budget = MAX_CODEX_BYTES_PER_BOOK;
        let mut trunc = false;
        scan_sibling_codex_entries(&canon, &cfg, link, &insp.title, &mut budget, &mut trunc)
            .into_iter()
            .find(|e| e.entry_id == entry_id)
            .ok_or_else(|| Error::NotFound(format!("codex entry {entry_id}")))?
    };

    let differing_fields = if !is_open
        && let Some(shared) = open_shared
        && let Some(oi) = &open_info
        && let Some(open_link) = record
            .books
            .iter()
            .find(|b| b.project_id == oi.id && same_book_path(&oi.root, &b.path))
    {
        let open_entries = read_open_codex_entries_shared(shared, open_link);
        let peer = open_entries
            .iter()
            .find(|e| e.entry_id == entry.entry_id)
            .or_else(|| {
                let target_kind = kind_label(entry.kind, entry.custom_kind.as_deref());
                let target_name = fold_name(&entry.title);
                open_entries.iter().find(|e| {
                    kind_label(e.kind, e.custom_kind.as_deref()) == target_kind
                        && fold_name(&e.title) == target_name
                })
            });
        peer.map(|p| compute_differing_fields(p, &entry))
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    Ok(SeriesCodexDetail {
        project_id: entry.project_id,
        book_title: entry.book_title,
        entry_id: entry.entry_id,
        title: entry.title,
        kind: entry.kind,
        custom_kind: entry.custom_kind,
        custom_kind_name: entry.custom_kind_name,
        custom_kind_color: entry.custom_kind_color,
        aliases: entry.aliases,
        summary: entry.summary,
        tint: entry.tint,
        portrait: entry.portrait,
        portrait_focus: entry.portrait_focus,
        link: entry.link,
        name: entry.name,
        family: entry.family,
        meta: entry.meta,
        body: entry.body,
        file_hash: entry.file_hash,
        differing_fields,
    })
}
