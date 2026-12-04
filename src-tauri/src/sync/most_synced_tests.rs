use std::path::Path;

use kalem_sync_engine::model::WallMillis;

use super::*;
use crate::core::fs::StdFs;
use crate::sync::worker_tests::book;

const ACCOUNT: &str = "acct-1";
const TODAY: u64 = 20_420;

fn now() -> WallMillis {
    WallMillis::from_unix_ms(TODAY * 86_400_000 + 3_600_000)
}

fn key(n: u64) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut id = vec![b'a'; 26];
    let mut rest = n;
    for slot in id.iter_mut().rev().skip(1) {
        *slot = ALPHABET[(rest % 32) as usize];
        rest /= 32;
    }
    format!("f/{}", String::from_utf8(id).unwrap())
}

type Day<'a> = (u64, &'a [(u64, &'a str, u32)]);

fn block(title: Option<&str>, days: &[Day<'_>]) -> String {
    let days: serde_json::Map<String, serde_json::Value> = days
        .iter()
        .map(|(day, rows)| {
            let rows = rows
                .iter()
                .map(|(n, path, count)| serde_json::json!([key(*n), path, count]))
                .collect();
            (day.to_string(), serde_json::Value::Array(rows))
        })
        .collect();
    let mut out = serde_json::json!({ "v": 1, "days": days });
    if let Some(title) = title {
        out["title"] = serde_json::Value::from(title);
    }
    out.to_string()
}

fn write_vault(paths: &SyncPaths, rpid: &str, activity: &str) {
    let path = paths.vault(ACCOUNT, rpid).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("{{\"format\":1,\"activity\":{activity}}}")).unwrap();
}

fn store(dir: &Path) -> SyncPaths {
    SyncPaths::new(dir, None)
}

fn labels(rows: &[SyncMostSyncedRow]) -> Vec<(String, String, u32)> {
    rows.iter()
        .map(|row| (row.book.clone(), row.file.clone(), row.count))
        .collect()
}

fn row(book: &str, file: &str, count: u32) -> (String, String, u32) {
    (book.to_owned(), file.to_owned(), count)
}

#[test]
fn ranks_today_and_the_week_across_the_accounts_books() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    write_vault(
        &paths,
        "r1",
        &block(
            Some("Harbor Book"),
            &[
                (
                    TODAY,
                    &[(1, "manuscript/a.md", 5), (2, "manuscript/b.md", 2)],
                ),
                (
                    TODAY - 3,
                    &[(3, "notes/c.md", 9), (1, "manuscript/a.md", 1)],
                ),
                (TODAY - 7, &[(4, "old.md", 50)]),
                (TODAY + 1, &[(5, "ahead.md", 70)]),
            ],
        ),
    );
    write_vault(
        &paths,
        "r2",
        &block(Some("Second Novel"), &[(TODAY, &[(1, "loop.md", 7)])]),
    );
    let list = most_synced(&StdFs, &paths, ACCOUNT, None, Scope::Account, now());
    assert_eq!(
        labels(&list.today),
        [
            row("Second Novel", "loop.md", 7),
            row("Harbor Book", "a.md", 5),
            row("Harbor Book", "b.md", 2)
        ]
    );
    assert_eq!(
        labels(&list.week),
        [
            row("Harbor Book", "c.md", 9),
            row("Second Novel", "loop.md", 7),
            row("Harbor Book", "a.md", 6)
        ],
        "seven days, summed per file; older and later days left out"
    );
}

#[test]
fn the_open_book_scope_lists_only_its_vault_under_its_title() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    write_vault(
        &paths,
        "r1",
        &block(Some("Old Title"), &[(TODAY, &[(1, "manuscript/a.md", 2)])]),
    );
    write_vault(
        &paths,
        "r2",
        &block(Some("Second Novel"), &[(TODAY, &[(1, "loop.md", 9)])]),
    );
    let (_book, _root, project, _id) = book("Harbor Book");
    let open = OpenVault {
        rpid: "r1".to_owned(),
        title: Some(project.shared().sync_book().1),
        shared: project.shared(),
    };
    let list = most_synced(&StdFs, &paths, ACCOUNT, Some(&open), Scope::OpenBook, now());
    assert_eq!(labels(&list.today), [row("Harbor Book", "a.md", 2)]);
    let list = most_synced(&StdFs, &paths, ACCOUNT, Some(&open), Scope::Account, now());
    assert_eq!(
        labels(&list.today),
        [
            row("Second Novel", "loop.md", 9),
            row("Harbor Book", "a.md", 2)
        ]
    );
    let none = most_synced(&StdFs, &paths, ACCOUNT, None, Scope::OpenBook, now());
    assert!(none.today.is_empty() && none.week.is_empty());
}

#[test]
fn an_untitled_closed_book_takes_its_folder_name_and_a_folder_file_its_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    write_vault(
        &paths,
        "r3",
        &block(
            None,
            &[(TODAY, &[(1, "manuscript/part-1/_folder.yaml", 4)])],
        ),
    );
    let bindings = paths.bindings(ACCOUNT).unwrap();
    std::fs::write(
        bindings,
        r#"{"format":1,"bindings":{"/books/Kapal Lentera":{"rpid":"r3","projectId":"p3"}}}"#,
    )
    .unwrap();
    let list = most_synced(&StdFs, &paths, ACCOUNT, None, Scope::Account, now());
    assert_eq!(labels(&list.today), [row("Kapal Lentera", "part-1", 4)]);
}

#[test]
fn duplicate_labels_get_the_shortest_folder_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    write_vault(
        &paths,
        "r1",
        &block(
            Some("Harbor Book"),
            &[(
                TODAY,
                &[
                    (1, "manuscript/part-1/opening.md", 3),
                    (2, "manuscript/part-2/opening.md", 2),
                ],
            )],
        ),
    );
    let list = most_synced(&StdFs, &paths, ACCOUNT, None, Scope::Account, now());
    assert_eq!(
        labels(&list.today),
        [
            row("Harbor Book", "opening.md (part-1)", 3),
            row("Harbor Book", "opening.md (part-2)", 2)
        ]
    );
}

#[test]
fn misshapen_and_other_files_read_as_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    write_vault(&paths, "r1", "\"not a block\"");
    write_vault(&paths, "r2", "{\"v\":1,\"days\":{\"x\":[[1,2]]}}");
    let dir = paths.account(ACCOUNT).unwrap();
    std::fs::write(dir.join("notices.json"), "{\"notices\":[]}").unwrap();
    std::fs::write(dir.join("device.json"), "{\"activity\":5}").unwrap();
    std::fs::write(dir.join("r9.json"), "not json").unwrap();
    std::fs::write(
        dir.join("r8.json.retired-1"),
        block(Some("Gone"), &[(TODAY, &[(1, "a.md", 3)])]),
    )
    .unwrap();
    let list = most_synced(&StdFs, &paths, ACCOUNT, None, Scope::Account, now());
    assert!(list.today.is_empty() && list.week.is_empty());
    let missing = most_synced(&StdFs, &paths, "nobody", None, Scope::Account, now());
    assert!(missing.today.is_empty());
}

fn scene_path(root: &Path) -> String {
    let dir = root.join("manuscript");
    let name = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .find(|name| name.ends_with(".md"))
        .expect("the scene file");
    format!("manuscript/{name}")
}

fn shortened_block(path: &str) -> String {
    format!(
        "{{\"v\":1,\"title\":\"Old Title\",\"days\":{{\"{TODAY}\":[[\"{}\",\"{path}\",5,1],[\"{}\",\"{path}\",3]]}}}}",
        key(1),
        key(2)
    )
}

#[test]
fn a_shortened_hint_never_takes_a_scene_title() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    let (_book, root, project, _id) = book("Harbor Book");
    let path = scene_path(&root);
    let file = path.rsplit('/').next().unwrap().to_owned();
    write_vault(&paths, "r1", &shortened_block(&path));
    let open = OpenVault {
        rpid: "r1".to_owned(),
        title: Some("Harbor Book".to_owned()),
        shared: project.shared(),
    };
    let list = most_synced(&StdFs, &paths, ACCOUNT, Some(&open), Scope::OpenBook, now());
    assert_eq!(
        labels(&list.today),
        [
            row("Harbor Book", &file, 5),
            row("Harbor Book", "Perjalanan", 3)
        ]
    );
}

#[test]
fn a_busy_project_falls_back_to_the_noted_title_and_file_names() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = store(tmp.path());
    let (_book, root, project, _id) = book("Harbor Book");
    let path = scene_path(&root);
    let file = path.rsplit('/').next().unwrap().to_owned();
    write_vault(
        &paths,
        "r1",
        &format!(
            "{{\"v\":1,\"title\":\"Old Title\",\"days\":{{\"{TODAY}\":[[\"{}\",\"{path}\",3]]}}}}",
            key(2)
        ),
    );
    let shared = project.shared();
    let held = shared.hold_for_test();
    let open = OpenVault {
        rpid: "r1".to_owned(),
        title: shared.try_sync_title(),
        shared: Arc::clone(&shared),
    };
    let started = std::time::Instant::now();
    let list = most_synced(&StdFs, &paths, ACCOUNT, Some(&open), Scope::OpenBook, now());
    assert!(started.elapsed() < std::time::Duration::from_millis(500));
    drop(held);
    assert_eq!(labels(&list.today), [row("Old Title", &file, 3)]);
}
