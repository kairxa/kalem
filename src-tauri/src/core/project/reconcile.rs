use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, SystemTime};

use super::Disk;
use super::format::{FOLDER_FILE, FolderFile, Front, MANUSCRIPT, TRASH, from_yaml};
use super::frontmatter;
use super::ids::{self, new_id};
use crate::core::codex;
use crate::core::fs::TMP_SUFFIX;
use crate::core::store::{DocEntry, DocStore, Node, NodeData};
use crate::core::{Error, Result, log};
#[cfg(feature = "sync")]
use kalem_sync_engine::local::{AdoptedFile, Opaque};
#[cfg(feature = "sync")]
use kalem_sync_engine::model::B3;

const TMP_MAX_AGE: Duration = Duration::from_secs(60);

pub struct Scan {
    pub store: DocStore,
    pub incomplete: bool,
    #[cfg(feature = "sync")]
    pub adopted: Vec<AdoptedFile>,
}

struct Found {
    path: String,
    parent: Option<usize>,
    in_trash: bool,
    children: Vec<usize>,
    kind: FoundKind,
    kept: bool,
}

enum FoundKind {
    Folder {
        file: Option<FolderFile>,
        raw: Vec<u8>,
    },
    Doc {
        bytes: Vec<u8>,
        front: Front,
    },
}

impl FoundKind {
    fn id(&self) -> Option<&str> {
        match self {
            FoundKind::Folder { file, .. } => file.as_ref()?.front.id.as_deref(),
            FoundKind::Doc { front, .. } => front.id.as_deref(),
        }
        .filter(|id| ids::is_valid(id))
    }
}

fn skip(name: &str, is_dir: bool) -> bool {
    name.starts_with('.')
        || name.starts_with('~')
        || name == FOLDER_FILE
        || is_conflict_copy(name)
        || (!is_dir && !name.ends_with(".md"))
}

pub fn is_conflict_copy(name: &str) -> bool {
    crate::core::conflicts::by_name(name).is_some()
}

pub(super) fn skip_in(disk: &Disk, dir: &str, name: &str, is_dir: bool) -> bool {
    skip(name, is_dir) || (!is_dir && super::conflicts::is_onedrive_copy(disk, dir, name))
}

struct Cx<'a> {
    disk: &'a mut Disk,
    found: Vec<Found>,
    prev: HashMap<&'a str, &'a Node>,
    now: SystemTime,
    incomplete: bool,
    #[cfg(feature = "sync")]
    opaque: Option<&'a Opaque>,
    #[cfg(feature = "sync")]
    adopted: Vec<AdoptedFile>,
    idents: Option<&'a BTreeMap<String, String>>,
}

pub fn scan(disk: &mut Disk, now: SystemTime, prev: Option<&DocStore>) -> Result<Scan> {
    scan_inner(
        disk,
        now,
        prev,
        #[cfg(feature = "sync")]
        None,
        None,
    )
}

#[cfg(feature = "sync")]
pub(crate) fn scan_holding(
    disk: &mut Disk,
    now: SystemTime,
    prev: Option<&DocStore>,
    opaque: &Opaque,
    idents: &BTreeMap<String, String>,
) -> Result<Scan> {
    scan_inner(disk, now, prev, Some(opaque), Some(idents))
}

fn scan_inner(
    disk: &mut Disk,
    now: SystemTime,
    prev: Option<&DocStore>,
    #[cfg(feature = "sync")] opaque: Option<&Opaque>,
    idents: Option<&BTreeMap<String, String>>,
) -> Result<Scan> {
    let opening = prev.is_none();
    let mut cx = Cx {
        disk,
        found: Vec::new(),
        prev: prev
            .map(|p| p.nodes.values().map(|n| (n.path.as_str(), n)).collect())
            .unwrap_or_default(),
        now,
        incomplete: false,
        #[cfg(feature = "sync")]
        opaque,
        #[cfg(feature = "sync")]
        adopted: Vec::new(),
        idents,
    };
    clean_tmp(cx.disk, "", now)?;
    for dir in [MANUSCRIPT, TRASH] {
        if opening && cx.disk.stat(dir)?.is_none() {
            cx.disk.mkdir(dir)?;
        }
    }
    if cx.disk.stat(MANUSCRIPT)?.is_none() {
        return Err(Error::NotFound(format!("{MANUSCRIPT}/")));
    }
    let root = load(&mut cx, MANUSCRIPT.to_string(), true, None, false)?
        .expect("folders are never skipped");
    let mut trash = Vec::new();
    if cx.disk.stat(TRASH)?.is_some() {
        for e in cx.disk.list(TRASH)? {
            clean_tmp_entry(cx.disk, TRASH, &e, now)?;
            if !skip_in(cx.disk, TRASH, &e.name, e.is_dir) {
                let path = format!("{TRASH}/{}", e.name);
                trash.extend(load(&mut cx, path, e.is_dir, None, true)?);
            }
        }
    }

    let mut codex_roots = Vec::new();
    for kind in codex::KINDS {
        codex_roots.push(load_codex(
            &mut cx,
            &codex::kinds::KindRef::Builtin(kind),
            opening,
        )?);
    }
    for id in custom_dirs(cx.disk)? {
        codex_roots.push(load_codex(
            &mut cx,
            &codex::kinds::KindRef::Custom(id),
            opening,
        )?);
    }
    if opening {
        log_ignored_codex(cx.disk)?;
    }
    let research_root = load_research(&mut cx)?;

    let ids = settle_ids(&mut cx, prev);
    let (orders, mut synthetic) = settle_orders(&mut cx.found, &ids);
    for i in codex_roots.into_iter().chain([research_root]) {
        synthetic[i] = true;
    }

    let mut store = DocStore {
        manuscript: ids[root].clone(),
        ..Default::default()
    };
    for (i, f) in cx.found.into_iter().enumerate() {
        let data = match f.kind {
            FoundKind::Folder { file, raw } => NodeData::Folder {
                file: file.expect("settle_orders fills missing folder files"),
                raw,
                synthetic: synthetic[i],
            },
            FoundKind::Doc { bytes, front } => {
                let s = frontmatter::split_doc(&bytes);
                NodeData::Doc(DocEntry::new(
                    s.prefix.to_vec(),
                    front,
                    String::from_utf8_lossy(s.body).into_owned(),
                ))
            }
        };
        let node = Node {
            id: ids[i].clone(),
            path: f.path,
            parent: f.parent.map(|p| ids[p].clone()),
            in_trash: f.in_trash,
            children: orders[i].clone(),
            data,
        };
        store.nodes.insert(node.id.clone(), node);
    }
    let mut trash: Vec<String> = trash.into_iter().map(|i| ids[i].clone()).collect();
    trash.sort_by_cached_key(|id| store.nodes[id].title().to_lowercase());
    store.trash = trash;
    Ok(Scan {
        store,
        incomplete: cx.incomplete,
        #[cfg(feature = "sync")]
        adopted: cx.adopted,
    })
}

fn load_codex(cx: &mut Cx, kind: &codex::kinds::KindRef, opening: bool) -> Result<usize> {
    let path = kind.folder();
    let title = match kind {
        codex::kinds::KindRef::Builtin(k) => codex::kind_name(*k).to_string(),
        codex::kinds::KindRef::Custom(id) => id.clone(),
    };
    let index = cx.found.len();
    cx.found.push(Found {
        path: path.clone(),
        parent: None,
        in_trash: false,
        children: Vec::new(),
        kind: FoundKind::Folder {
            file: Some(FolderFile {
                front: Front {
                    id: Some(kind.folder_id()),
                    title: Some(title),
                    ..Default::default()
                },
                order: Vec::new(),
            }),
            raw: Vec::new(),
        },
        kept: false,
    });
    if cx.disk.stat(&path)?.is_some_and(|e| e.is_dir) {
        load_entries(cx, &path, index, opening)?;
    }
    Ok(index)
}

fn load_entries(cx: &mut Cx, dir: &str, parent: usize, opening: bool) -> Result<()> {
    for e in cx.disk.list(dir)? {
        clean_tmp_entry(cx.disk, dir, &e, cx.now)?;
        let path = format!("{dir}/{}", e.name);
        if e.is_dir && !skip(&e.name, true) {
            load_entries(cx, &path, parent, opening)?;
        } else if !skip_in(cx.disk, dir, &e.name, e.is_dir) {
            if let Some(i) = load_doc(cx, path, Some(parent), false)? {
                cx.found[parent].children.push(i);
            }
        } else if opening && !e.name.starts_with('.') && !e.name.ends_with(TMP_SUFFIX) {
            log(&format!(
                "{}: not a Codex entry, ignored",
                cx.disk.shown(&path)
            ));
        }
    }
    Ok(())
}

fn load_research(cx: &mut Cx) -> Result<usize> {
    use crate::core::research::{NOTES_FOLDER_ID, RESEARCH_DIR, ext_of, is_note_ext};
    let index = cx.found.len();
    cx.found.push(Found {
        path: RESEARCH_DIR.to_string(),
        parent: None,
        in_trash: false,
        children: Vec::new(),
        kind: FoundKind::Folder {
            file: Some(FolderFile {
                front: Front {
                    id: Some(NOTES_FOLDER_ID.to_string()),
                    title: Some("Research".into()),
                    ..Default::default()
                },
                order: Vec::new(),
            }),
            raw: Vec::new(),
        },
        kept: true,
    });
    let mut dirs = Vec::new();
    if cx.disk.stat(RESEARCH_DIR)?.is_some_and(|e| e.is_dir) {
        dirs.push(RESEARCH_DIR.to_string());
    }
    while let Some(dir) = dirs.pop() {
        for e in cx.disk.list(&dir)? {
            clean_tmp_entry(cx.disk, &dir, &e, cx.now)?;
            if e.name.starts_with('.') || e.name.ends_with(TMP_SUFFIX) {
                continue;
            }
            let path = format!("{dir}/{}", e.name);
            if e.is_dir {
                dirs.push(path);
            } else if e.is_file
                && is_note_ext(&ext_of(&e.name))
                && !is_conflict_copy(&e.name)
                && !super::conflicts::is_onedrive_copy(cx.disk, &dir, &e.name)
                && let Some(i) = load_doc(cx, path, Some(index), false)?
            {
                cx.found[index].children.push(i);
            }
        }
    }
    Ok(index)
}

fn log_ignored_codex(disk: &Disk) -> Result<()> {
    if !disk.stat(codex::CODEX_DIR)?.is_some_and(|e| e.is_dir) {
        return Ok(());
    }
    let kinds = codex::KINDS.map(codex::folder);
    for e in disk.list(codex::CODEX_DIR)? {
        let path = format!("{}/{}", codex::CODEX_DIR, e.name);
        let known = e.is_dir
            && (kinds.contains(&path.as_str())
                || path == codex::kinds::CUSTOM_DIR
                || path == super::boards::BOARDS_DIR);
        if !e.name.starts_with('.') && !known {
            log(&format!(
                "{}: not a Codex kind folder or entry, ignored",
                disk.shown(&path)
            ));
        }
    }
    if disk
        .stat(codex::kinds::CUSTOM_DIR)?
        .is_some_and(|e| e.is_dir)
    {
        for e in disk.list(codex::kinds::CUSTOM_DIR)? {
            if !e.name.starts_with('.') && !(e.is_dir && codex::kinds::is_custom_id(&e.name)) {
                log(&format!(
                    "{}: not a custom Codex kind folder (a lower-case id), ignored",
                    disk.shown(&format!("{}/{}", codex::kinds::CUSTOM_DIR, e.name))
                ));
            }
        }
    }
    Ok(())
}

fn custom_dirs(disk: &Disk) -> Result<Vec<String>> {
    if !disk
        .stat(codex::kinds::CUSTOM_DIR)?
        .is_some_and(|e| e.is_dir)
    {
        return Ok(Vec::new());
    }
    let mut out: Vec<String> = disk
        .list(codex::kinds::CUSTOM_DIR)?
        .into_iter()
        .filter(|e| e.is_dir && codex::kinds::is_custom_id(&e.name))
        .map(|e| e.name)
        .collect();
    out.sort();
    Ok(out)
}

fn load(
    cx: &mut Cx,
    path: String,
    is_dir: bool,
    parent: Option<usize>,
    in_trash: bool,
) -> Result<Option<usize>> {
    if !is_dir {
        return load_doc(cx, path, parent, in_trash);
    }
    let (kind, kept) = load_folder(cx, &path);
    let index = cx.found.len();
    cx.found.push(Found {
        path: path.clone(),
        parent,
        in_trash,
        children: Vec::new(),
        kind,
        kept,
    });
    for e in cx.disk.list(&path)? {
        clean_tmp_entry(cx.disk, &path, &e, cx.now)?;
        if !skip_in(cx.disk, &path, &e.name, e.is_dir) {
            let child = format!("{path}/{}", e.name);
            if let Some(c) = load(cx, child, e.is_dir, Some(index), in_trash)? {
                cx.found[index].children.push(c);
            }
        }
    }
    Ok(Some(index))
}

fn load_doc(
    cx: &mut Cx,
    path: String,
    parent: Option<usize>,
    in_trash: bool,
) -> Result<Option<usize>> {
    let (kind, kept) = match read_doc(cx.disk, &path) {
        Ok(kind) => (kind, false),
        Err(e) => {
            cx.incomplete = true;
            let Some(NodeData::Doc(d)) = cx.prev.get(path.as_str()).map(|n| &n.data) else {
                log(&format!(
                    "skipped {} for now: {}",
                    cx.disk.shown(&path),
                    cx.disk.shown_err(&e)
                ));
                return Ok(None);
            };
            log(&format!(
                "{}: {}; keeping the last good version",
                cx.disk.shown(&path),
                cx.disk.shown_err(&e)
            ));
            let kind = FoundKind::Doc {
                bytes: d.file_bytes(),
                front: d.front.clone(),
            };
            (kind, true)
        }
    };
    let index = cx.found.len();
    cx.found.push(Found {
        path,
        parent,
        in_trash,
        children: Vec::new(),
        kind,
        kept,
    });
    Ok(Some(index))
}

pub(crate) fn parse_doc(bytes: &[u8]) -> std::result::Result<Front, String> {
    let (s, front) = frontmatter::parse(bytes)?;
    if std::str::from_utf8(s.body).is_err() {
        return Err("body is not valid UTF-8".into());
    }
    Ok(front)
}

pub(crate) fn parse_folder_file(bytes: &[u8]) -> std::result::Result<FolderFile, String> {
    from_yaml::<FolderFile>(bytes)
}

fn read_doc(disk: &Disk, path: &str) -> Result<FoundKind> {
    let bytes = disk.read(path)?;
    let front = parse_doc(&bytes).map_err(|m| disk.format_err(path, m))?;
    Ok(FoundKind::Doc { bytes, front })
}

fn load_folder(cx: &mut Cx, path: &str) -> (FoundKind, bool) {
    let file_path = format!("{path}/{FOLDER_FILE}");
    let err = match cx.disk.read_opt(&file_path) {
        Ok(None) => String::new(),
        Ok(Some(raw)) => match parse_folder_file(&raw) {
            Ok(file) => {
                let file = Some(file);
                return (FoundKind::Folder { file, raw }, false);
            }
            Err(m) => m,
        },
        Err(e) => cx.disk.shown_err(&e),
    };
    let missing = || FoundKind::Folder {
        file: None,
        raw: Vec::new(),
    };
    if err.is_empty() {
        return (missing(), false);
    }
    cx.incomplete = true;
    match cx.prev.get(path).map(|n| &n.data) {
        Some(NodeData::Folder {
            file,
            raw,
            synthetic: false,
        }) => {
            log(&format!(
                "{}: {}; keeping the last good version",
                cx.disk.shown(&file_path),
                if cx.disk.kalem_sync {
                    "does not parse"
                } else {
                    err.as_str()
                }
            ));
            let kind = FoundKind::Folder {
                file: Some(file.clone()),
                raw: raw.clone(),
            };
            (kind, true)
        }
        _ => {
            log(&format!(
                "{}: {}; using the folder name for now",
                cx.disk.shown(&file_path),
                if cx.disk.kalem_sync {
                    "does not parse"
                } else {
                    err.as_str()
                }
            ));
            (missing(), true)
        }
    }
}

fn path_key(path: &str) -> Vec<&str> {
    path.strip_suffix(".md")
        .unwrap_or(path)
        .split('/')
        .collect()
}

fn settle_ids(cx: &mut Cx, prev: Option<&DocStore>) -> Vec<String> {
    let found = &mut cx.found;
    let all: HashSet<String> = found
        .iter()
        .filter_map(|f| f.kind.id().map(str::to_string))
        .collect();
    let held: HashMap<&str, &str> = prev
        .map(|p| {
            p.nodes
                .values()
                .map(|n| (n.id.as_str(), n.path.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let idents = cx.idents;
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by_cached_key(|&i| {
        let f = &found[i];
        let held_here = f
            .kind
            .id()
            .is_some_and(|id| held.get(id) == Some(&f.path.as_str()) || seeded_at(idents, id, f));
        (!held_here, path_key(&f.path))
    });
    let mut seen = HashSet::new();
    let mut ids = vec![String::new(); found.len()];
    for i in order {
        if let Some(id) = found[i].kind.id()
            && seen.insert(id.to_string())
        {
            ids[i] = id.to_string();
            continue;
        }
        let id = cx
            .prev
            .get(found[i].path.as_str())
            .map(|n| n.id.clone())
            .filter(|id| !all.contains(id) && !seen.contains(id) && ids::is_valid(id))
            .unwrap_or_else(|| {
                if matches!(&found[i].kind, FoundKind::Folder { file: None, .. }) {
                    ids::folder_id_for_path(&found[i].path, |s| all.contains(s) || seen.contains(s))
                } else {
                    new_id(|s| all.contains(s) || seen.contains(s))
                }
            });
        seen.insert(id.clone());
        #[cfg(feature = "sync")]
        let held_now = is_held(cx.opaque, &found[i]);
        #[cfg(not(feature = "sync"))]
        let held_now = false;
        if !found[i].kept
            && !held_now
            && let Err(e) = adopt(
                cx.disk,
                &mut found[i],
                &id,
                #[cfg(feature = "sync")]
                &mut cx.adopted,
            )
        {
            log(&format!(
                "{} not adopted yet: {}",
                cx.disk.shown(&found[i].path),
                cx.disk.shown_err(&e)
            ));
            cx.incomplete = true;
        }
        ids[i] = id;
    }
    ids
}

fn seeded_at(idents: Option<&BTreeMap<String, String>>, id: &str, f: &Found) -> bool {
    let Some(seeded) = idents.and_then(|map| map.get(id)) else {
        return false;
    };
    if seeded == &f.path {
        return true;
    }
    matches!(&f.kind, FoundKind::Folder { .. }) && seeded == &format!("{}/{FOLDER_FILE}", f.path)
}

#[cfg(feature = "sync")]
fn is_held(opaque: Option<&Opaque>, f: &Found) -> bool {
    let Some(opaque) = opaque else {
        return false;
    };
    match &f.kind {
        FoundKind::Doc { bytes, .. } => super::syncapply::held(opaque, &f.path, bytes),
        FoundKind::Folder { file: Some(_), raw } => {
            super::syncapply::held(opaque, &format!("{}/{FOLDER_FILE}", f.path), raw)
        }
        FoundKind::Folder { file: None, .. } => false,
    }
}

fn adopt(
    disk: &mut Disk,
    f: &mut Found,
    id: &str,
    #[cfg(feature = "sync")] adopted: &mut Vec<AdoptedFile>,
) -> Result<()> {
    match &mut f.kind {
        FoundKind::Doc { bytes, front } => {
            #[cfg(feature = "sync")]
            let before = B3::of(bytes);
            let s = frontmatter::split_doc(bytes);
            let mut new_front = front.clone();
            new_front.id = Some(id.to_string());
            let new = if frontmatter::has_id_key(s.yaml) {
                [new_front.to_block().as_slice(), s.body].concat()
            } else {
                frontmatter::insert_id(bytes, id)
            };
            disk.write(&f.path, &new)?;
            log(&format!(
                "adopted {} as {}",
                disk.shown(&f.path),
                disk.shown_id(id)
            ));
            *front = new_front;
            *bytes = new;
            #[cfg(feature = "sync")]
            adopted.push(AdoptedFile {
                path: f.path.clone(),
                id: id.to_string(),
                before,
            });
        }
        FoundKind::Folder {
            file: Some(file),
            raw,
        } => {
            let file_path = format!("{}/{FOLDER_FILE}", f.path);
            #[cfg(feature = "sync")]
            let before = B3::of(raw);
            let mut new_file = file.clone();
            new_file.front.id = Some(id.to_string());
            let new = if frontmatter::has_id_key(raw) {
                new_file.to_bytes()
            } else {
                folder_id_prepend(raw, id)
            };
            disk.write(&file_path, &new)?;
            log(&format!(
                "adopted {} as {}",
                disk.shown(&file_path),
                disk.shown_id(id)
            ));
            *file = new_file;
            *raw = new;
            #[cfg(feature = "sync")]
            adopted.push(AdoptedFile {
                path: file_path,
                id: id.to_string(),
                before,
            });
        }
        FoundKind::Folder { file: None, .. } => {}
    }
    Ok(())
}

pub fn folder_id_prepend(raw: &[u8], id: &str) -> Vec<u8> {
    [format!("id: {id}\n").as_bytes(), raw].concat()
}

fn settle_orders(found: &mut [Found], ids: &[String]) -> (Vec<Vec<String>>, Vec<bool>) {
    let mut orders = vec![Vec::new(); found.len()];
    let mut synthetic = vec![false; found.len()];
    for i in 0..found.len() {
        let FoundKind::Folder { file, .. } = &found[i].kind else {
            continue;
        };
        let by_id: HashMap<&str, usize> = found[i]
            .children
            .iter()
            .map(|&c| (ids[c].as_str(), c))
            .collect();
        let mut used = HashSet::new();
        let mut order: Vec<String> = Vec::new();
        for id in file.iter().flat_map(|f| &f.order) {
            if by_id.contains_key(id.as_str()) && used.insert(id.as_str()) {
                order.push(id.clone());
            }
        }
        let mut rest: Vec<usize> = found[i]
            .children
            .iter()
            .copied()
            .filter(|&c| !used.contains(ids[c].as_str()))
            .collect();
        rest.sort_by_cached_key(|&c| {
            let name = found[c].path.rsplit('/').next().unwrap_or("").to_string();
            (name.to_lowercase(), name)
        });
        order.extend(rest.into_iter().map(|c| ids[c].clone()));

        if file.is_none() {
            let title = found[i].path.rsplit('/').next().unwrap_or("").to_string();
            found[i].kind = FoundKind::Folder {
                file: Some(FolderFile {
                    front: Front {
                        id: Some(ids[i].clone()),
                        title: Some(title),
                        ..Default::default()
                    },
                    order: order.clone(),
                }),
                raw: Vec::new(),
            };
            synthetic[i] = true;
        }
        orders[i] = order;
    }
    (orders, synthetic)
}

fn clean_tmp(disk: &mut Disk, dir: &str, now: SystemTime) -> Result<()> {
    for e in disk.list(dir)? {
        clean_tmp_entry(disk, dir, &e, now)?;
    }
    Ok(())
}

fn clean_tmp_entry(
    disk: &mut Disk,
    dir: &str,
    e: &crate::core::fs::Entry,
    now: SystemTime,
) -> Result<()> {
    if e.is_dir || !e.name.ends_with(TMP_SUFFIX) {
        return Ok(());
    }
    let age = e
        .modified
        .and_then(|m| now.duration_since(m).ok())
        .unwrap_or_default();
    if age > TMP_MAX_AGE {
        let path = if dir.is_empty() {
            e.name.clone()
        } else {
            format!("{dir}/{}", e.name)
        };
        match disk.remove_file(&path) {
            Ok(()) => log(&format!("removed orphan {}", disk.shown(&path))),
            Err(e) => log(&format!(
                "orphan {} not removed: {}",
                disk.shown(&path),
                disk.shown_err(&e)
            )),
        }
    }
    Ok(())
}
