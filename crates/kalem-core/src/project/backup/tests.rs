use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::validate::read_bounded_project_title;
use super::{STAGING_DIR_NAME, import_project_zip, sweep_stale_staging, validate_backup_zip};
use crate::Error;
use crate::fs::{Entry, ProjectFs, StdFs};
use crate::project::Project;
use crate::project::format::{self, PROJECT_FILE};
use crate::project::ids;

pub(super) fn build_zip_bytes(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        for (name, data, method) in entries {
            let opts = SimpleFileOptions::default().compression_method(*method);
            if name.ends_with('/') {
                zw.add_directory(*name, opts).unwrap();
            } else {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(data).unwrap();
            }
        }
        zw.finish().unwrap();
    }
    cursor.into_inner()
}

pub(super) fn minimal_valid_kalem_yaml(id: &str, title: &str) -> String {
    format!("format: 1\nid: {id}\ntitle: {title}\nlang: en\n")
}

fn create_rich_project(root: &Path) -> Project {
    let mut proj = Project::create(root, "Lantern Book").unwrap();
    proj.set_device("dev1");
    let tree = proj.binder_tree().unwrap();
    let ms = tree.manuscript.id.clone();
    let created = proj
        .node_create(&ms, crate::model::NodeKind::Doc, "Opening", None, None)
        .unwrap();
    let doc_id = created.id.clone();
    let read = proj.doc_read(&doc_id).unwrap();
    proj.doc_write(&doc_id, "Once upon a lantern harbour.", &read.hash)
        .unwrap();
    let draft_folder = proj
        .node_create(&ms, crate::model::NodeKind::Folder, "Draft.tmp", None, None)
        .unwrap();
    let nested_scene = proj
        .node_create(
            &draft_folder.id,
            crate::model::NodeKind::Doc,
            "The Conflicted Copy",
            None,
            None,
        )
        .unwrap();
    let nested_read = proj.doc_read(&nested_scene.id).unwrap();
    proj.doc_write(
        &nested_scene.id,
        "Never drop writer scenes.",
        &nested_read.hash,
    )
    .unwrap();
    proj.flush().unwrap();

    fs::write(
        root.join("collections.yaml"),
        format!("- id: col1\n  name: Drafts\n  kind: manual\n  items:\n    - {doc_id}\n"),
    )
    .unwrap();
    fs::write(
        root.join("timeline.yaml"),
        "events:\n  - id: ev1\n    title: Harbour\n    when: '2026-01-01'\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("codex/boards")).unwrap();
    fs::write(
        root.join("codex/boards/map.canvas"),
        "{\"nodes\":[],\"edges\":[]}",
    )
    .unwrap();
    fs::create_dir_all(root.join("codex/custom/emptykind")).unwrap();
    fs::create_dir_all(root.join("templates")).unwrap();
    fs::write(root.join("templates/scene.md"), "Template body\n").unwrap();
    fs::write(root.join("templates/.gitattributes"), "* text=auto\n").unwrap();
    fs::create_dir_all(root.join("_assets/roughs")).unwrap();
    fs::write(
        root.join("_assets/roughs/panel1.png"),
        b"\x89PNG\r\n\x1a\nfake",
    )
    .unwrap();
    fs::create_dir_all(root.join("research")).unwrap();
    fs::write(
        root.join("research/note.md"),
        "---\nid: rnote001\ntitle: Note\n---\nResearch text\n",
    )
    .unwrap();
    fs::write(
        root.join("research/UPPER.MARKDOWN"),
        "---\nid: rnote002\ntitle: Upper\n---\nMore notes\n",
    )
    .unwrap();
    fs::write(root.join("research/.env"), "API_KEY=secret\n").unwrap();
    fs::create_dir_all(root.join("research/.kalem/local")).unwrap();
    fs::write(
        root.join("research/.kalem/local/secret.json"),
        "nested-secret",
    )
    .unwrap();
    let inner_docx = build_zip_bytes(&[(
        "word/document.xml",
        b"<w:document/>",
        CompressionMethod::Stored,
    )]);
    assert!(
        inner_docx
            .windows(4)
            .any(|w| w == 0x0605_4b50u32.to_le_bytes())
    );
    fs::write(root.join("research/ref.docx"), &inner_docx).unwrap();
    fs::create_dir_all(root.join(".kalem/revisions/r1")).unwrap();
    fs::write(root.join(".kalem/revisions/r1/snap.txt"), "rev").unwrap();
    fs::write(root.join(".kalem/names-shortlist.yaml"), "names: []\n").unwrap();
    fs::write(root.join(".kalem/import-report.md"), "# Report\n").unwrap();
    fs::create_dir_all(root.join(".kalem/local")).unwrap();
    fs::write(root.join(".kalem/local/secret.json"), "secret").unwrap();
    fs::create_dir_all(root.join(".git/hooks")).unwrap();
    fs::write(root.join(".git/hooks/pre-commit"), "#!/bin/sh\n").unwrap();

    let yaml_path = root.join(PROJECT_FILE);
    let mut raw = fs::read_to_string(&yaml_path).unwrap();
    raw.push_str("publish:\n  slug: my-book\n  token_id: tok123\n");
    fs::write(&yaml_path, raw).unwrap();
    proj
}

#[test]
fn round_trip_preserves_writer_data_strips_publish_and_disallowed_and_mints_id() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("src_book");
    let proj = create_rich_project(&src);
    let old_cfg = format::project_from_yaml(&fs::read(src.join(PROJECT_FILE)).unwrap()).unwrap();
    let snap = proj.snapshot().unwrap();
    let out_zip = tmp.path().join("backup.zip");

    proj.shared()
        .export_backup_snapshot(&snap.open.as_ref().unwrap().instance, &out_zip)
        .unwrap();
    proj.close().unwrap();

    validate_backup_zip(&out_zip).unwrap();

    let zip_check_arch = zip::ZipArchive::new(File::open(&out_zip).unwrap()).unwrap();
    let zip_names: Vec<String> = zip_check_arch.file_names().map(str::to_owned).collect();
    assert!(!zip_names.iter().any(|n| n.contains(".env")));
    assert!(!zip_names.iter().any(|n| n.contains("research/.kalem")));
    assert!(
        !zip_names
            .iter()
            .any(|n| n.contains("templates/.gitattributes"))
    );
    assert!(
        zip_names
            .iter()
            .any(|n| n.starts_with("codex/custom/emptykind/"))
    );

    let staging = tmp.path().join(STAGING_DIR_NAME);
    let projects = tmp.path().join("projects");
    let restored = import_project_zip(&out_zip, &staging, &projects, |_| Ok(false)).unwrap();

    assert!(restored.join("collections.yaml").is_file());
    assert!(restored.join("timeline.yaml").is_file());
    assert!(restored.join("codex/boards/map.canvas").is_file());
    assert!(restored.join("codex/custom/emptykind").is_dir());
    assert!(restored.join("templates/scene.md").is_file());
    assert!(restored.join("_assets/roughs/panel1.png").is_file());
    assert!(restored.join("research/note.md").is_file());
    assert!(restored.join("research/UPPER.MARKDOWN").is_file());
    assert!(restored.join("research/ref.docx").is_file());
    assert!(restored.join(".kalem/revisions/r1/snap.txt").is_file());
    assert!(restored.join(".kalem/names-shortlist.yaml").is_file());
    assert!(restored.join(".kalem/import-report.md").is_file());
    assert!(restored.join(".gitignore").is_file());
    assert!(restored.join(".gitattributes").is_file());

    assert!(!restored.join(".git").exists());
    assert!(!restored.join(".kalem/local").exists());
    assert!(!restored.join(".kalem/conflicts").exists());
    assert!(!restored.join("research/.env").exists());
    assert!(!restored.join("research/.kalem").exists());
    assert!(!restored.join("templates/.gitattributes").exists());

    let new_cfg =
        format::project_from_yaml(&fs::read(restored.join(PROJECT_FILE)).unwrap()).unwrap();
    assert_ne!(new_cfg.id, old_cfg.id);
    assert!(ids::is_id(&new_cfg.id));
    assert!(!new_cfg.extra.contains_key("publish"));
    assert_eq!(
        read_bounded_project_title(&restored).as_deref(),
        Some("Lantern Book")
    );

    let opened = Project::open(&restored).unwrap();
    assert!(opened.view_complete());
    let cols = opened.collections_list().unwrap();
    assert_eq!(cols.len(), 1);
    assert_eq!(cols[0].name, "Drafts");
    assert_eq!(cols[0].items.len(), 1);
    let tl = opened.timeline_snapshot().unwrap();
    assert_eq!(tl.counts.events, 1);
    assert!(tl.items.iter().any(|it| it.title == "Harbour"));
    let restored_tree = opened.binder_tree().unwrap();
    let has_tmp_folder = restored_tree.manuscript.children.iter().any(|c| {
        c.title == "Draft.tmp" && c.children.iter().any(|s| s.title == "The Conflicted Copy")
    });
    assert!(has_tmp_folder);
    opened.close().unwrap();
}

#[test]
fn export_rejects_live_conflict_arriving_before_snapshot() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("conflict_book");
    let mut proj = Project::create(&root, "Conflict Book").unwrap();
    proj.set_device("dev1");
    let snap = proj.snapshot().unwrap();
    let inst = snap.open.as_ref().unwrap().instance.clone();

    fs::create_dir_all(root.join(".kalem/conflicts")).unwrap();
    fs::write(root.join(".kalem/conflicts/c1.md"), "alternate writing").unwrap();

    let res = proj
        .shared()
        .export_backup_snapshot(&inst, &tmp.path().join("conflict.zip"));
    assert!(matches!(res, Err(Error::Conflict(_))));
    proj.close().unwrap();
}

#[test]
fn export_rejects_wrong_instance_and_closed_project() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("book");
    let proj = Project::create(&src, "Instance Book").unwrap();
    let snap = proj.snapshot().unwrap();
    let shared = proj.shared();

    let wrong = shared.export_backup_snapshot("wrong-instance", &tmp.path().join("a.zip"));
    assert!(matches!(wrong, Err(Error::Invalid(_))));

    proj.close().unwrap();
    let closed = shared.export_backup_snapshot(
        &snap.open.as_ref().unwrap().instance,
        &tmp.path().join("b.zip"),
    );
    assert!(matches!(closed, Err(Error::NoProject)));
}

struct FailStatProjectFileFs {
    inner: StdFs,
    fail_after: std::sync::atomic::AtomicUsize,
}

impl ProjectFs for FailStatProjectFileFs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.inner.read(path)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        self.inner.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.inner.rename_once(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        self.inner.sync_dir(dir)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        self.inner.create_dir_all(path)
    }
    fn append(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        self.inner.append(path, data)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        self.inner.list(dir)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        self.inner.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        self.inner.remove_dir(path)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Option<Entry>> {
        if path.file_name().is_some_and(|n| n == PROJECT_FILE) {
            let left = self.fail_after.load(std::sync::atomic::Ordering::SeqCst);
            if left == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "stat blocked",
                ));
            }
            self.fail_after
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
        self.inner.stat(path)
    }
    fn is_link(&self, path: &Path) -> std::io::Result<bool> {
        self.inner.is_link(path)
    }
    fn remove_link(&self, path: &Path) -> std::io::Result<()> {
        self.inner.remove_link(path)
    }
    fn watch(
        &self,
        root: &Path,
        on_change: crate::fs::WatchFn,
    ) -> std::io::Result<crate::fs::WatchGuard> {
        self.inner.watch(root, on_change)
    }
    fn retry_delays(&self) -> &[Duration] {
        const DELAYS: [Duration; 1] = [Duration::from_millis(1)];
        &DELAYS
    }
}

#[test]
fn strict_stats_flush_fails_and_requeues_on_missing_device_or_stat_error() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("stats_book");
    let mut proj = Project::create(&root, "Stats Book").unwrap();
    let tree = proj.binder_tree().unwrap();
    let doc = proj
        .node_create(
            &tree.manuscript.id,
            crate::model::NodeKind::Doc,
            "S1",
            None,
            None,
        )
        .unwrap();
    let read = proj.doc_read(&doc.id).unwrap();
    proj.doc_write(&doc.id, "hello world", &read.hash).unwrap();
    let snap = proj.snapshot().unwrap();
    let inst = snap.open.as_ref().unwrap().instance.clone();

    let no_dev = proj
        .shared()
        .export_backup_snapshot(&inst, &tmp.path().join("no_dev.zip"));
    assert!(matches!(no_dev, Err(Error::Io { .. })));

    proj.set_device("dev1");
    let ok = proj
        .shared()
        .export_backup_snapshot(&inst, &tmp.path().join("with_dev.zip"));
    assert!(ok.is_ok());
    proj.close().unwrap();

    let fault_fs = Arc::new(FailStatProjectFileFs {
        inner: StdFs,
        fail_after: std::sync::atomic::AtomicUsize::new(0),
    });
    let mut proj2 = Project::open_with(Arc::new(StdFs), &root).unwrap();
    proj2.set_device("dev1");
    let r2 = proj2.doc_read(&doc.id).unwrap();
    proj2
        .doc_write(&doc.id, "hello world two", &r2.hash)
        .unwrap();
    {
        let shared2 = proj2.shared();
        let mut inner = shared2.inner();
        inner.disk.fs = fault_fs;
        let res = inner.flush_stats_strict();
        assert!(matches!(res, Err(Error::Io { .. })));
        assert!(!inner.session.drain().is_empty());
    }
    let r3 = proj2.doc_read(&doc.id).unwrap();
    proj2
        .doc_write(&doc.id, "hello world three", &r3.hash)
        .unwrap();
    {
        let shared2 = proj2.shared();
        let mut inner = shared2.inner();
        inner.disk.fs = Arc::new(FailStatProjectFileFs {
            inner: StdFs,
            fail_after: std::sync::atomic::AtomicUsize::new(1),
        });
        assert!(inner.disk.stat(PROJECT_FILE).unwrap().is_some());
        let res = inner.flush_stats_strict();
        assert!(matches!(res, Err(Error::Io { .. })));
        assert!(!inner.session.drain().is_empty());
    }
    proj2.close().unwrap();

    let empty_inv = super::ExportedInventory {
        files: std::collections::HashSet::new(),
        dirs: std::collections::HashSet::new(),
        skipped: Vec::new(),
    };
    let live_err = super::verify_live_nodes_exported(&proj_store_with_missing_node(), &empty_inv);
    assert!(matches!(live_err, Err(Error::Invalid(_))));

    let sub_root = tmp.path().join("dir_replaced_doc_book");
    let mut sub_proj = Project::create(&sub_root, "Sub Book").unwrap();
    sub_proj.set_device("dev1");
    let sub_tree = sub_proj.binder_tree().unwrap();
    let sub_doc = sub_proj
        .node_create(
            &sub_tree.manuscript.id,
            crate::model::NodeKind::Doc,
            "Vanishing",
            None,
            None,
        )
        .unwrap();
    let sub_snap = sub_proj.snapshot().unwrap();
    let sub_inst = sub_snap.open.as_ref().unwrap().instance.clone();
    let doc_rel = {
        let shared = sub_proj.shared();
        let inner = shared.inner();
        inner.store.nodes.get(&sub_doc.id).unwrap().path.clone()
    };
    let doc_abs = sub_root.join(&doc_rel);
    fs::remove_file(&doc_abs).unwrap();
    fs::create_dir_all(&doc_abs).unwrap();
    fs::write(doc_abs.join("decoy.md"), "not the scene").unwrap();
    let sub_res = sub_proj
        .shared()
        .export_backup_snapshot(&sub_inst, &tmp.path().join("sub.zip"));
    assert!(matches!(sub_res, Err(Error::Invalid(_))));
    sub_proj.close().unwrap();
}

fn proj_store_with_missing_node() -> crate::store::DocStore {
    let mut store = crate::store::DocStore::default();
    store.nodes.insert(
        "doc12345".to_owned(),
        crate::store::Node {
            id: "doc12345".to_owned(),
            path: "manuscript/foo (conflicted copy 2026-01-01).md".to_owned(),
            parent: Some("manuscript".to_owned()),
            children: Vec::new(),
            in_trash: false,
            data: crate::store::NodeData::Doc(crate::store::DocEntry::new(
                Vec::new(),
                crate::project::format::Front::default(),
                "body".to_owned(),
            )),
        },
    );
    store
}

#[cfg(unix)]
#[test]
fn export_rejects_symlink_inside_project() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("sym_book");
    let proj = Project::create(&src, "Sym Book").unwrap();
    proj.close().unwrap();

    let outside = tmp.path().join("outside.txt");
    fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(&outside, src.join("manuscript/link.md")).unwrap();

    let res = super::export_project_zip(&src, &tmp.path().join("sym.zip"));
    assert!(matches!(res, Err(Error::Invalid(_))));
}

#[test]
fn import_accepts_single_wrapper_and_ignores_os_junk_and_skips_sync_bound_and_fails_on_unknown() {
    let tmp = TempDir::new().unwrap();
    let yaml = minimal_valid_kalem_yaml("abcd1234", "Wrapped Book");
    let bytes = build_zip_bytes(&[
        ("Wrapped/", b"", CompressionMethod::Stored),
        (
            "Wrapped/kalem.yaml",
            yaml.as_bytes(),
            CompressionMethod::Deflated,
        ),
        ("Wrapped/manuscript/", b"", CompressionMethod::Stored),
        (
            "Wrapped/manuscript/s1.md",
            b"---\nid: scen0001\ntitle: S1\n---\nHello\n",
            CompressionMethod::Deflated,
        ),
        (
            "__MACOSX/Wrapped/._kalem.yaml",
            b"junk",
            CompressionMethod::Stored,
        ),
        ("Wrapped/.DS_Store", b"junk", CompressionMethod::Stored),
    ]);
    let zip_path = tmp.path().join("wrapped.zip");
    fs::write(&zip_path, bytes).unwrap();

    let staging = tmp.path().join(STAGING_DIR_NAME);
    let projects = tmp.path().join("projects");

    let unknown = import_project_zip(&zip_path, &staging, &projects, |_| {
        Err(Error::Io {
            path: projects.clone(),
            source: std::io::Error::other("sync lookup unknown"),
        })
    });
    assert!(matches!(unknown, Err(Error::Io { .. })));

    let first_target = projects.join("WrappedBook");
    let restored = import_project_zip(&zip_path, &staging, &projects, |cand| {
        Ok(cand == first_target)
    })
    .unwrap();
    assert_eq!(restored.file_name().unwrap(), "WrappedBook-2");

    let second = import_project_zip(&zip_path, &staging, &projects, |cand| {
        Ok(cand == first_target)
    })
    .unwrap();
    assert_eq!(second.file_name().unwrap(), "WrappedBook-3");
}

#[test]
fn staging_sweep_never_touches_projects_namespace() {
    let tmp = TempDir::new().unwrap();
    let staging = tmp.path().join(STAGING_DIR_NAME);
    let projects = tmp.path().join("projects");
    fs::create_dir_all(&staging).unwrap();
    let legit_book = projects.join(".import-userbook.kalem-tmp");
    fs::create_dir_all(&legit_book).unwrap();
    fs::write(
        legit_book.join(PROJECT_FILE),
        minimal_valid_kalem_yaml("abcd1234", "User"),
    )
    .unwrap();

    let fresh_staging = staging.join("job-fresh");
    fs::create_dir_all(&fresh_staging).unwrap();

    sweep_stale_staging(&staging);
    assert!(legit_book.exists());
    assert!(fresh_staging.exists());
    let _ = (
        File::open(legit_book.join(PROJECT_FILE)).unwrap(),
        SystemTime::now(),
    );
}
