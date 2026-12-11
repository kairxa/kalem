#![cfg(feature = "sync")]
#![cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "shared fixture helpers used by timing_tests under test-hooks"
    )
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kalem_sync_engine::model::IdentOf;

pub fn render_ident(got: &IdentOf) -> String {
    match got {
        IdentOf::Out => "Out".to_string(),
        IdentOf::Id(id) => format!("Id({})", id.as_str()),
        IdentOf::NoId => "NoId".to_string(),
        IdentOf::Unparseable { ident } => format!(
            "Unparseable({})",
            ident.as_ref().map(|id| id.as_str()).unwrap_or("none")
        ),
    }
}

pub fn copy_fixture(name: &str) -> (tempfile::TempDir, PathBuf) {
    copy_fixture_in(name, tempfile::tempdir().unwrap())
}

pub(super) fn copy_fixture_in(name: &str, tmp: tempfile::TempDir) -> (tempfile::TempDir, PathBuf) {
    let root = tmp.path().join(name);
    let fixtures = std::env::var_os("KALEM_SYNC_TEST_FIXTURES")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::workspace_root().join("src-tauri/tests/fixtures"));
    copy_dir(&fixtures.join(name), &root);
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

pub fn put(root: &Path, rel: &str, content: &str) {
    put_bytes(root, rel, content.as_bytes());
}

pub fn put_bytes(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub fn files_under(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(root, &p, out);
        } else {
            out.insert(
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

pub fn scene(id: &str, title: &str) -> String {
    format!("---\nid: {id}\ntitle: {title}\n---\nBody.\n")
}
