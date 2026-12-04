use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::book::{self, Book};
use crate::core::codex::{self, KINDS};
use crate::core::conflicts;
use crate::core::fs::{Entry, ProjectFs, TMP_SUFFIX, WatchFn, WatchGuard, is_busy};
use crate::core::model::{CodexEntry, PlotConfig, PlotlineDef, Targets};
use crate::core::project::format::{
    FOLDER_FILE, FolderFile, Front, MANUSCRIPT, PROJECT_FILE, ProjectFile, from_yaml,
    project_from_yaml,
};
use crate::core::project::{frontmatter, ids, plot};
use crate::core::{Error, Result};

pub struct ReadOnlyFs<F: ProjectFs>(pub F);

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "kalem-mcp is read-only")
}

impl<F: ProjectFs> ProjectFs for ReadOnlyFs<F> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0.read(path)
    }
    fn read_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
        self.0.read_max(path, max)
    }
    fn write_synced(&self, _: &Path, _: &[u8]) -> io::Result<()> {
        Err(refused())
    }
    fn rename_once(&self, _: &Path, _: &Path) -> io::Result<()> {
        Err(refused())
    }
    fn sync_dir(&self, _: &Path) -> io::Result<()> {
        Err(refused())
    }
    fn create_dir_all(&self, _: &Path) -> io::Result<()> {
        Err(refused())
    }
    fn append(&self, _: &Path, _: &[u8]) -> io::Result<()> {
        Err(refused())
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.0.list(dir)
    }
    fn remove_file(&self, _: &Path) -> io::Result<()> {
        Err(refused())
    }
    fn remove_dir(&self, _: &Path) -> io::Result<()> {
        Err(refused())
    }
    fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
        self.0.stat(path)
    }
    fn is_link(&self, path: &Path) -> io::Result<bool> {
        self.0.is_link(path)
    }
    fn remove_link(&self, _: &Path) -> io::Result<()> {
        Err(refused())
    }
    fn watch(&self, _: &Path, _: WatchFn) -> io::Result<WatchGuard> {
        Err(refused())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VFolder {
    pub id: Option<String>,
    pub title: String,
    pub depth: u32,
    pub synopsis: Option<String>,
    pub parent: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VScene {
    pub id: Option<String>,
    pub title: String,
    pub path: String,
    pub folder: Option<usize>,
    pub meta: Value,
    pub body: String,
    pub status: Option<String>,
    pub synopsis: Option<String>,
}

impl VScene {
    pub fn plotlines(&self) -> Vec<String> {
        self.meta["meta"]["plotlines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    }
    pub fn beat(&self) -> Option<String> {
        self.meta["meta"]["beat"].as_str().map(str::to_string)
    }
}

#[derive(Debug, Clone)]
pub struct VEntry {
    pub entry: CodexEntry,
    pub body: String,
}

pub struct View {
    pub root: PathBuf,
    pub id: String,
    pub title: String,
    pub logline: Option<String>,
    pub synopsis: Option<String>,
    pub plotlines: Vec<PlotlineDef>,
    pub plot: PlotConfig,
    pub targets: Targets,
    pub folders: Vec<VFolder>,
    pub scenes: Vec<VScene>,
    pub entries: Vec<VEntry>,
    pub known_ids: HashSet<String>,
}

fn skip(name: &str, is_dir: bool) -> bool {
    name.starts_with('.')
        || name.starts_with('~')
        || name == FOLDER_FILE
        || name.ends_with(TMP_SUFFIX)
        || conflicts::by_name(name).is_some()
        || (!is_dir && !name.ends_with(".md"))
}

fn stem(name: &str) -> &str {
    name.strip_suffix(".md").unwrap_or(name)
}

struct Child {
    name: String,
    is_dir: bool,
    id: Option<String>,
    doc: Option<(Front, Value, String)>,
    file: Option<FolderFile>,
}

struct Walk<'a> {
    fs: &'a dyn ProjectFs,
    root: &'a Path,
    folders: Vec<VFolder>,
    scenes: Vec<VScene>,
    ids: HashSet<String>,
}

fn abs(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    p.extend(rel.split('/').filter(|s| !s.is_empty()));
    p
}

fn read_settled(fs: &dyn ProjectFs, path: &Path) -> Option<Vec<u8>> {
    for _ in 0..5 {
        match fs.read(path) {
            Ok(bytes) => return Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound || is_busy(&e) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
    None
}

fn read_doc(fs: &dyn ProjectFs, path: &Path) -> Option<(Front, Value, String)> {
    let bytes = read_settled(fs, path)?;
    let (split, front) = frontmatter::parse(&bytes).ok()?;
    let body = std::str::from_utf8(split.body).ok()?.to_string();
    let meta = if split.yaml.is_empty() {
        Value::Object(Default::default())
    } else {
        from_yaml::<Value>(split.yaml).unwrap_or(Value::Object(Default::default()))
    };
    Some((front, meta, body))
}

fn valid_id(id: &Option<String>) -> Option<String> {
    id.clone().filter(|i| ids::is_valid(i))
}

impl Walk<'_> {
    fn children(&self, rel: &str, order: &[String]) -> Vec<Child> {
        let Ok(list) = self.fs.list(&abs(self.root, rel)) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for e in list {
            if skip(&e.name, e.is_dir) || (!e.is_dir && !e.is_file) {
                continue;
            }
            let child = format!("{rel}/{}", e.name);
            if e.is_dir {
                let file = self
                    .fs
                    .read(&abs(self.root, &format!("{child}/{FOLDER_FILE}")))
                    .ok()
                    .and_then(|raw| from_yaml::<FolderFile>(&raw).ok());
                let id = file.as_ref().and_then(|f| valid_id(&f.front.id));
                found.push(Child {
                    name: e.name,
                    is_dir: true,
                    id,
                    doc: None,
                    file,
                });
            } else if let Some(doc) = read_doc(self.fs, &abs(self.root, &child)) {
                let id = valid_id(&doc.0.id);
                found.push(Child {
                    name: e.name,
                    is_dir: false,
                    id,
                    doc: Some(doc),
                    file: None,
                });
            }
        }
        let pos = |id: &Option<String>| id.as_ref().and_then(|i| order.iter().position(|o| o == i));
        found.sort_by_cached_key(|c| match pos(&c.id) {
            Some(p) => (0, p, String::new(), String::new()),
            None => (1, 0, c.name.to_lowercase(), c.name.clone()),
        });
        found
    }

    fn folder(&mut self, rel: &str, order: &[String], parent: Option<usize>, depth: u32) {
        for Child {
            name,
            is_dir,
            id,
            doc,
            file,
        } in self.children(rel, order)
        {
            let child = format!("{rel}/{name}");
            if let Some(i) = &id {
                self.ids.insert(i.clone());
            }
            if is_dir {
                let file = file.unwrap_or_default();
                self.folders.push(VFolder {
                    id,
                    title: file.front.title_or(&name),
                    depth,
                    synopsis: file.front.synopsis.clone(),
                    parent,
                });
                let me = self.folders.len() - 1;
                self.folder(&child, &file.order, Some(me), depth + 1);
            } else if let Some((front, meta, body)) = doc {
                self.scenes.push(VScene {
                    title: front.title_or(stem(&name)),
                    id,
                    path: child,
                    folder: parent,
                    meta,
                    body,
                    status: front.status.clone(),
                    synopsis: front.synopsis.clone(),
                });
            }
        }
    }
}

fn trash_ids(fs: &dyn ProjectFs, root: &Path, rel: &str, out: &mut HashSet<String>) {
    let Ok(list) = fs.list(&abs(root, rel)) else {
        return;
    };
    for e in list {
        if skip(&e.name, e.is_dir) {
            continue;
        }
        let child = format!("{rel}/{}", e.name);
        if e.is_dir {
            if let Some(f) = fs
                .read(&abs(root, &format!("{child}/{FOLDER_FILE}")))
                .ok()
                .and_then(|raw| from_yaml::<FolderFile>(&raw).ok())
                && let Some(id) = valid_id(&f.front.id)
            {
                out.insert(id);
            }
            trash_ids(fs, root, &child, out);
        } else if let Some((front, _, _)) = read_doc(fs, &abs(root, &child))
            && let Some(id) = valid_id(&front.id)
        {
            out.insert(id);
        }
    }
}

fn entries(
    fs: &dyn ProjectFs,
    root: &Path,
    rel: &str,
    kind: &codex::kinds::KindRef,
    out: &mut Vec<VEntry>,
) {
    let Ok(list) = fs.list(&abs(root, rel)) else {
        return;
    };
    for e in list {
        if skip(&e.name, e.is_dir) {
            continue;
        }
        let child = format!("{rel}/{}", e.name);
        if e.is_dir {
            entries(fs, root, &child, kind, out);
            continue;
        }
        let Some((front, _, body)) = read_doc(fs, &abs(root, &child)) else {
            continue;
        };
        let Some(id) = valid_id(&front.id) else {
            continue;
        };
        let title = front.title_or(stem(&e.name));
        let mut warn = Vec::new();
        out.push(VEntry {
            entry: codex::entry(
                &id,
                kind.kind(),
                kind.custom().map(str::to_string),
                title,
                child,
                &front,
                &mut warn,
            ),
            body,
        });
    }
}

impl View {
    pub fn load(fs: &dyn ProjectFs, root: &Path) -> Result<View> {
        let raw = fs
            .read(&root.join(PROJECT_FILE))
            .map_err(|_| Error::NotAProject(root.to_path_buf()))?;
        let config: ProjectFile =
            project_from_yaml(&raw).map_err(|_| Error::NotAProject(root.to_path_buf()))?;
        let order = fs
            .read(&abs(root, &format!("{MANUSCRIPT}/{FOLDER_FILE}")))
            .ok()
            .and_then(|raw| from_yaml::<FolderFile>(&raw).ok())
            .map(|f| f.order)
            .unwrap_or_default();
        let mut walk = Walk {
            fs,
            root,
            folders: Vec::new(),
            scenes: Vec::new(),
            ids: HashSet::new(),
        };
        walk.folder(MANUSCRIPT, &order, None, 0);
        let mut known = walk.ids;
        trash_ids(fs, root, "trash", &mut known);
        let mut all = Vec::new();
        for kind in KINDS {
            let k = codex::kinds::KindRef::Builtin(kind);
            entries(fs, root, &k.folder(), &k, &mut all);
        }
        let mut custom_ids: Vec<String> = fs
            .list(&abs(root, codex::kinds::CUSTOM_DIR))
            .map(|l| {
                l.into_iter()
                    .filter(|e| e.is_dir && codex::kinds::is_custom_id(&e.name))
                    .map(|e| e.name)
                    .collect()
            })
            .unwrap_or_default();
        custom_ids.sort();
        for id in &custom_ids {
            let k = codex::kinds::KindRef::Custom(id.clone());
            entries(fs, root, &k.folder(), &k, &mut all);
        }
        let custom = codex::kinds::resolve(&config.codex_kind_defs(), &custom_ids);
        let mut list: Vec<CodexEntry> = all.iter().map(|v| v.entry.clone()).collect();
        codex::sort_entries(&mut list, &custom);
        let mut by_id: HashMap<String, VEntry> =
            all.into_iter().map(|v| (v.entry.id.clone(), v)).collect();
        let entries: Vec<VEntry> = list.iter().filter_map(|e| by_id.remove(&e.id)).collect();
        known.extend(entries.iter().map(|e| e.entry.id.clone()));
        let title = if config.title.trim().is_empty() {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            config.title.clone()
        };
        Ok(View {
            root: root.to_path_buf(),
            id: config.id.clone(),
            title,
            logline: plot::text_entry(&config, "logline"),
            synopsis: plot::text_entry(&config, "synopsis"),
            plotlines: config.plotline_defs(),
            plot: plot::plot_config(&config),
            targets: config.targets(),
            folders: walk.folders,
            scenes: walk.scenes,
            entries,
            known_ids: known,
        })
    }

    pub fn book(&self) -> Book {
        Book {
            project_id: self.id.clone(),
            title: self.title.clone(),
            logline: self.logline.clone(),
            synopsis: self.synopsis.clone(),
            scenes: self
                .scenes
                .iter()
                .filter_map(|s| {
                    Some(book::Scene {
                        id: s.id.clone()?,
                        title: s.title.clone(),
                        body: s.body.clone(),
                        synopsis: s.synopsis.clone(),
                        mentions: Vec::new(),
                    })
                })
                .collect(),
            entries: self
                .entries
                .iter()
                .map(|v| book::Entry {
                    id: v.entry.id.clone(),
                    kind: v.entry.kind,
                    custom_kind: v.entry.custom_kind.clone(),
                    title: v.entry.title.clone(),
                    aliases: v
                        .entry
                        .aliases
                        .iter()
                        .filter(|a| !a.disabled)
                        .map(|a| a.text.clone())
                        .collect(),
                    disabled: v
                        .entry
                        .aliases
                        .iter()
                        .filter(|a| a.disabled)
                        .map(|a| a.text.clone())
                        .collect(),
                    summary: v.entry.summary.clone(),
                    body: v.body.clone(),
                    fields: book::fields_of(&v.entry.meta),
                    link: v.entry.link,
                })
                .collect(),
            folders: Vec::new(),
            known_ids: self.known_ids.clone(),
            complete: false,
        }
    }
}

pub fn read_only_std() -> Arc<dyn ProjectFs> {
    Arc::new(ReadOnlyFs(crate::core::fs::StdFs))
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::core::fs::StdFs;

    struct FlakyRead {
        file: String,
        failures: AtomicUsize,
        busy: bool,
    }

    impl ProjectFs for FlakyRead {
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            if path.ends_with(&self.file)
                && self
                    .failures
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok()
            {
                return Err(if self.busy {
                    io::Error::new(io::ErrorKind::ResourceBusy, "held (os error 32)")
                } else {
                    io::Error::new(io::ErrorKind::NotFound, "briefly gone mid-rename")
                });
            }
            StdFs.read(path)
        }
        fn write_synced(&self, _: &Path, _: &[u8]) -> io::Result<()> {
            unreachable!()
        }
        fn rename_once(&self, _: &Path, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn sync_dir(&self, _: &Path) -> io::Result<()> {
            Ok(())
        }
        fn create_dir_all(&self, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn append(&self, _: &Path, _: &[u8]) -> io::Result<()> {
            unreachable!()
        }
        fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
            StdFs.list(dir)
        }
        fn remove_file(&self, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn remove_dir(&self, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
            StdFs.stat(path)
        }
        fn is_link(&self, path: &Path) -> io::Result<bool> {
            StdFs.is_link(path)
        }
        fn remove_link(&self, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn watch(&self, _: &Path, _: WatchFn) -> io::Result<WatchGuard> {
            unreachable!()
        }
    }

    fn project() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let put = |rel: &str, text: &str| {
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        put("kalem.yaml", "format: 1\nid: p0000001\ntitle: T\n");
        put(
            "manuscript/_folder.yaml",
            "id: m0000001\ntitle: Manuscript\n",
        );
        put(
            "manuscript/rooftop.md",
            "---\nid: r8w1n0te\ntitle: The Rooftop\nlabel: scene\nstatus: todo\n---\nWords.\n",
        );
        tmp
    }

    fn scene_ids(fs: &dyn ProjectFs, root: &Path) -> Vec<String> {
        View::load(fs, root)
            .unwrap()
            .scenes
            .iter()
            .filter_map(|s| s.id.clone())
            .collect()
    }

    #[test]
    fn transient_read_failures_do_not_drop_the_scene() {
        let tmp = project();
        for busy in [false, true] {
            let fs = FlakyRead {
                file: "rooftop.md".into(),
                failures: AtomicUsize::new(2),
                busy,
            };
            assert_eq!(scene_ids(&fs, tmp.path()), ["r8w1n0te"], "busy={busy}");
        }
    }

    #[test]
    fn a_still_missing_file_is_skipped() {
        let tmp = project();
        let fs = FlakyRead {
            file: "rooftop.md".into(),
            failures: AtomicUsize::new(100),
            busy: false,
        };
        assert!(scene_ids(&fs, tmp.path()).is_empty());
    }
}
