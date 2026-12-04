use super::*;

#[test]
fn notices_keep_their_etag_and_dismissals() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/notices.json") => {
            if seen.header("if-none-match") == Some("\"e1\"") {
                Answer::status(304)
            } else {
                Answer::json(200, &notices_json("2027-01-05.1")).header("ETag", "\"e1\"")
            }
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (handle, lane) = rig.start();
    let out = lane.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(notices) = out else {
        panic!("the notices answer");
    };
    assert_eq!(notices.rev, "2027-01-05.1");
    assert_eq!(notices.notices.len(), 2);
    assert!(notices.notices[0].has_link);
    assert!(!notices.notices[1].has_link);
    assert!(!notices.notices.iter().any(|row| row.dismissed));
    let json = serde_json::to_value(&notices).unwrap().to_string();
    assert!(!json.contains("https://kalem.ink"), "no link crosses");
    assert_eq!(notices_gets(&rig).len(), 1);
    lane.call(Req::NoticeDismiss {
        id: "n-price".into(),
    })
    .expect("the dismiss answers");
    let out = lane.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(notices) = out else {
        panic!("the notices answer");
    };
    assert!(notices.notices[0].dismissed, "the dismissal shows");
    assert_eq!(
        notices_gets(&rig).len(),
        1,
        "no second fetch within the hour"
    );
    let fresh = rig
        .rig
        .host
        .slot
        .account(|| unreachable!("the slot holds the lane"))
        .expect("the lane stands");
    assert!(Arc::ptr_eq(&fresh, &lane), "the slot still holds the lane");
    drop(fresh);
    let lane2 =
        super::account::spawn(rig.start_parts(Arc::clone(&handle))).expect("a second lane starts");
    let out = lane2.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(notices) = out else {
        panic!("the notices answer");
    };
    assert!(
        notices.notices[0].dismissed,
        "the dismissal survives the restart"
    );
    let gets = notices_gets(&rig);
    assert_eq!(gets.len(), 2, "the restart refetches");
    assert_eq!(
        gets[1].header("if-none-match"),
        Some("\"e1\""),
        "the held ETag goes out"
    );
    lane2.shut();
    lane2.wait_exited(Duration::from_secs(5));
    rig.clock.advance(25 * 3_600_000);
    let out = lane.call(Req::Notices).expect("the notices answer");
    assert!(matches!(out, Reply::Notices(_)));
    assert_eq!(notices_gets(&rig).len(), 3, "the day's fetch goes out");
    rig.rig.host.slot.shutdown();
}

#[test]
fn an_hourly_notices_fetch_answers_the_cache() {
    let moved = Arc::new(Mutex::new(false));
    let rig = lane_rig({
        let moved = Arc::clone(&moved);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/meta") => {
                let rev = if *moved.lock().unwrap() {
                    "2027-01-06.1"
                } else {
                    "2027-01-05.1"
                };
                Answer::json(
                    200,
                    &meta_json_with(rev, true, Some("https://kalem.ink/sync/checkout")),
                )
            }
            ("GET", "/v1/notices.json") => {
                Answer::json(200, &notices_json("2027-01-05.1")).header("ETag", "\"e1\"")
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let first = lane.call(Req::Notices).expect("the notices answer");
    *moved.lock().unwrap() = true;
    let second = lane.call(Req::Notices).expect("the notices answer");
    assert_eq!(notices_gets(&rig).len(), 1, "one notices GET for two calls");
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|seen| seen.path == "/v1/meta")
            .count(),
        1,
        "no request at all on the refused path"
    );
    let (Reply::Notices(first), Reply::Notices(second)) = (first, second) else {
        panic!("the notices answer");
    };
    assert_eq!(first, second, "the second answers the cache");
    let path = rig.rig.host.paths.notices(w::ACCOUNT).unwrap();
    std::fs::remove_file(&path).unwrap();
    let out = lane.call(Req::Notices).expect("the notices answer");
    assert!(matches!(out, Reply::Notices(_)), "the fetch proceeds");
    assert_eq!(
        notices_gets(&rig).len(),
        2,
        "no refusal with nothing to show"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn notices_answer_the_cache_when_the_fetch_fails() {
    let broken = Arc::new(Mutex::new(false));
    let rig = lane_rig({
        let broken = Arc::clone(&broken);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
            ("GET", "/v1/notices.json") => {
                if *broken.lock().unwrap() {
                    Answer::status(500)
                } else {
                    Answer::json(200, &notices_json("2027-01-05.1")).header("ETag", "\"e1\"")
                }
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    lane.call(Req::Notices).expect("the notices answer");
    *broken.lock().unwrap() = true;
    rig.clock.advance(25 * 3_600_000);
    let out = lane.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(notices) = out else {
        panic!("the cache answers");
    };
    assert_eq!(notices.rev, "2027-01-05.1", "the held file shows");
    assert_eq!(notices_gets(&rig).len(), 2);
    let out = lane.call(Req::Notices).expect("the notices answer");
    assert!(matches!(out, Reply::Notices(_)));
    assert_eq!(
        notices_gets(&rig).len(),
        2,
        "the failed attempt counts for the hour"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn notices_refetch_when_the_rev_moves() {
    let moved = Arc::new(Mutex::new(false));
    let rig = lane_rig({
        let moved = Arc::clone(&moved);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/meta") => {
                let rev = if *moved.lock().unwrap() {
                    "2027-01-06.1"
                } else {
                    "2027-01-05.1"
                };
                Answer::json(
                    200,
                    &meta_json_with(rev, true, Some("https://kalem.ink/sync/checkout")),
                )
            }
            ("GET", "/v1/notices.json") => {
                if *moved.lock().unwrap() {
                    Answer::json(
                        200,
                        &notices_json("2027-01-06.1").replace("n-price", "n-terms"),
                    )
                    .header("ETag", "\"e2\"")
                } else {
                    Answer::json(200, &notices_json("2027-01-05.1")).header("ETag", "\"e1\"")
                }
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    lane.call(Req::Notices).expect("the notices answer");
    lane.call(Req::NoticeDismiss {
        id: "n-price".into(),
    })
    .expect("the dismiss answers");
    *moved.lock().unwrap() = true;
    rig.clock.advance(61 * 60_000);
    let out = lane.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(notices) = out else {
        panic!("the notices answer");
    };
    assert_eq!(notices.rev, "2027-01-06.1", "the new file carries its rev");
    assert_eq!(notices.notices.len(), 2);
    assert!(
        notices.notices.iter().all(|row| row.id != "n-price"),
        "the old row is gone"
    );
    assert!(
        !notices.notices.iter().any(|row| row.dismissed),
        "the old dismissal prunes with its row"
    );
    let gets = notices_gets(&rig);
    assert_eq!(gets.len(), 2, "the moved rev refetches");
    assert_eq!(
        gets[1].header("if-none-match"),
        None,
        "the rev-moved fetch bypasses the cache"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn notices_signed_out_fetch_from_memory_only() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/notices.json") => {
            Answer::json(200, &notices_json("2027-01-05.1")).header("ETag", "\"e1\"")
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_opener(open);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(first) = out else {
        panic!("the notices answer");
    };
    assert_eq!(first.rev, "2027-01-05.1");
    assert_eq!(first.notices.len(), 2);
    assert!(!first.notices.iter().any(|row| row.dismissed));
    let out = lane.call(Req::Notices).expect("the notices answer");
    let Reply::Notices(second) = out else {
        panic!("the notices answer");
    };
    assert_eq!(second, first, "the memory copy answers");
    assert_eq!(notices_gets(&rig).len(), 1, "one GET for two calls");
    rig.clock.advance(61 * 60_000);
    let out = lane.call(Req::Notices).expect("the notices answer");
    assert!(matches!(out, Reply::Notices(_)));
    let gets = notices_gets(&rig);
    assert_eq!(gets.len(), 2, "the hour's fetch goes out");
    assert_eq!(
        gets[1].header("if-none-match"),
        Some("\"e1\""),
        "the held ETag goes out"
    );
    let out = lane
        .call(Req::NoticeOpen {
            id: "n-price".into(),
        })
        .expect("the open answers");
    assert!(matches!(out, Reply::NoticeOpen(SyncOpen::Opened)));
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        ["https://kalem.ink/prices".to_owned()],
        "the memory copy's link"
    );
    let out = lane
        .call(Req::NoticeOpen {
            id: "n-nowhere".into(),
        })
        .expect("the open answers");
    assert!(
        matches!(out, Reply::NoticeOpen(SyncOpen::Unknown)),
        "no link under an unlisted id"
    );
    let err = lane
        .call(Req::NoticeDismiss {
            id: "n-price".into(),
        })
        .err()
        .expect("the dismiss refuses");
    assert_eq!(err.kind, ErrorKind::Invalid, "no dismissals without a file");
    let mut stack = vec![rig.rig.host.paths.root().to_path_buf()];
    let mut found = false;
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if entry.file_name().to_string_lossy() == "notices.json" {
                found = true;
            }
        }
    }
    assert!(!found, "no file for a signed-out fetch");
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_broken_first_fetch_holds_its_error_for_the_hour() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/notices.json") => Answer::json(200, "this is not a notices file"),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let first = lane.call(Req::Notices).err().expect("the fetch fails");
    assert_eq!(notices_gets(&rig).len(), 1);
    assert_eq!(meta_gets(&rig).len(), 1);
    let second = lane.call(Req::Notices).err().expect("the error replays");
    assert_eq!(second.kind, first.kind, "the same error kind replays");
    assert_eq!(notices_gets(&rig).len(), 1, "no notices refetch");
    assert_eq!(meta_gets(&rig).len(), 1, "not even /meta goes out");
    rig.clock.advance(61 * 60_000);
    let third = lane.call(Req::Notices).err().expect("the fetch fails");
    assert_eq!(third.kind, first.kind, "the retry fails the same way");
    assert_eq!(notices_gets(&rig).len(), 2, "the hour's fetch goes out");
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_304_with_no_stored_file_errors_without_ending_the_lane() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/notices.json") => Answer::status(304),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    });
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    lane.call(Req::Notices).err().expect("the 304 errors");
    let gets = notices_gets(&rig);
    assert_eq!(gets.len(), 1, "the unconditional GET went out");
    assert_eq!(
        gets[0].header("if-none-match"),
        None,
        "no ETag went out with no file"
    );
    let out = lane
        .call(Req::Sizes {
            root: None,
            git_dir: None,
        })
        .expect("the lane still answers");
    assert!(
        matches!(out, Reply::Sizes(_)),
        "a following request answers"
    );
    rig.rig.host.slot.shutdown();
}
