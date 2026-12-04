use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use super::history::{Slot, git_err};
use super::naming::unique_name;
use super::trash::KEPT_DIR;
use super::{Inner, Project, Shared, frontmatter, ids};
use crate::core::fs::{Entry, TMP_SUFFIX, io_err};
use crate::core::git::MAX_FILE;
use crate::core::model::{
    CheckpointReason, ClipFailure, ResearchAdded, ResearchCreated, ResearchItem, ResearchKind,
    ResearchListing, ResearchRefusal, ResearchRemoved, ResearchSkip, VersionKind, WebClipResult,
};
use crate::core::research::clip::{self, Clipped};
use crate::core::research::net::{Fail, Fetch, parse_url};
use crate::core::research::{
    Checked, MAX_ADD, MAX_IMPORT, MAX_ITEMS, RESEARCH_DIR, check, clip_body, file_stem, fold,
    front_block, is_research_path, kept_ext, kind_of, natural, one_line, stem_of, valid_path,
};
use crate::core::stats::iso;
use crate::core::store::{Node, NodeData, hash};
use crate::core::{Error, Result, log};

pub(super) fn is_research_node(node: &Node) -> bool {
    !node.in_trash && is_research_path(&node.path)
}

pub(super) type HashCache = HashMap<String, (u64, Option<SystemTime>, String)>;

type Candidate = std::result::Result<(String, Vec<u8>, Checked), ResearchSkip>;

fn skip(name: &str, reason: ResearchRefusal) -> Candidate {
    Err(ResearchSkip {
        name: name.to_string(),
        reason,
    })
}

fn failed(f: Fail) -> WebClipResult {
    WebClipResult::Failed {
        reason: f.reason,
        detail: f.detail,
    }
}

impl Inner {
    fn research_files(&self) -> Result<Vec<(String, Entry)>> {
        let mut out = Vec::new();
        if !self.disk.stat(RESEARCH_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(out);
        }
        let mut dirs = vec![RESEARCH_DIR.to_string()];
        while let Some(dir) = dirs.pop() {
            let entries = match self.disk.list(&dir) {
                Ok(e) => e,
                Err(e) if dir != RESEARCH_DIR => {
                    log(&format!(
                        "{} not listed: {}",
                        self.disk.shown(&dir),
                        self.disk.shown_err(&e)
                    ));
                    continue;
                }
                Err(e) => return Err(e),
            };
            for e in entries {
                if e.name.starts_with('.') || e.name.ends_with(TMP_SUFFIX) {
                    continue;
                }
                let path = format!("{dir}/{}", e.name);
                if e.is_dir {
                    dirs.push(path);
                } else if e.is_file {
                    out.push((path, e));
                }
            }
        }
        Ok(out)
    }

    pub(super) fn research_list(&self) -> Result<ResearchListing> {
        let notes: HashMap<&str, &Node> = self
            .store
            .nodes
            .values()
            .filter(|n| is_research_node(n) && matches!(n.data, NodeData::Doc(_)))
            .map(|n| (n.path.as_str(), n))
            .collect();
        let mut keyed: Vec<(Vec<char>, ResearchItem)> = self
            .research_files()?
            .into_iter()
            .map(|(path, e)| {
                let item = research_item(&path, &e, notes.get(path.as_str()).copied());
                (fold(&item.title), item)
            })
            .collect();
        keyed.sort_by(|(ka, a), (kb, b)| natural(ka, kb).then_with(|| a.path.cmp(&b.path)));
        keyed.truncate(MAX_ITEMS);
        Ok(ResearchListing {
            items: keyed.into_iter().map(|(_, i)| i).collect(),
        })
    }

    fn research_find(&mut self, bytes: &[u8]) -> Result<Option<String>> {
        let want = hash(bytes);
        for (path, e) in self.research_files()? {
            if e.size != bytes.len() as u64 {
                continue;
            }
            let cached = self
                .research_hashes
                .get(&path)
                .filter(|(size, mtime, _)| *size == e.size && *mtime == e.modified)
                .map(|(.., h)| h.clone());
            let h = match cached {
                Some(h) => h,
                None => {
                    let Ok(b) = self.disk.read(&path) else {
                        continue;
                    };
                    let h = hash(&b);
                    self.research_hashes
                        .insert(path.clone(), (e.size, e.modified, h.clone()));
                    h
                }
            };
            if h == want {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    fn research_write_new(&mut self, stem: &str, ext: &str, content: &[u8]) -> Result<String> {
        if self.disk.stat(RESEARCH_DIR)?.is_none() {
            self.disk.mkdir(RESEARCH_DIR)?;
        }
        let name = unique_name(stem, &format!(".{ext}"), &self.disk.names(RESEARCH_DIR)?);
        let path = format!("{RESEARCH_DIR}/{name}");
        self.disk.write(&path, content)?;
        Ok(path)
    }

    fn fresh_id(&self) -> String {
        ids::new_id(|s| self.store.nodes.contains_key(s))
    }

    fn note_bytes(&self, text: &str, title: &str) -> Vec<u8> {
        match frontmatter::parse(text.as_bytes()) {
            Ok((s, front)) if s.has_frontmatter => match &front.id {
                Some(id) if ids::is_valid(id) && !self.store.nodes.contains_key(id) => {
                    text.as_bytes().to_vec()
                }
                _ if frontmatter::has_id_key(s.yaml) => {
                    let mut f = front.clone();
                    f.id = Some(self.fresh_id());
                    [f.to_block().as_slice(), s.body].concat()
                }
                _ => frontmatter::insert_id(text.as_bytes(), &self.fresh_id()),
            },
            _ => {
                let id = self.fresh_id();
                let block = front_block(&[("id", Some(&id)), ("title", Some(title))]);
                [block.as_bytes(), text.as_bytes()].concat()
            }
        }
    }

    fn research_put(
        &mut self,
        source_name: &str,
        bytes: &[u8],
        checked: Checked,
    ) -> Result<String> {
        if let Some(p) = self.research_find(bytes)? {
            return Ok(p);
        }
        let source_stem = stem_of(source_name);
        let stem = file_stem(source_stem);
        let ext = kept_ext(source_name);
        let content = match checked {
            Checked::File { .. } => bytes.to_vec(),
            Checked::Note { text } => {
                let title = match one_line(source_stem, 200) {
                    t if t.is_empty() => stem.clone(),
                    t => t,
                };
                self.note_bytes(&text, &title)
            }
        };
        self.research_write_new(&stem, &ext, &content)
    }

    fn research_item_at(&self, listing: &ResearchListing, path: &str) -> Result<ResearchItem> {
        listing
            .items
            .iter()
            .find(|i| i.path == path)
            .cloned()
            .ok_or_else(|| Error::NotFound(path.to_string()))
    }
}

fn research_item(path: &str, e: &Entry, note: Option<&Node>) -> ResearchItem {
    let name = path.rsplit('/').next().unwrap_or(path);
    let kind = kind_of(name);
    let stem = stem_of(name).to_string();
    let (title, id, source, fetched) = match (kind, note) {
        (ResearchKind::Note, Some(n)) => {
            let text = |k: &str| {
                n.front()
                    .extra
                    .get(k)
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            let title = n
                .front()
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(stem);
            (title, Some(n.id.clone()), text("source"), text("fetched"))
        }
        _ => (stem, None, None, None),
    };
    ResearchItem {
        path: path.to_string(),
        kind,
        title,
        id,
        bytes: u32::try_from(e.size).unwrap_or(u32::MAX),
        large: e.size > MAX_FILE,
        source,
        fetched,
    }
}

impl Shared {
    pub fn research_list(&self) -> Result<ResearchListing> {
        self.inner().research_list()
    }

    pub fn research_import(&self, paths: &[String]) -> Result<ResearchAdded> {
        if paths.len() > MAX_IMPORT {
            return Err(Error::Invalid(format!(
                "at most {MAX_IMPORT} files at once, not {}",
                paths.len()
            )));
        }
        let fs = self.inner().disk.fs.clone();
        let mut out = Vec::new();
        for p in paths {
            let path = Path::new(p);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.clone());
            let c = match fs.stat(path) {
                Ok(None) => skip(&name, ResearchRefusal::NotFound),
                Ok(Some(e)) if e.is_dir => skip(&name, ResearchRefusal::Folder),
                Ok(Some(e)) if e.size == 0 => skip(&name, ResearchRefusal::Empty),
                Ok(Some(e)) if e.size > MAX_ADD => skip(&name, ResearchRefusal::TooLarge),
                Ok(Some(_)) => match fs.read_max(path, MAX_ADD) {
                    Ok(bytes) => match check(&name, &bytes) {
                        Ok(c) => Ok((name, bytes, c)),
                        Err(r) => skip(&name, r),
                    },
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        skip(&name, ResearchRefusal::NotFound)
                    }
                    Err(e) => {
                        log(&format!("{} not read: {}", p, io_err(path, e)));
                        skip(&name, ResearchRefusal::Unreadable)
                    }
                },
                Err(e) => {
                    log(&format!("{} not read: {}", p, io_err(path, e)));
                    skip(&name, ResearchRefusal::Unreadable)
                }
            };
            out.push(c);
        }
        self.research_store(out)
    }

    pub fn research_add(&self, name: &str, bytes: &[u8]) -> Result<ResearchAdded> {
        self.research_add_in(None, name, bytes)
    }

    pub fn research_add_in(
        &self,
        instance: Option<&str>,
        name: &str,
        bytes: &[u8],
    ) -> Result<ResearchAdded> {
        let name = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
        let c = match check(name, bytes) {
            Ok(c) => Ok((name.to_string(), bytes.to_vec(), c)),
            Err(r) => skip(name, r),
        };
        self.research_store_in(instance, vec![c])
    }

    fn research_store(&self, candidates: Vec<Candidate>) -> Result<ResearchAdded> {
        self.research_store_in(None, candidates)
    }

    fn research_store_in(
        &self,
        instance: Option<&str>,
        candidates: Vec<Candidate>,
    ) -> Result<ResearchAdded> {
        let mut g = self.inner();
        if instance.is_some_and(|id| g.open.instance != id) {
            return Err(Error::NoProject);
        }
        let mut paths = Vec::new();
        let mut skipped = Vec::new();
        for c in candidates {
            match c {
                Ok((name, bytes, checked)) => paths.push(g.research_put(&name, &bytes, checked)?),
                Err(s) => skipped.push(s),
            }
        }
        if !paths.is_empty() {
            g.rescan();
        }
        let listing = g.research_list()?;
        let added = paths
            .iter()
            .filter_map(|p| listing.items.iter().find(|i| i.path == *p).cloned())
            .collect();
        Ok(ResearchAdded {
            added,
            skipped,
            listing,
        })
    }

    pub fn research_note_create(&self, title: &str) -> Result<ResearchCreated> {
        let title = one_line(title, 200);
        if title.is_empty() {
            return Err(Error::Invalid("the title is empty".into()));
        }
        let mut g = self.inner();
        let id = g.fresh_id();
        let block = front_block(&[("id", Some(&id)), ("title", Some(&title))]);
        g.research_write_new(&file_stem(&title), "md", block.as_bytes())?;
        g.rescan();
        Ok(ResearchCreated {
            id,
            listing: g.research_list()?,
        })
    }

    pub fn research_locate(&self, path: &str) -> Result<PathBuf> {
        if !valid_path(path) {
            return Err(Error::Invalid(format!("{path} is not a research file")));
        }
        let g = self.inner();
        if !g.research_list()?.items.iter().any(|i| i.path == path) {
            return Err(Error::NotFound(path.to_string()));
        }
        let root = g.disk.root.clone();
        drop(g);
        let file = path.split('/').fold(root.clone(), |p, s| p.join(s));
        let real = std::fs::canonicalize(&file).map_err(|e| io_err(&file, e))?;
        let dir = root.join(RESEARCH_DIR);
        let base = std::fs::canonicalize(&dir).map_err(|e| io_err(&dir, e))?;
        if !real.starts_with(&base) || !real.is_file() {
            return Err(Error::Invalid(format!(
                "{path} is not a file in the research folder"
            )));
        }
        let asked = path.rsplit('/').next().unwrap_or(path);
        let found = real
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if found != asked {
            return Err(Error::Invalid(format!(
                "{path} is not the file on disk ({found})"
            )));
        }
        Ok(file)
    }

    pub fn research_remove(&self, path: &str) -> Result<ResearchRemoved> {
        if !valid_path(path) {
            return Err(Error::Invalid(format!("{path} is not a research file")));
        }
        let mut slot = self.store();
        let listed = |g: &Inner| -> Result<bool> {
            Ok(g.research_list()?.items.iter().any(|i| i.path == path))
        };
        if !listed(&self.inner())? {
            return Err(Error::NotFound(path.to_string()));
        }
        let checkpoint = match &*slot {
            Slot::Off(_) => None,
            Slot::On(_) => {
                self.inner().flush_past_rows();
                self.commit_locked(
                    &mut slot,
                    VersionKind::Checkpoint,
                    Some(CheckpointReason::BeforeResearchRemove),
                    None,
                    true,
                )?
            }
        };
        let held = match &*slot {
            Slot::On(store) if checkpoint.is_some() => {
                let head = store.head().expect("the checkpoint was just made");
                let tree = store.tree_of(head).map_err(git_err)?;
                let files = store.files_at(tree).map_err(git_err)?;
                files.iter().any(|(p, _)| p == path)
            }
            _ => true,
        };
        let mut g = self.inner();
        let mut kept = Vec::new();
        if g.disk.stat(path)?.is_some() {
            if held {
                g.disk.remove_file(path)?;
            } else {
                let to = format!(
                    "{KEPT_DIR}/{}/{path}",
                    self.now().format("%Y-%m-%d %H.%M.%S")
                );
                let (dir, name) = to.rsplit_once('/').expect("a path with folders");
                g.disk.mkdir(dir)?;
                let to = format!(
                    "{dir}/{}",
                    unique_name(stem_of(name), ext_with_dot(name), &g.disk.names(dir)?)
                );
                g.disk.rename(path, &to)?;
                log(&format!(
                    "{} isn't in History: kept as {}",
                    g.disk.shown(path),
                    g.disk.shown(&to)
                ));
                kept.push(to);
            }
        }
        g.research_hashes.remove(path);
        g.rescan();
        Ok(ResearchRemoved {
            checkpoint,
            kept,
            listing: g.research_list()?,
        })
    }

    pub fn web_clip(
        &self,
        fetch: &Arc<dyn Fetch>,
        url: &str,
        images: bool,
        cancel: &Arc<AtomicBool>,
    ) -> Result<WebClipResult> {
        let url = match parse_url(url) {
            Ok(u) => u,
            Err(f) => return Ok(failed(f)),
        };
        let clipped = match clip::clip(fetch, &url, images, cancel) {
            Ok(c) => c,
            Err(f) => return Ok(failed(f)),
        };
        if cancel.load(Ordering::SeqCst) {
            return Ok(failed(Fail::new(ClipFailure::Cancelled)));
        }
        match clipped {
            Clipped::File {
                stem, ext, bytes, ..
            } => {
                let mut g = self.inner();
                let path = match g.research_find(&bytes)? {
                    Some(p) => p,
                    None => g.research_write_new(&file_stem(&stem), ext, &bytes)?,
                };
                g.rescan();
                let listing = g.research_list()?;
                Ok(WebClipResult::Saved {
                    item: g.research_item_at(&listing, &path)?,
                    listing,
                    images: 0,
                    images_skipped: 0,
                })
            }
            Clipped::Text { url, title, text } => self.save_clip(
                &title,
                Some(url.as_str()),
                None,
                None,
                &clip_body(&text),
                0,
                0,
            ),
            Clipped::Note {
                url,
                article,
                pictures,
            } => {
                let (mut saved, mut skipped) = (0, 0);
                let mut to = Vec::new();
                let note_dir_doc = format!("{RESEARCH_DIR}/note.md");
                for p in pictures {
                    let Some(bytes) = p.bytes else {
                        skipped += 1;
                        continue;
                    };
                    match self.asset_add(&p.name, &bytes) {
                        Ok(a) => {
                            saved += 1;
                            let rel = crate::core::assets::relative(&note_dir_doc, &a.asset.path);
                            to.push((p.dest, rel));
                        }
                        Err(e) => {
                            log(&format!("a web clip picture wasn't saved: {e}"));
                            skipped += 1;
                        }
                    }
                }
                let body = clip_body(&clip::rewrite_pictures(&article.markdown, &to));
                self.save_clip(
                    &article.title,
                    Some(url.as_str()),
                    article.byline.as_deref(),
                    article.site.as_deref(),
                    &body,
                    saved,
                    skipped,
                )
            }
        }
    }

    pub fn web_clip_text(&self, url: &str, title: &str, text: &str) -> Result<WebClipResult> {
        if text.trim().is_empty() {
            return Err(Error::Invalid("the text is empty".into()));
        }
        let url = match url.trim() {
            "" => None,
            u => match parse_url(u) {
                Ok(u) => Some(u),
                Err(f) => return Ok(failed(f)),
            },
        };
        let title = match one_line(title, clip::MAX_TITLE) {
            t if !t.is_empty() => t,
            _ => url
                .as_ref()
                .map(clip::host)
                .filter(|h| !h.is_empty())
                .unwrap_or_else(|| "Web clip".into()),
        };
        self.save_clip(
            &title,
            url.as_ref().map(|u| u.as_str()),
            None,
            None,
            &clip_body(text),
            0,
            0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn save_clip(
        &self,
        title: &str,
        source: Option<&str>,
        byline: Option<&str>,
        site: Option<&str>,
        body: &str,
        images: u32,
        images_skipped: u32,
    ) -> Result<WebClipResult> {
        let fetched = iso(self.now());
        let mut g = self.inner();
        let id = g.fresh_id();
        let block = front_block(&[
            ("id", Some(&id)),
            ("title", Some(title)),
            ("source", source),
            ("fetched", Some(&fetched)),
            ("byline", byline),
            ("site", site),
        ]);
        let path = g.research_write_new(
            &file_stem(title),
            "md",
            [block.as_bytes(), body.as_bytes()].concat().as_slice(),
        )?;
        g.rescan();
        let listing = g.research_list()?;
        Ok(WebClipResult::Saved {
            item: g.research_item_at(&listing, &path)?,
            listing,
            images,
            images_skipped,
        })
    }
}

fn ext_with_dot(name: &str) -> &str {
    let stem = stem_of(name);
    &name[stem.len()..]
}

pub(super) fn research_changes(root: &Path, paths: &[&std::path::PathBuf]) -> bool {
    let dir = root.join(RESEARCH_DIR);
    paths
        .iter()
        .any(|p| starts_with_folded(p, &dir, cfg!(windows)))
}

pub(crate) fn starts_with_folded(p: &Path, dir: &Path, fold: bool) -> bool {
    if !fold {
        return p.starts_with(dir);
    }
    let mut p = p.components();
    dir.components().all(|d| {
        p.next().is_some_and(|c| {
            c.as_os_str().to_string_lossy().to_lowercase()
                == d.as_os_str().to_string_lossy().to_lowercase()
        })
    })
}

impl Project {
    pub fn research_list(&self) -> Result<ResearchListing> {
        self.shared.research_list()
    }

    pub fn research_import(&mut self, paths: &[String]) -> Result<ResearchAdded> {
        self.shared.research_import(paths)
    }

    pub fn research_add(&mut self, name: &str, bytes: &[u8]) -> Result<ResearchAdded> {
        self.shared.research_add(name, bytes)
    }

    pub fn research_note_create(&mut self, title: &str) -> Result<ResearchCreated> {
        self.shared.research_note_create(title)
    }

    pub fn research_remove(&mut self, path: &str) -> Result<ResearchRemoved> {
        self.shared.research_remove(path)
    }

    pub fn research_locate(&self, path: &str) -> Result<PathBuf> {
        self.shared.research_locate(path)
    }

    pub fn web_clip(
        &mut self,
        fetch: &Arc<dyn Fetch>,
        url: &str,
        images: bool,
        cancel: &Arc<AtomicBool>,
    ) -> Result<WebClipResult> {
        self.shared.web_clip(fetch, url, images, cancel)
    }

    pub fn web_clip_text(&mut self, url: &str, title: &str, text: &str) -> Result<WebClipResult> {
        self.shared.web_clip_text(url, title, text)
    }
}
