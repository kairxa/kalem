use super::*;

fn short_pages(remote: &mut dyn ContractControl) {
    let sealer = Sealer::new();
    remote.control_page_len(2);
    let mut keys = Vec::new();
    for name in [
        "page-a.md",
        "page-b.md",
        "page-c.md",
        "page-d.md",
        "page-e.md",
    ] {
        let path = format!("contract/{name}");
        let (key, body) = sealer.file(&path, b"paged");
        put_version(remote, &key, Cond::IfNoneMatchAny, body);
        keys.push(key);
    }
    let mut pages = 0;
    let mut after = None;
    let mut listed = Vec::new();
    loop {
        match remote.exec(&RemoteOp::List {
            prefix: Prefix::F,
            after: after.clone(),
        }) {
            Ok(Reply::Listed { items, next, .. }) => {
                pages += 1;
                assert!(items.len() <= 2, "short pages stay short");
                listed.extend(items.into_iter().map(|row| row.key));
                if next.is_none() {
                    break;
                }
                after = next;
            }
            other => panic!("short listings page, not {}", describe(&other)),
        }
    }
    assert!(pages >= 2, "short pages take several pages");
    for key in &keys {
        assert_eq!(
            listed.iter().filter(|found| *found == key).count(),
            1,
            "short listings show each key once"
        );
    }
    if !remote.caps().changes {
        return;
    }
    let mut pages = 0;
    let mut since = None;
    let mut fed = Vec::new();
    loop {
        match remote.exec(&RemoteOp::Changes {
            since,
            prefix: Prefix::F,
        }) {
            Ok(Reply::Changes {
                items,
                cursor,
                more,
            }) => {
                pages += 1;
                assert!(items.len() <= 2, "short feed pages stay short");
                fed.extend(items);
                if !more {
                    break;
                }
                since = Some(cursor);
            }
            other => panic!("short feed pages page, not {}", describe(&other)),
        }
    }
    assert!(pages >= 2, "short feed pages take several pages");
    for key in &keys {
        let count = fed
            .iter()
            .filter(|change| matches!(change, Change::Now(row) if &row.key == key))
            .count();
        assert_eq!(count, 1, "the short feed shows each key once");
    }
}

fn empty_pages(remote: &mut dyn ContractControl) {
    remote.control_page_len(0);
    if remote.caps().changes {
        match remote.exec(&RemoteOp::Changes {
            since: None,
            prefix: Prefix::F,
        }) {
            Ok(Reply::Changes { items, more, .. }) => {
                assert!(items.is_empty() && more, "an empty page still advances");
            }
            other => panic!("an empty page, not {}", describe(&other)),
        }
        let mut since = None;
        let mut calls = 0;
        loop {
            match remote.exec(&RemoteOp::Changes {
                since,
                prefix: Prefix::F,
            }) {
                Ok(Reply::Changes {
                    items,
                    cursor,
                    more,
                }) => {
                    calls += 1;
                    assert!(items.is_empty(), "empty pages return nothing");
                    if !more {
                        break;
                    }
                    since = Some(cursor);
                }
                other => panic!("an empty page, not {}", describe(&other)),
            }
        }
        assert!(calls >= 2, "empty pages advance to the end");
    }
    match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed { items, .. }) => {
            assert_eq!(items.len(), 1, "listings never return empty pages");
        }
        other => panic!("a listing, not {}", describe(&other)),
    }
}

fn expiry(remote: &mut dyn ContractControl) {
    if !remote.caps().changes {
        return;
    }
    let cursor = match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed {
            cursor: Some(cursor),
            ..
        }) => cursor,
        other => panic!("a first-page cursor, not {}", describe(&other)),
    };
    remote.control_expire();
    assert!(
        matches!(
            remote.exec(&RemoteOp::Changes {
                since: Some(cursor),
                prefix: Prefix::F,
            }),
            Err(Fault::CursorExpired)
        ),
        "an expired cursor answers 410"
    );
    let cursor = match remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    }) {
        Ok(Reply::Listed {
            cursor: Some(cursor),
            ..
        }) => cursor,
        other => panic!("a fresh cursor, not {}", describe(&other)),
    };
    assert!(
        remote
            .exec(&RemoteOp::Changes {
                since: Some(cursor),
                prefix: Prefix::F,
            })
            .is_ok(),
        "a fresh listing clears the expiry"
    );
}

fn gone_markers(remote: &mut dyn ContractControl, sealer: &Sealer) {
    let caps = remote.caps();
    let (key, body) = sealer.file("contract/gone.md", b"doomed");
    put_version(remote, &key, Cond::IfNoneMatchAny, body);
    if remote.protects_live_keys() {
        assert!(
            !remote.control_server_delete(&key),
            "the live key is protected"
        );
        assert!(list_all(remote, Prefix::F).iter().any(|row| row.key == key));
        assert!(matches!(
            remote.exec(&RemoteOp::Get { key }),
            Ok(Reply::Object { .. })
        ));
        return;
    }
    assert!(remote.control_server_delete(&key), "the delete lands");
    assert!(
        !list_all(remote, Prefix::F).iter().any(|row| row.key == key),
        "listings omit the deleted key"
    );
    assert!(
        matches!(
            remote.exec(&RemoteOp::Get { key: key.clone() }),
            Err(Fault::NotFound)
        ),
        "GETs miss the deleted key"
    );
    if !caps.changes {
        return;
    }
    let feed = changes_all(remote, None);
    assert!(
        feed.iter()
            .any(|change| change == &Change::Gone(key.clone())),
        "the feed marks the deleted key gone"
    );
}

pub fn remote_contract_faults(remote: &mut dyn ContractControl) {
    let sealer = Sealer::new();
    short_pages(remote);
    empty_pages(remote);
    remote.control_page_len(1000);
    expiry(remote);
    gone_markers(remote, &sealer);
}
