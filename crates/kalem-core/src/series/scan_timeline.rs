use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use serde_json::Value as JsonValue;

use super::registry::same_book_path;
use super::scan::{
    MAX_AGGREGATE_TIMELINE_ITEMS, MAX_MS_BYTES_PER_BOOK, MAX_REQUEST_BYTES, MAX_SCENE_FRONT_BYTES,
    MAX_SCENES_PER_BOOK, MAX_TIMELINE_EVENTS_PER_BOOK, MAX_TIMELINE_YAML_BYTES,
    collect_md_files_bounded, inspect_book_dir_bounded, read_regular_bounded,
    read_regular_prefix_bounded, scan_sibling_codex_entries,
};
use crate::calendar::{
    Calendar, CalendarConfig, Lang, StoryInstant, legacy_instant, parse_canonical,
};
use crate::model::{
    SeriesBookLink, SeriesBookStatus, SeriesBookSummary, SeriesRecord, SeriesTimelineBookGroup,
    SeriesTimelineItem, SeriesTimelineItemKind, SeriesTimelineSnapshot,
};
use crate::project::format::{ProjectFile, from_yaml};
use crate::project::frontmatter;
use crate::project::{Project, Shared, codex as proj_codex};
use crate::store::NodeData;
use crate::timeline::{TIMELINE_FILE, TimelineFile};

fn read_calendar_config(cfg: &ProjectFile) -> CalendarConfig {
    let Some(val) = cfg.extra.get("calendar") else {
        return CalendarConfig::default();
    };
    serde_json::from_value::<CalendarConfig>(val.clone()).unwrap_or_default()
}

fn calendar_name(cfg: &CalendarConfig) -> String {
    if let Some(c) = &cfg.custom
        && !c.name.trim().is_empty()
    {
        return c.name.clone();
    }
    serde_json::to_value(cfg.system)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "gregorian".into())
}

fn parse_when(cal: &Calendar, raw: &str) -> Option<StoryInstant> {
    parse_canonical(raw).ok().or_else(|| cal.parse(raw).ok())
}

fn meta_text(meta: &BTreeMap<String, JsonValue>, key: &str) -> Option<String> {
    match meta.get(key)? {
        JsonValue::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        JsonValue::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn scan_timeline(
    record: &SeriesRecord,
    open_project: Option<&Project>,
) -> SeriesTimelineSnapshot {
    let shared = open_project.map(|p| p.shared());
    scan_timeline_shared(record, shared.as_ref())
}

pub fn scan_timeline_shared(
    record: &SeriesRecord,
    open_shared: Option<&Arc<Shared>>,
) -> SeriesTimelineSnapshot {
    let open_info = open_shared.map(|s| s.lock_inner().snapshot().project);
    let mut all_items: Vec<SeriesTimelineItem> = Vec::new();
    let mut by_book: Vec<SeriesTimelineBookGroup> = Vec::new();
    let mut unavailable_books: Vec<SeriesBookSummary> = Vec::new();
    let mut truncated = false;
    let mut req_budget = MAX_REQUEST_BYTES;
    let mut cal_sigs: Vec<(
        crate::calendar::CalendarSystem,
        Option<String>,
        Option<String>,
    )> = Vec::new();

    for link in &record.books {
        let is_open = open_info
            .as_ref()
            .is_some_and(|oi| oi.id == link.project_id && same_book_path(&oi.root, &link.path));

        let (book_title, cal_cfg, mut book_items) = if is_open && let Some(shared) = open_shared {
            let g = shared.lock_inner();
            let snap = g.snapshot().project;
            let cal_cfg = read_calendar_config(&g.config);
            let lang = Lang::of(&g.config.lang);
            let cal = Calendar::new(&cal_cfg, lang).unwrap_or_else(|_| Calendar::gregorian(lang));
            let mut items = Vec::new();

            for id in proj_codex::manuscript_docs(&g.store) {
                if all_items.len() + items.len() >= MAX_AGGREGATE_TIMELINE_ITEMS {
                    truncated = true;
                    break;
                }
                let node = &g.store.nodes[id];
                if !matches!(node.data, NodeData::Doc(_)) {
                    continue;
                }
                let front = node.front();
                push_scene_timeline_item(
                    &mut items,
                    &cal,
                    link,
                    &snap.title,
                    true,
                    id,
                    &node.title(),
                    &front.meta,
                    front.synopsis.as_deref(),
                );
            }
            if let Ok(Some(bytes)) = g.disk.read_opt(TIMELINE_FILE)
                && let Ok(tf) = from_yaml::<TimelineFile>(&bytes)
            {
                push_events_timeline(
                    &mut items,
                    &cal,
                    link,
                    &snap.title,
                    true,
                    &tf,
                    MAX_AGGREGATE_TIMELINE_ITEMS.saturating_sub(all_items.len()),
                    &mut truncated,
                );
            }
            for e in &g.codex.entries {
                if all_items.len() + items.len() >= MAX_AGGREGATE_TIMELINE_ITEMS {
                    truncated = true;
                    break;
                }
                push_codex_timeline_items(
                    &mut items,
                    &cal,
                    link,
                    &snap.title,
                    true,
                    &e.id,
                    &e.title,
                    &e.meta,
                );
            }
            (snap.title, cal_cfg, items)
        } else {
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
            let cal_cfg = read_calendar_config(&cfg);
            let lang = Lang::of(&cfg.lang);
            let cal = Calendar::new(&cal_cfg, lang).unwrap_or_else(|_| Calendar::gregorian(lang));
            let mut items = Vec::new();

            let ms_dir = canon.join("manuscript");
            if ms_dir.is_dir() {
                let mut files = Vec::new();
                collect_md_files_bounded(
                    &ms_dir,
                    &canon,
                    MAX_SCENES_PER_BOOK,
                    &mut files,
                    &mut truncated,
                );
                for path in files {
                    if all_items.len() + items.len() >= MAX_AGGREGATE_TIMELINE_ITEMS {
                        truncated = true;
                        break;
                    }
                    let prefix_cap = MAX_SCENE_FRONT_BYTES.min(req_budget);
                    if prefix_cap == 0 {
                        truncated = true;
                        break;
                    }
                    let Ok(Some((bytes, hit_prefix))) =
                        read_regular_prefix_bounded(&path, MAX_MS_BYTES_PER_BOOK, prefix_cap)
                    else {
                        truncated = true;
                        continue;
                    };
                    req_budget = req_budget.saturating_sub(bytes.len() as u64);
                    let split = frontmatter::split_doc(&bytes);
                    if hit_prefix
                        && split.yaml.is_empty()
                        && (bytes.starts_with(b"---\n")
                            || bytes.starts_with(b"---\r\n")
                            || bytes.starts_with(b"\xEF\xBB\xBF---\n")
                            || bytes.starts_with(b"\xEF\xBB\xBF---\r\n"))
                    {
                        truncated = true;
                        continue;
                    }
                    let Ok((_, front)) = frontmatter::parse(&bytes) else {
                        continue;
                    };
                    let id = front
                        .id
                        .clone()
                        .unwrap_or_else(|| path.to_string_lossy().into_owned());
                    let title = front.title.clone().unwrap_or_else(|| {
                        path.file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| id.clone())
                    });
                    push_scene_timeline_item(
                        &mut items,
                        &cal,
                        link,
                        &insp.title,
                        false,
                        &id,
                        &title,
                        &front.meta,
                        front.synopsis.as_deref(),
                    );
                }
            }

            let tl_path = canon.join(TIMELINE_FILE);
            let tl_cap = MAX_TIMELINE_YAML_BYTES.min(req_budget);
            if tl_cap > 0
                && let Ok(Some(bytes)) = read_regular_bounded(&tl_path, tl_cap)
            {
                req_budget = req_budget.saturating_sub(bytes.len() as u64);
                if let Ok(tf) = from_yaml::<TimelineFile>(&bytes) {
                    push_events_timeline(
                        &mut items,
                        &cal,
                        link,
                        &insp.title,
                        false,
                        &tf,
                        MAX_AGGREGATE_TIMELINE_ITEMS.saturating_sub(all_items.len()),
                        &mut truncated,
                    );
                }
            }

            let codex_entries = scan_sibling_codex_entries(
                &canon,
                &cfg,
                link,
                &insp.title,
                &mut req_budget,
                &mut truncated,
            );
            for e in &codex_entries {
                if all_items.len() + items.len() >= MAX_AGGREGATE_TIMELINE_ITEMS {
                    truncated = true;
                    break;
                }
                push_codex_timeline_items(
                    &mut items,
                    &cal,
                    link,
                    &insp.title,
                    false,
                    &e.entry_id,
                    &e.title,
                    &e.meta,
                );
            }
            (insp.title, cal_cfg, items)
        };

        let custom_sig = cal_cfg
            .custom
            .as_ref()
            .and_then(|c| serde_json::to_string(c).ok());
        cal_sigs.push((cal_cfg.system, cal_cfg.anchor.clone(), custom_sig));
        book_items.sort_by(|a, b| {
            a.order_day
                .cmp(&b.order_day)
                .then_with(|| a.title.cmp(&b.title))
        });
        all_items.extend(book_items.clone());
        by_book.push(SeriesTimelineBookGroup {
            project_id: link.project_id.clone(),
            book_title,
            book_number: link.book_number.clone(),
            calendar_name: calendar_name(&cal_cfg),
            items: book_items,
        });
    }

    let calendars_compatible = cal_sigs
        .first()
        .is_none_or(|first| cal_sigs.iter().all(|s| s == first));
    all_items.sort_by(|a, b| {
        a.order_day
            .cmp(&b.order_day)
            .then_with(|| a.title.cmp(&b.title))
    });
    if all_items.len() > MAX_AGGREGATE_TIMELINE_ITEMS {
        all_items.truncate(MAX_AGGREGATE_TIMELINE_ITEMS);
        truncated = true;
    }

    SeriesTimelineSnapshot {
        series_id: record.id.clone(),
        series_title: record.title.clone(),
        calendars_compatible,
        items: all_items,
        by_book,
        unavailable_books,
        truncated,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_scene_timeline_item(
    out: &mut Vec<SeriesTimelineItem>,
    cal: &Calendar,
    link: &SeriesBookLink,
    book_title: &str,
    is_open: bool,
    id: &str,
    title: &str,
    meta: &BTreeMap<String, JsonValue>,
    synopsis: Option<&str>,
) {
    let start = match meta_text(meta, "when") {
        Some(t) => parse_when(cal, &t),
        None => legacy_instant(
            meta_text(meta, "story_sort").as_deref(),
            meta_text(meta, "story_date").as_deref(),
        ),
    };
    let Some(mut start) = start else {
        return;
    };
    if matches!(meta.get("circa"), Some(JsonValue::Bool(true))) {
        start.circa = true;
    }
    let end = meta_text(meta, "when_end")
        .and_then(|t| parse_when(cal, &t))
        .filter(|e| e.order() >= start.order());
    out.push(SeriesTimelineItem {
        id: format!("{}:scene:{id}", link.project_id),
        project_id: link.project_id.clone(),
        book_title: book_title.to_string(),
        book_number: link.book_number.clone(),
        is_open,
        kind: SeriesTimelineItemKind::Scene,
        title: title.to_string(),
        when_display: cal.format(&start),
        when_end_display: end.as_ref().map(|e| cal.format(e)),
        order_day: start.day,
        circa: start.circa,
        is_memory: matches!(meta.get("is_memory"), Some(JsonValue::Bool(true))),
        notes: synopsis.map(str::to_string),
    });
}

#[allow(clippy::too_many_arguments)]
fn push_events_timeline(
    out: &mut Vec<SeriesTimelineItem>,
    cal: &Calendar,
    link: &SeriesBookLink,
    book_title: &str,
    is_open: bool,
    tf: &TimelineFile,
    remaining: usize,
    truncated: &mut bool,
) {
    for (idx, ev) in tf.events.iter().enumerate() {
        if idx >= MAX_TIMELINE_EVENTS_PER_BOOK || out.len() >= remaining {
            *truncated = true;
            break;
        }
        let Some(mut start) = parse_when(cal, &ev.when) else {
            continue;
        };
        start.circa |= ev.circa;
        let end = ev
            .when_end
            .as_deref()
            .and_then(|t| parse_when(cal, t))
            .filter(|e| e.order() >= start.order());
        out.push(SeriesTimelineItem {
            id: format!("{}:event:{}", link.project_id, ev.id),
            project_id: link.project_id.clone(),
            book_title: book_title.to_string(),
            book_number: link.book_number.clone(),
            is_open,
            kind: SeriesTimelineItemKind::Event,
            title: ev.title.clone(),
            when_display: cal.format(&start),
            when_end_display: end.as_ref().map(|e| cal.format(e)),
            order_day: start.day,
            circa: start.circa,
            is_memory: ev.is_memory,
            notes: ev.notes.clone(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn push_codex_timeline_items(
    out: &mut Vec<SeriesTimelineItem>,
    cal: &Calendar,
    link: &SeriesBookLink,
    book_title: &str,
    is_open: bool,
    entry_id: &str,
    title: &str,
    meta: &BTreeMap<String, JsonValue>,
) {
    let mut seen = HashSet::new();
    for (key, kind, end_key) in [
        ("born", SeriesTimelineItemKind::Born, None),
        ("died", SeriesTimelineItemKind::Died, None),
        ("date", SeriesTimelineItemKind::Date, Some("date_end")),
    ] {
        let Some(raw) = meta_text(meta, key) else {
            continue;
        };
        let Some(start) = parse_when(cal, &raw) else {
            continue;
        };
        if !seen.insert(key) {
            continue;
        }
        let end = end_key
            .and_then(|ek| meta_text(meta, ek))
            .and_then(|t| parse_when(cal, &t))
            .filter(|e| e.order() >= start.order());
        out.push(SeriesTimelineItem {
            id: format!("{}:codex:{entry_id}:{key}", link.project_id),
            project_id: link.project_id.clone(),
            book_title: book_title.to_string(),
            book_number: link.book_number.clone(),
            is_open,
            kind,
            title: title.to_string(),
            when_display: cal.format(&start),
            when_end_display: end.as_ref().map(|e| cal.format(e)),
            order_day: start.day,
            circa: start.circa,
            is_memory: false,
            notes: None,
        });
    }
}
