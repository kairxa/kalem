use super::*;
use crate::core::sync_model::SyncMostSynced;
use crate::sync::most_synced::{OpenVault, Scope, most_synced};

fn listed(host: &Host, project: &Project, scope: Scope) -> SyncMostSynced {
    let shared = project.shared();
    let open = OpenVault {
        rpid: RPID.to_owned(),
        title: Some(shared.sync_book().1),
        shared,
    };
    most_synced(
        host.store_fs.as_ref(),
        &host.paths,
        ACCOUNT,
        Some(&open),
        scope,
        wall_of(host.clock_now()),
    )
}

fn top(host: &Host, project: &Project) -> Option<(String, String, u32)> {
    listed(host, project, Scope::OpenBook)
        .today
        .into_iter()
        .next()
        .map(|row| (row.book, row.file, row.count))
}

fn perjalanan(count: u32) -> Option<(String, String, u32)> {
    Some(("Lentera".to_owned(), "Perjalanan".to_owned(), count))
}

fn edit(host: &Host, handle: &Handle, project: &mut Project, id: &str, body: &str, want: u32) {
    let puts = host.count("Put");
    write_scene(project, id, body);
    handle.send(Msg::Hint(SyncHint::SceneSwitch {
        node_id: id.to_owned(),
    }));
    assert!(
        wait_for(PATIENCE, || host.count("Put") > puts),
        "the edit pushes"
    );
    assert!(
        wait_for(PATIENCE, || top(host, project) == perjalanan(want)),
        "the saved state counts {want}, got {:?}",
        top(host, project)
    );
}

#[test]
fn counts_ride_the_state_file_and_survive_a_restart() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Lentera");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    edit(&rig.host, &handle, &mut project, &id, "Angin pagi.\n", 2);
    edit(
        &rig.host,
        &handle,
        &mut project,
        &id,
        "Senja di dermaga.\n",
        3,
    );
    let account = listed(&rig.host, &project, Scope::Account);
    assert_eq!(account.today.first().map(|row| row.count), Some(3));
    assert_eq!(account.week.first().map(|row| row.count), Some(3));
    let state = rig.host.paths.vault(ACCOUNT, RPID).unwrap();
    let saved = std::fs::read_to_string(&state).unwrap();
    assert!(
        saved.contains("\"activity\""),
        "the counts live in the vault's state"
    );
    assert_eq!(
        std::fs::read_dir(rig.host.paths.account(ACCOUNT).unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains("tally"))
            .count(),
        0,
        "no separate tally file"
    );
    rig.host.slot.shutdown();
    assert_eq!(
        top(&rig.host, &project),
        perjalanan(3),
        "on disk after shutdown"
    );
    let restarted = rig.host.start();
    open_and_settle_on(&restarted, &rig.host, &project);
    edit(&rig.host, &restarted, &mut project, &id, "Pagi cerah.\n", 4);
    rig.host.slot.shutdown();
}

#[test]
fn a_second_window_builds_on_the_first_windows_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let remote = tmp.path().join("remote");
    let (_book_tmp, _root, mut project, id) = book("Lentera");
    let host_a = Host::new(&data, &remote, RigOpts::default());
    open_and_settle(&host_a, &project);
    let handle_a = host_a.slot.get().unwrap();
    edit(&host_a, &handle_a, &mut project, &id, "Langkah satu.\n", 2);
    let host_b = Host::new(&data, &remote, RigOpts::default());
    let handle_b = host_b.start();
    assert!(host_b.wait_snapshot(|s| s.run
        == SyncRun::Off {
            reason: SyncOffReason::OtherWindow
        }));
    edit(&host_a, &handle_a, &mut project, &id, "Langkah dua.\n", 3);
    host_a.slot.shutdown();
    drop(host_a);
    handle_b.send(Msg::Focus);
    assert!(host_b.wait_snapshot(|s| s.run == SyncRun::Running));
    assert_eq!(top(&host_b, &project), perjalanan(3));
    open_and_settle_on(&handle_b, &host_b, &project);
    edit(&host_b, &handle_b, &mut project, &id, "Langkah tiga.\n", 4);
    host_b.slot.shutdown();
    assert_eq!(top(&host_b, &project), perjalanan(4));
}

#[test]
fn a_deleted_account_leaves_no_activity_behind() {
    let rig = rig(RigOpts::default());
    let (_tmp, _root, mut project, id) = book("Lentera");
    open_and_settle(&rig.host, &project);
    let handle = rig.host.slot.get().unwrap();
    edit(&rig.host, &handle, &mut project, &id, "Gerimis turun.\n", 2);
    store::clear_current(rig.host.store_fs.as_ref(), &rig.host.paths).unwrap();
    handle.account_gone(ACCOUNT);
    rig.host.slot.govs().remove(ACCOUNT);
    assert!(rig.host.wait_snapshot(|s| s.book.is_none()));
    std::thread::sleep(Duration::from_millis(400));
    let dir = rig.host.paths.account(ACCOUNT).unwrap();
    assert!(!dir.exists(), "the account folder is gone");
    let empty = listed(&rig.host, &project, Scope::Account);
    assert!(empty.today.is_empty() && empty.week.is_empty());
    let mut stack = vec![rig.host.paths.root().to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let text = std::fs::read(&path).unwrap_or_default();
                assert!(
                    !String::from_utf8_lossy(&text).contains("\"activity\""),
                    "a count survived in {}",
                    path.display()
                );
            }
        }
    }
    rig.host.slot.shutdown();
}

fn saved_activity(host: &Host, account: &str, rpid: &str, title: &str) {
    let day = kalem_sync_engine::state::activity_day(wall_of(host.clock_now()));
    let path = host.paths.vault(account, rpid).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = format!(
        "{{\"format\":1,\"activity\":{{\"v\":1,\"title\":\"{title}\",\"days\":{{\"{day}\":[[\"f/{}\",\"manuscript/a.md\",4]]}}}}}}",
        "a".repeat(26)
    );
    std::fs::write(path, file).unwrap();
}

#[test]
fn a_read_held_across_an_account_change_is_refused() {
    use crate::sync::command_timing_tests::{Phase, during_phase};
    use crate::sync::most_synced::{Refused, for_session};

    let rig = rig(RigOpts::default());
    let handle = rig.host.start();
    let other = "acct-other";
    saved_activity(&rig.host, ACCOUNT, RPID, "Lentera A");
    saved_activity(&rig.host, other, RPID_B, "Novel B");
    sign_in(&handle, ACCOUNT);
    let now = rig.host.clock_now();
    let read = for_session(&handle, None, None, wall_of(now)).expect("answered");
    assert_eq!(first_book(read.list()).as_deref(), Some("Lentera A"));

    let held = during_phase(
        Phase::MostSynced,
        || sign_in(&handle, other),
        || for_session(&handle, None, None, wall_of(now)),
    );
    assert_eq!(
        held.map(|read| first_book(read.list())),
        Err(Refused::AccountChanged)
    );
    let read = for_session(&handle, None, None, wall_of(now)).expect("answered");
    assert_eq!(first_book(read.list()).as_deref(), Some("Novel B"));

    sign_in(&handle, ACCOUNT);
    let held = during_phase(
        Phase::MostSynced,
        || handle.account_gone(ACCOUNT),
        || for_session(&handle, None, None, wall_of(now)),
    );
    assert_eq!(
        held.map(|read| first_book(read.list())),
        Err(Refused::AccountChanged)
    );
    let after = for_session(&handle, None, None, wall_of(now)).expect("answered");
    assert!(
        after.list().today.is_empty() && after.list().week.is_empty(),
        "nobody is signed in"
    );
    rig.host.slot.shutdown();
}

fn first_book(list: &SyncMostSynced) -> Option<String> {
    list.today.first().map(|row| row.book.clone())
}

#[test]
fn a_read_finished_before_an_account_change_is_refused_where_it_answers() {
    use crate::sync::most_synced::{Refused, for_session, still_current};

    let rig = rig(RigOpts::default());
    let handle = rig.host.start();
    let other = "acct-other";
    saved_activity(&rig.host, ACCOUNT, RPID, "Lentera A");
    saved_activity(&rig.host, other, RPID_B, "Novel B");
    sign_in(&handle, ACCOUNT);
    let now = rig.host.clock_now();
    let answered =
        |read| still_current(rig.host.slot.get().as_deref(), read).map(|list| first_book(&list));

    let read = for_session(&handle, None, None, wall_of(now)).expect("read");
    sign_in(&handle, other);
    assert_eq!(
        answered(read),
        Err(Refused::AccountChanged),
        "switched after"
    );
    let read = for_session(&handle, None, None, wall_of(now)).expect("read");
    assert_eq!(answered(read), Ok(Some("Novel B".to_owned())));

    sign_in(&handle, ACCOUNT);
    let read = for_session(&handle, None, None, wall_of(now)).expect("read");
    handle.account_gone(ACCOUNT);
    assert_eq!(
        answered(read),
        Err(Refused::AccountChanged),
        "deleted after"
    );
    rig.host.slot.shutdown();
}

#[test]
fn a_read_across_a_replaced_worker_is_refused() {
    use crate::sync::command_timing_tests::{Phase, during_phase};
    use crate::sync::most_synced::{Refused, for_session, still_current};

    let rig = rig(RigOpts::default());
    let old = rig.host.start();
    let other = "acct-other";
    saved_activity(&rig.host, ACCOUNT, RPID, "Lentera A");
    saved_activity(&rig.host, other, RPID_B, "Novel B");
    sign_in(&old, ACCOUNT);
    let now = rig.host.clock_now();
    let finished = for_session(&old, None, None, wall_of(now)).expect("read");
    let held = during_phase(
        Phase::MostSynced,
        || {
            rig.host.slot.shutdown();
            let new = rig.host.start();
            sign_in(&new, other);
        },
        || for_session(&old, None, None, wall_of(now)),
    );
    assert_eq!(
        held.map(|read| first_book(read.list())),
        Err(Refused::AccountChanged)
    );
    assert_eq!(
        still_current(rig.host.slot.get().as_deref(), finished).map(|list| first_book(&list)),
        Err(Refused::AccountChanged)
    );
    rig.host.slot.shutdown();
}

fn wall_of(now: Millis) -> kalem_sync_engine::model::WallMillis {
    kalem_sync_engine::model::WallMillis::from_unix_ms(now.as_u64())
}
