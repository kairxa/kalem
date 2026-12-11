use super::*;

#[test]
fn challenge_open_opens_the_held_reply_as_given() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/challenge") => {
            Answer::json(201, &challenge_json_https(&id('c'), "127.0.0.1"))
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_opener(open);
    let (_handle, lane) = rig.start();
    let err = lane
        .call(Req::ChallengeOpen)
        .err()
        .expect("invalid with none held");
    assert_eq!(err.kind, ErrorKind::Invalid);
    lane.call(Req::SignupStart).expect("the start answers");
    let out = lane.call(Req::ChallengeOpen).expect("the open answers");
    assert!(matches!(out, Reply::ChallengeOpen(SyncOpen::Opened)));
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        [format!("https://127.0.0.1/challenge#{}", id('c'))],
        "the server's URL, byte for byte"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_foreign_challenge_url_is_never_opened() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/challenge") => {
            Answer::json(201, &challenge_json_https(&id('c'), "evil.example"))
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_opener(open);
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let out = lane.call(Req::ChallengeOpen).expect("the open answers");
    assert!(matches!(out, Reply::ChallengeOpen(SyncOpen::Refused)));
    assert!(opened.lock().unwrap().is_empty(), "nothing opened");
    rig.rig.host.slot.shutdown();
}

#[test]
fn a_challenge_open_reports_a_browser_that_did_not_open() {
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/challenge") => {
            Answer::json(201, &challenge_json_https(&id('c'), "127.0.0.1"))
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_opener(Arc::new(|_| Err("the browser didn't open".into())));
    let (_handle, lane) = rig.start();
    lane.call(Req::SignupStart).expect("the start answers");
    let out = lane.call(Req::ChallengeOpen).expect("the open answers");
    assert!(matches!(out, Reply::ChallengeOpen(SyncOpen::Refused)));
    rig.rig.host.slot.shutdown();
}

#[test]
fn the_portal_url_is_not_kept() {
    let calls = Arc::new(Mutex::new(0usize));
    let (open, opened) = recorder();
    let rig = lane_rig({
        let calls = Arc::clone(&calls);
        move |seen| match (seen.method.as_str(), seen.path.as_str()) {
            ("POST", "/v1/billing/portal") => {
                let mut calls = calls.lock().unwrap();
                *calls += 1;
                if *calls <= 2 {
                    Answer::json(
                        200,
                        r#"{"url":"https://billing.provider.example/pay?session=s"}"#,
                    )
                } else {
                    Answer::json(404, r#"{"error":"no_customer"}"#)
                }
            }
            _ => panic!("unexpected {} {}", seen.method, seen.path),
        }
    })
    .with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    for _ in 0..2 {
        let out = lane.call(Req::PortalOpen).expect("the open answers");
        assert!(matches!(out, Reply::PortalOpen(SyncOpen::Opened)));
    }
    assert_eq!(*calls.lock().unwrap(), 2, "each open fetches");
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        [
            "https://billing.provider.example/pay?session=s".to_owned(),
            "https://billing.provider.example/pay?session=s".to_owned()
        ]
    );
    let out = lane.call(Req::PortalOpen).expect("the open answers");
    assert!(matches!(out, Reply::PortalOpen(SyncOpen::NoCustomer)));
    assert_eq!(
        opened.lock().unwrap().len(),
        2,
        "no open without a customer"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn portal_open_refuses_a_dirty_url() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("POST", "/v1/billing/portal") => Answer::json(
            200,
            r#"{"url":"https://billing.provider.example@evil.example/"}"#,
        ),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::PortalOpen).expect("the open answers");
    assert!(matches!(out, Reply::PortalOpen(SyncOpen::Refused)));
    assert!(opened.lock().unwrap().is_empty(), "nothing opened");
    rig.rig.host.slot.shutdown();
}

#[test]
fn portal_open_without_a_readable_keychain_answers_unavailable() {
    let (open, opened) = recorder();
    let mut rig =
        lane_rig(|seen| panic!("nothing is sent: {} {}", seen.method, seen.path)).with_opener(open);
    rig.seed(w::ACCOUNT);
    rig.lane_secrets = Some(Arc::new(FailRead));
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::PortalOpen).expect("the open answers");
    assert!(matches!(out, Reply::PortalOpen(SyncOpen::KeysUnavailable)));
    assert!(opened.lock().unwrap().is_empty(), "nothing opened");
    assert!(rig.stub.seen().is_empty(), "nothing was sent");
    rig.rig.host.slot.shutdown();
}

#[test]
fn checkout_open_offers_only_where_the_build_points_at_production() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_checkout()
    .with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::CheckoutOpen).expect("the open answers");
    assert!(matches!(out, Reply::CheckoutOpen(SyncOpen::Opened)));
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        [format!(
            "https://kalem.ink/sync/checkout#account={}&codeUntil=2027-01-15",
            w::ACCOUNT
        )],
        "today's UTC day with no stamped view"
    );
    assert_eq!(
        rig.stub
            .seen()
            .iter()
            .filter(|seen| seen.path == "/v1/meta")
            .count(),
        1,
        "one meta fetch"
    );
    rig.rig.host.slot.shutdown();
    let (open, opened) = recorder();
    let rig =
        lane_rig(|seen| panic!("nothing is sent: {} {}", seen.method, seen.path)).with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::CheckoutOpen).expect("the open answers");
    assert!(matches!(out, Reply::CheckoutOpen(SyncOpen::Refused)));
    assert!(opened.lock().unwrap().is_empty(), "nothing opened");
    assert!(rig.stub.seen().is_empty(), "no request without the flag");
    rig.rig.host.slot.shutdown();
}

#[test]
fn checkout_in_the_account_view_stays_off_on_the_other_door() {
    for offered in [false, true] {
        let rig = lane_rig(|seen| match seen.path.as_str() {
            "/v1/account" => Answer::json(200, &account_json()),
            "/v1/meta" => Answer::json(200, &meta_json()),
            _ => panic!("unexpected {}", seen.path),
        });
        let rig = if offered { rig.with_checkout() } else { rig };
        rig.seed(w::ACCOUNT);
        let (_handle, lane) = rig.start();
        let Reply::Account(answer) = lane.call(Req::Account).expect("the account answers") else {
            panic!("the account answers");
        };
        assert!(answer.unavailable.is_none());
        assert_eq!(
            answer.view.expect("the account view stands").checkout,
            offered
        );
        assert!(
            rig.stub
                .seen()
                .iter()
                .any(|request| request.path == "/v1/meta")
        );
        rig.rig.host.slot.shutdown();
    }
}

#[test]
fn checkout_open_hides_and_pins_its_page() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json_with("2027-01-05.1", false, None)),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_checkout()
    .with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::CheckoutOpen).expect("the open answers");
    assert!(matches!(out, Reply::CheckoutOpen(SyncOpen::Hidden)));
    assert!(opened.lock().unwrap().is_empty(), "nothing opened");
    rig.rig.host.slot.shutdown();
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(
            200,
            &meta_json_with(
                "2027-01-05.1",
                true,
                Some("https://checkout.staging.example/x"),
            ),
        ),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_checkout()
    .with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    let out = lane.call(Req::CheckoutOpen).expect("the open answers");
    assert!(matches!(out, Reply::CheckoutOpen(SyncOpen::Refused)));
    assert!(opened.lock().unwrap().is_empty(), "nothing opened");
    rig.rig.host.slot.shutdown();
}

#[test]
fn checkout_open_appends_the_code_months_day() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/account") => Answer::json(
            200,
            &account_json_for(&id('q'))
                .replace(r#""codeUntil":null"#, r#""codeUntil":1801440000000"#),
        ),
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_checkout()
    .with_opener(open);
    rig.seed(&id('q'));
    let (_handle, lane) = rig.start();
    lane.call(Req::Account).expect("the account answers");
    let out = lane.call(Req::CheckoutOpen).expect("the open answers");
    assert!(matches!(out, Reply::CheckoutOpen(SyncOpen::Opened)));
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        [format!(
            "https://kalem.ink/sync/checkout#account={}&codeUntil=2027-02-01",
            id('q')
        )],
        "the code-months day, not today"
    );
    rig.rig.host.slot.shutdown();
}

#[test]
fn notice_open_opens_the_cached_link() {
    let (open, opened) = recorder();
    let rig = lane_rig(|seen| match (seen.method.as_str(), seen.path.as_str()) {
        ("GET", "/v1/meta") => Answer::json(200, &meta_json()),
        ("GET", "/v1/notices.json") => {
            Answer::json(200, &notices_json("2027-01-05.1")).header("ETag", "\"e1\"")
        }
        _ => panic!("unexpected {} {}", seen.method, seen.path),
    })
    .with_opener(open);
    rig.seed(w::ACCOUNT);
    let (_handle, lane) = rig.start();
    lane.call(Req::Notices).expect("the notices answer");
    let out = lane
        .call(Req::NoticeOpen {
            id: "n-price".into(),
        })
        .expect("the open answers");
    assert!(matches!(out, Reply::NoticeOpen(SyncOpen::Opened)));
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        ["https://kalem.ink/prices".to_owned()],
        "the cached link, byte for byte"
    );
    for id in ["n-shutdown", "n-nowhere"] {
        let out = lane
            .call(Req::NoticeOpen { id: id.into() })
            .expect("the open answers");
        assert!(
            matches!(out, Reply::NoticeOpen(SyncOpen::Unknown)),
            "no link under {id}"
        );
    }
    assert_eq!(opened.lock().unwrap().len(), 1, "nothing else opened");
    rig.rig.host.slot.shutdown();
}
