mod apply;
mod assets;
mod binder;
mod codex;
mod collections;
mod compile;
mod compile_critic;
mod compile_writers;
mod conflicts;
mod counts;
mod custom_kinds;
mod dialect;
mod diff;
mod disk_hook;
mod docs;
mod docx_parts;
mod durability;
mod family;
mod fields;
mod guide;
mod history;
mod history_store;
mod import;
mod log_capture;
mod mentions;
mod migrations;
mod names;
mod plot;
mod project;
mod reconcile;
mod report;
mod research;
mod revision;
mod roundtrip;
mod safety;
mod scale;
mod search;
mod stats;
mod storyboard;
mod storyboard_m2;
mod storyboard_pdf;
mod storyboard_prop;
mod storyboard_sketch;
mod themes;
mod timeline;
mod trash;
mod update;
mod watch;
mod webclip;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tempfile::TempDir;

use crate::core::fs::ProjectFs;
use crate::core::model::{BinderNode, BinderTree};
use crate::core::project::Project;

pub fn fixture_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub fn copy_fixture(name: &str) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join(name);
    copy_dir(&fixture_dir(name), &root);
    (tmp, root)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

pub fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(root, &p, out);
        } else {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel, std::fs::read(&p).unwrap());
        }
    }
}

pub fn changed(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| before.get(*k) != after.get(*k))
        .map(|k| match (before.contains_key(k), after.contains_key(k)) {
            (true, false) => format!("-{k}"),
            (false, true) => format!("+{k}"),
            _ => format!("~{k}"),
        })
        .collect()
}

pub fn changed_lines(a: &[u8], b: &[u8]) -> Option<Vec<(String, String)>> {
    let (a, b) = (String::from_utf8_lossy(a), String::from_utf8_lossy(b));
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
    (la.len() == lb.len()).then(|| {
        la.iter()
            .zip(&lb)
            .filter(|(x, y)| x != y)
            .map(|(x, y)| (x.to_string(), y.to_string()))
            .collect()
    })
}

pub fn open(root: &Path) -> Project {
    Project::open(root).unwrap()
}

pub fn open_with(fs: Arc<dyn ProjectFs>, root: &Path) -> Project {
    Project::open_with(fs, root).unwrap()
}

pub fn by_title<'a>(tree: &'a BinderTree, title: &str) -> &'a BinderNode {
    fn find<'a>(n: &'a BinderNode, title: &str) -> Option<&'a BinderNode> {
        if n.title == title {
            return Some(n);
        }
        n.children.iter().find_map(|c| find(c, title))
    }
    find(&tree.manuscript, title)
        .or_else(|| tree.trash.iter().find_map(|n| find(n, title)))
        .unwrap_or_else(|| panic!("no node titled {title}"))
}

pub fn by_id<'a>(tree: &'a BinderTree, id: &str) -> &'a BinderNode {
    fn find<'a>(n: &'a BinderNode, id: &str) -> Option<&'a BinderNode> {
        if n.id == id {
            return Some(n);
        }
        n.children.iter().find_map(|c| find(c, id))
    }
    find(&tree.manuscript, id)
        .or_else(|| tree.trash.iter().find_map(|n| find(n, id)))
        .unwrap_or_else(|| panic!("no node {id}"))
}

pub fn titles(n: &BinderNode) -> Vec<&str> {
    n.children.iter().map(|c| c.title.as_str()).collect()
}

pub fn outline(tree: &BinderTree) -> String {
    fn line(n: &BinderNode, depth: usize, out: &mut String) {
        out.push_str(&format!(
            "{}{} {:?} [{}] {}{}{}\n",
            "  ".repeat(depth),
            if n.children.is_empty() && matches!(n.kind, crate::core::model::NodeKind::Doc) {
                "·"
            } else {
                "▸"
            },
            n.title,
            n.id,
            n.path,
            n.status
                .as_ref()
                .map(|s| format!(" status={s}"))
                .unwrap_or_default(),
            n.trashed_from
                .as_ref()
                .map(|s| format!(" trashed_from={s}"))
                .unwrap_or_default(),
        ));
        for c in &n.children {
            line(c, depth + 1, out);
        }
    }
    let mut out = String::new();
    line(&tree.manuscript, 0, &mut out);
    out.push_str("trash:\n");
    for n in &tree.trash {
        line(n, 1, &mut out);
    }
    out
}

pub fn put(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, content).unwrap();
}

pub fn line_diff(a: &[u8], b: &[u8]) -> (Vec<String>, Vec<String>) {
    let (a, b) = (String::from_utf8_lossy(a), String::from_utf8_lossy(b));
    let (la, lb): (Vec<&str>, Vec<&str>) = (
        a.split_inclusive('\n').collect(),
        b.split_inclusive('\n').collect(),
    );
    let pre = la.iter().zip(&lb).take_while(|(x, y)| x == y).count();
    let max = la.len().min(lb.len()) - pre;
    let suf = la
        .iter()
        .rev()
        .zip(lb.iter().rev())
        .take(max)
        .take_while(|(x, y)| x == y)
        .count();
    let part = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    (
        part(&la[pre..la.len() - suf]),
        part(&lb[pre..lb.len() - suf]),
    )
}

pub fn contract() -> serde_json::Value {
    let text = std::fs::read_to_string(fixture_dir("contract/collections.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

pub fn contract_project() -> (TempDir, PathBuf, serde_json::Value) {
    use serde_json::{Value, json};
    fn yaml(v: &Value) -> String {
        crate::core::project::format::to_yaml(v)
    }
    fn node(dir: &Path, n: &Value) {
        let id = n["id"].as_str().unwrap();
        if n["folder"] == json!(true) {
            let sub = dir.join(id);
            std::fs::create_dir_all(&sub).unwrap();
            folder(&sub, n);
        } else {
            let mut front = n.as_object().unwrap().clone();
            let body = front
                .remove("body")
                .and_then(|b| b.as_str().map(String::from));
            let text = format!(
                "---\n{}---\n{}",
                yaml(&Value::Object(front)),
                body.unwrap_or_default()
            );
            std::fs::write(dir.join(format!("{id}.md")), text).unwrap();
        }
    }
    fn folder(dir: &Path, n: &Value) {
        let children = n["children"].as_array().cloned().unwrap_or_default();
        let mut file = serde_json::Map::new();
        for k in ["id", "title", "label", "default_type"] {
            if let Some(v) = n.get(k) {
                file.insert(k.into(), v.clone());
            }
        }
        let order: Vec<Value> = children.iter().map(|c| c["id"].clone()).collect();
        file.insert("order".into(), order.into());
        std::fs::write(dir.join("_folder.yaml"), yaml(&Value::Object(file))).unwrap();
        for c in &children {
            node(dir, c);
        }
    }
    let c = contract();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("collections-fixture");
    let ms = root.join("manuscript");
    std::fs::create_dir_all(&ms).unwrap();
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::write(root.join("kalem.yaml"), c["kalem_yaml"].as_str().unwrap()).unwrap();
    std::fs::write(
        root.join("collections.yaml"),
        c["collections_yaml"].as_str().unwrap(),
    )
    .unwrap();
    let mut manuscript = c["manuscript"].clone();
    manuscript["children"] = c["tree"].clone();
    folder(&ms, &manuscript);
    for t in c["trash"].as_array().unwrap() {
        node(&root.join("trash"), t);
    }
    for f in c["codex"].as_array().into_iter().flatten() {
        put(
            &root,
            f["path"].as_str().unwrap(),
            f["text"].as_str().unwrap(),
        );
    }
    (tmp, root, c)
}

pub fn kind_of(e: crate::core::Error) -> String {
    let ipc: crate::core::IpcError = e.into();
    serde_json::to_value(ipc.kind)
        .unwrap()
        .as_str()
        .unwrap()
        .to_string()
}

pub fn with_history(p: &mut Project, repos: &Path) {
    let mut cfg = crate::core::project::HistoryConfig::new(repos.to_path_buf());
    cfg.worker = false;
    cfg.env = Arc::new(|_| None);
    cfg.windows = false;
    p.set_history(cfg);
}

pub fn project_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut f = files(root);
    f.retain(|k, _| !k.starts_with(".git/"));
    f
}

#[derive(Clone)]
pub struct ManualClock(Arc<std::sync::Mutex<chrono::DateTime<chrono::FixedOffset>>>);

impl ManualClock {
    pub fn new(at: &str) -> Self {
        ManualClock(Arc::new(std::sync::Mutex::new(
            chrono::DateTime::parse_from_rfc3339(at).unwrap(),
        )))
    }
    pub fn set(&self, at: &str) {
        *self.0.lock().unwrap() = chrono::DateTime::parse_from_rfc3339(at).unwrap();
    }
    pub fn advance(&self, secs: i64) {
        let mut g = self.0.lock().unwrap();
        *g += chrono::Duration::seconds(secs);
    }
    pub fn clock(&self) -> crate::core::stats::Clock {
        let c = self.clone();
        Arc::new(move || *c.0.lock().unwrap())
    }
}

#[derive(Default)]
pub struct RecordingFs {
    pub reads: std::sync::Mutex<Vec<PathBuf>>,
    pub renamed_to: std::sync::Mutex<Vec<PathBuf>>,
}

impl RecordingFs {
    pub fn reads_under(&self, dir: &Path) -> Vec<PathBuf> {
        let r = self.reads.lock().unwrap();
        r.iter().filter(|p| p.starts_with(dir)).cloned().collect()
    }
}

impl ProjectFs for RecordingFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.lock().unwrap().push(path.to_path_buf());
        crate::core::fs::StdFs.read(path)
    }
    fn read_max(&self, path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
        self.reads.lock().unwrap().push(path.to_path_buf());
        crate::core::fs::StdFs.read_max(path, max)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        crate::core::fs::StdFs.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.renamed_to.lock().unwrap().push(to.to_path_buf());
        crate::core::fs::StdFs.rename_once(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        crate::core::fs::StdFs.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<crate::core::fs::Entry>> {
        crate::core::fs::StdFs.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<crate::core::fs::Entry>> {
        crate::core::fs::StdFs.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        crate::core::fs::StdFs.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        crate::core::fs::StdFs.remove_link(path)
    }
    fn watch(
        &self,
        root: &Path,
        on_change: crate::core::fs::WatchFn,
    ) -> std::io::Result<crate::core::fs::WatchGuard> {
        crate::core::fs::StdFs.watch(root, on_change)
    }
    fn retry_delays(&self) -> &[std::time::Duration] {
        &[std::time::Duration::ZERO; 4]
    }
}
