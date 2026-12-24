use super::*;
use crate::crypto::unicode::LoginKind;

const ID_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";

const ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

const META: &str = r#"{"api":1,"contract":"0.13","minClient":"0.2.0","blockedClients":[],"kdfFloor":{"m":65536,"t":3,"p":4},"limits":{"trial":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"paid":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"singlePutMax":67108864,"partSize":16777216,"notices":"2027-01-05.1","checkout":true,"checkoutUrl":"https://kalem.ink/sync/checkout"}"#;

const NOTICES: &str = r#"{"v":1,"rev":"2027-01-05.1","notices":[{"id":"2027-01-terms","kind":"terms","severity":"change","publishedOn":"2027-01-05","effectiveOn":"2027-02-06","title":{"en":"New terms from 6 February 2027","id":"Ketentuan baru mulai 6 Februari 2027"},"body":{"en":"Terms change.","id":"Ketentuan berubah."},"link":"https://kalem.ink/terms/next/"},{"id":"2027-01-feat","kind":"feature","severity":"info","publishedOn":"2027-01-05","effectiveOn":"2027-01-05","title":{"en":"Faster sync","id":"Sinkronisasi lebih cepat"},"body":{"en":"Sync is faster.","id":"Sinkronisasi lebih cepat."},"link":null}]}"#;

fn res(status: u16, body: &str) -> Response {
    Response::new(status, Vec::new(), body.as_bytes().to_vec())
}

#[test]
fn parse_meta_reads_every_field() {
    let meta = parse_meta(&res(200, META)).expect("the 200 parses");
    assert_eq!(meta.api, 1);
    assert_eq!(meta.contract, "0.13");
    assert_eq!(meta.min_client, "0.2.0");
    assert!(meta.blocked_clients.is_empty());
    assert_eq!(
        meta.kdf_floor,
        KdfParams {
            m: 65_536,
            t: 3,
            p: 4
        }
    );
    assert_eq!(meta.limits.trial.days, Some(14));
    assert_eq!(meta.limits.trial.storage, 100_000_000);
    assert_eq!(meta.limits.trial.devices, 3);
    assert_eq!(meta.limits.trial.object_max, 5_066_813);
    assert_eq!(meta.limits.trial.download_per_stored, 3.0);
    assert_eq!(meta.limits.paid.days, None);
    assert_eq!(meta.limits.paid.storage, 5_000_000_000);
    assert_eq!(meta.limits.paid.devices, 10);
    assert_eq!(meta.limits.paid.object_max, 200_114_413);
    assert_eq!(meta.limits.paid.download_per_stored, 4.0);
    assert_eq!(meta.single_put_max, 67_108_864);
    assert_eq!(meta.part_size, 16_777_216);
    assert_eq!(meta.notices_rev, "2027-01-05.1");
    assert!(meta.checkout);
    assert_eq!(
        meta.checkout_url.as_deref(),
        Some("https://kalem.ink/sync/checkout")
    );
}

#[test]
fn parse_meta_carries_raw_values() {
    let body = META
        .replace(r#""contract":"0.13""#, r#""contract":"0.9""#)
        .replace(r#""singlePutMax":67108864"#, r#""singlePutMax":1"#)
        .replace(r#""partSize":16777216"#, r#""partSize":1"#)
        .replace(r#""api":1"#, r#""api":2"#)
        .replace(r#""checkout":true"#, r#""checkout":false"#)
        .replace(r#""blockedClients":[]"#, r#""blockedClients":["0.1.9"]"#);
    let meta = parse_meta(&res(200, &body)).expect("raw values carry");
    assert_eq!(meta.contract, "0.9");
    assert_eq!(meta.single_put_max, 1);
    assert_eq!(meta.part_size, 1);
    assert_eq!(meta.api, 2);
    assert!(!meta.checkout);
    assert_eq!(meta.checkout_url, None);
    assert_eq!(meta.blocked_clients, vec!["0.1.9".to_owned()]);
}

#[test]
fn parse_meta_checkout_url_pairing() {
    let meta = parse_meta(&res(200, META)).expect("the 200 parses");
    assert_eq!(
        meta.checkout_url.as_deref(),
        Some("https://kalem.ink/sync/checkout")
    );
    for url in [
        "https://sandbox.example/checkout",
        "https://kalem.ink",
        "https://kalem.ink:443/sync/checkout",
        "https://kalem.ink/sync/checkout/",
    ] {
        let body = META.replace(
            r#""checkoutUrl":"https://kalem.ink/sync/checkout""#,
            &format!(r#""checkoutUrl":"{url}""#),
        );
        let meta = parse_meta(&res(200, &body)).expect("a plain URL carries");
        assert_eq!(meta.checkout_url.as_deref(), Some(url), "{url} carries");
    }
    let null = META.replace(
        r#""checkoutUrl":"https://kalem.ink/sync/checkout""#,
        r#""checkoutUrl":null"#,
    );
    let meta = parse_meta(&res(200, &null)).expect("null parses");
    assert!(meta.checkout);
    assert_eq!(meta.checkout_url, None, "null is no checkout");
    for url in [
        "http://kalem.ink/sync/checkout",
        "https://kalem.ink/sync/checkout?x=1",
        "https://kalem.ink/sync/checkout#x",
        "https://kalem.ink/sync/check out",
        "https://user@kalem.ink/sync/checkout",
        "https:///sync/checkout",
        "https://",
        "",
        "not a url",
    ] {
        let body = META.replace(
            r#""checkoutUrl":"https://kalem.ink/sync/checkout""#,
            &format!(r#""checkoutUrl":"{url}""#),
        );
        let meta = parse_meta(&res(200, &body)).expect("a bad URL parses");
        assert_eq!(meta.checkout_url, None, "{url:?} is no checkout");
    }
    let long = format!("https://kalem.ink/{}", "p".repeat(2048));
    let body = META.replace(
        r#""checkoutUrl":"https://kalem.ink/sync/checkout""#,
        &format!(r#""checkoutUrl":"{long}""#),
    );
    let meta = parse_meta(&res(200, &body)).expect("a long URL parses");
    assert_eq!(meta.checkout_url, None, "a long URL is no checkout");
    let body = META.replace(r#""checkout":true"#, r#""checkout":false"#);
    let meta = parse_meta(&res(200, &body)).expect("false parses");
    assert_eq!(meta.checkout_url, None, "false is no checkout");
}

#[test]
fn checkout_open_url_appends_the_fragment() {
    assert_eq!(
        checkout_open_url(
            "https://kalem.ink/sync/checkout",
            "aaaaaaaaaaaaaaaaaaaaaaaaaa",
            "2027-03-01"
        ),
        "https://kalem.ink/sync/checkout#account=aaaaaaaaaaaaaaaaaaaaaaaaaa&codeUntil=2027-03-01"
    );
    assert_eq!(
        checkout_open_url(
            "https://sandbox.example/pay",
            "bbbbbbbbbbbbbbbbbbbbbbbbba",
            "2027-01-05"
        ),
        "https://sandbox.example/pay#account=bbbbbbbbbbbbbbbbbbbbbbbbba&codeUntil=2027-01-05"
    );
}

#[test]
fn parse_meta_refuses_misshapen_bodies() {
    for body in [
        "oops".to_owned(),
        META.replace(r#""contract":"0.13","#, ""),
        META.replace(r#""checkout":true"#, r#""checkout":"yes""#),
        META.replace(
            r#""checkoutUrl":"https://kalem.ink/sync/checkout""#,
            r#""checkoutUrl":7"#,
        ),
        META.replace(r#""blockedClients":[]"#, r#""blockedClients":[7]"#),
        META.replace(
            r#""kdfFloor":{"m":65536,"t":3,"p":4}"#,
            r#""kdfFloor":{"m":65536,"t":3,"p":4294967296}"#,
        ),
        META.replace(r#""trial":{"days":14"#, r#""trial":{"days":"14""#),
        META.replace(r#""notices":"2027-01-05.1""#, r#""notices":7"#),
    ] {
        assert!(
            matches!(parse_meta(&res(200, &body)), Err(HostedError::Refused(200))),
            "{body:?} refuses"
        );
    }
    let missing = META.replace(r#","checkoutUrl":"https://kalem.ink/sync/checkout""#, "");
    assert!(
        matches!(
            parse_meta(&res(200, &missing)),
            Err(HostedError::Refused(200))
        ),
        "a missing checkoutUrl refuses"
    );
}

#[test]
fn parse_account_reads_trial() {
    let account = parse_account(&res(200, ACCOUNT)).expect("the 200 parses");
    assert_eq!(account.id, ID_A);
    assert_eq!(account.login_kind, LoginKind::Username);
    assert_eq!(account.state, AccountState::Trial);
    assert_eq!(account.trial_until.as_u64(), 1_793_500_000_000);
    assert_eq!(account.paid_until, None);
    assert_eq!(account.code_until, None);
    assert_eq!(account.delete_on.as_u64(), 1_794_709_600_000);
    assert_eq!(account.notice, None);
    assert!(account.paused.is_empty());
}

#[test]
fn parse_account_reads_active() {
    let body = ACCOUNT
        .replace(r#""loginKind":"username""#, r#""loginKind":"number""#)
        .replace(r#""state":"trial""#, r#""state":"active""#)
        .replace(r#""paidUntil":null"#, r#""paidUntil":1796112000000"#)
        .replace(r#""codeUntil":null"#, r#""codeUntil":1794000000000"#);
    let account = parse_account(&res(200, &body)).expect("the 200 parses");
    assert_eq!(account.login_kind, LoginKind::Number);
    assert_eq!(account.state, AccountState::Active);
    assert_eq!(
        account.paid_until.map(|at| at.as_u64()),
        Some(1_796_112_000_000)
    );
    assert_eq!(
        account.code_until.map(|at| at.as_u64()),
        Some(1_794_000_000_000)
    );
}

#[test]
fn parse_account_reads_read_only_and_none() {
    for (word, state) in [
        ("read_only", AccountState::ReadOnly),
        ("none", AccountState::None),
    ] {
        let body = ACCOUNT.replace(r#""state":"trial""#, &format!(r#""state":"{word}""#));
        let account = parse_account(&res(200, &body)).expect("the state parses");
        assert_eq!(account.state, state);
    }
}

#[test]
fn parse_account_refuses_bad_state_and_kind() {
    for body in [
        ACCOUNT.replace(r#""state":"trial""#, r#""state":"lapsed""#),
        ACCOUNT.replace(r#""state":"trial""#, r#""state":"TRIAL""#),
        ACCOUNT.replace(r#""loginKind":"username""#, r#""loginKind":"email""#),
    ] {
        assert!(
            matches!(
                parse_account(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn parse_account_reads_every_notice_code() {
    for (code, act_by, want) in [
        (
            "breach_warning",
            r#""actBy":"2027-02-06""#,
            NoticeCode::BreachWarning,
        ),
        ("heavy_use", r#""actBy":"2027-02-06""#, NoticeCode::HeavyUse),
        ("held", r#""actBy":null"#, NoticeCode::Held),
        (
            "renewal_refund",
            r#""actBy":null"#,
            NoticeCode::RenewalRefund,
        ),
        (
            "sweep_alert",
            r#""actBy":null"#,
            NoticeCode::Other("sweep_alert".to_owned()),
        ),
    ] {
        let notice = format!(r#""notice":{{"code":"{code}","day":"2027-01-05",{act_by}}}"#);
        let body = ACCOUNT.replace(r#""notice":null"#, &notice);
        let account = parse_account(&res(200, &body)).expect("the notice parses");
        let notice = account.notice.expect("a notice");
        assert_eq!(notice.code, want);
        assert_eq!(notice.day, "2027-01-05");
        if code == "breach_warning" || code == "heavy_use" {
            assert_eq!(notice.act_by.as_deref(), Some("2027-02-06"));
        } else {
            assert_eq!(notice.act_by, None);
        }
    }
}

#[test]
fn parse_account_reads_pauses() {
    let body = ACCOUNT.replace(
        r#""paused":[]"#,
        r#""paused":[{"scope":"writes","until":1793500000000},{"scope":"reads","until":1793500010000}]"#,
    );
    let account = parse_account(&res(200, &body)).expect("the pauses parse");
    assert_eq!(
        account.paused,
        vec![
            Pause {
                scope: PauseScope::Writes,
                until: Millis::from_u64(1_793_500_000_000),
            },
            Pause {
                scope: PauseScope::Reads,
                until: Millis::from_u64(1_793_500_010_000),
            },
        ]
    );
    for scope in ["file", "large", "WRITES"] {
        let body = ACCOUNT.replace(
            r#""paused":[]"#,
            &format!(r#""paused":[{{"scope":"{scope}","until":1}}]"#),
        );
        assert!(
            matches!(
                parse_account(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "scope {scope} refuses"
        );
    }
}

#[test]
fn parse_account_reads_limits_and_usage() {
    let account = parse_account(&res(200, ACCOUNT)).expect("the 200 parses");
    assert_eq!(
        account.limits,
        Limits {
            days: Some(14),
            storage: 100_000_000,
            devices: 3,
            file_max: 5_000_000,
            object_max: 5_066_813,
            objects: 20_000,
            vaults: 100,
            download_floor: 300_000_000,
            download_per_stored: 3.0,
        }
    );
    assert_eq!(
        account.usage,
        Usage {
            bytes: 0,
            held: 0,
            objects: 0,
            vaults: 0,
            devices: 1,
            downloaded_today: 0,
            download_budget: 300_000_000,
        }
    );
    let body = ACCOUNT.replace(r#""downloadPerStored":3"#, r#""downloadPerStored":2.5"#);
    let account = parse_account(&res(200, &body)).expect("a fractional rate parses");
    assert_eq!(account.limits.download_per_stored, 2.5);
}

#[test]
fn parse_account_refuses_misshapen_bodies() {
    for body in [
        "oops".to_owned(),
        ACCOUNT.replace(r#""id":"aaaaaaaaaaaaaaaaaaaaaaaaaa""#, r#""id":"nope""#),
        ACCOUNT.replace(r#""trialUntil":1793500000000"#, r#""paidUntil":null"#),
        ACCOUNT.replace(
            r#""notice":null"#,
            r#""notice":{"code":"held","day":"yesterday","actBy":null}"#,
        ),
        ACCOUNT.replace(
            r#""notice":null"#,
            r#""notice":{"code":"","day":"2027-01-05","actBy":null}"#,
        ),
        ACCOUNT.replace(r#""paused":[]"#, r#""paused":[{"scope":"writes"}]"#),
        ACCOUNT.replace(r#""storage":100000000"#, r#""storage":-1"#),
        ACCOUNT.replace(r#""downloadPerStored":3"#, r#""downloadPerStored":"three""#),
        ACCOUNT.replace(r#""held":0"#, r#""held":"x""#),
    ] {
        assert!(
            matches!(
                parse_account(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn account_from_text_reads_nested() {
    let nested = ACCOUNT.replace(r#""state":"trial""#, r#""state":"trial","next":{"x":1}"#);
    let account = account_from_text(&nested).expect("nested parses");
    assert_eq!(account.id, ID_A);
    assert_eq!(account.state, AccountState::Trial);
    assert!(account_from_text("oops").is_none());
    assert!(account_from_text("[1]").is_none());
}

#[test]
fn parse_notices_reads_file() {
    let file = parse_notices(&res(200, NOTICES)).expect("the 200 parses");
    assert_eq!(file.rev, "2027-01-05.1");
    assert_eq!(file.notices.len(), 2);
    let first = &file.notices[0];
    assert_eq!(first.id, "2027-01-terms");
    assert_eq!(first.kind, NoticeKind::Terms);
    assert_eq!(first.severity, Severity::Change);
    assert_eq!(first.published_on, "2027-01-05");
    assert_eq!(first.effective_on, "2027-02-06");
    assert_eq!(first.title_en, "New terms from 6 February 2027");
    assert_eq!(first.title_id, "Ketentuan baru mulai 6 Februari 2027");
    assert_eq!(first.body_en, "Terms change.");
    assert_eq!(first.body_id, "Ketentuan berubah.");
    assert_eq!(first.link.as_deref(), Some("https://kalem.ink/terms/next/"));
    assert_eq!(file.notices[1].severity, Severity::Info);
    assert_eq!(file.notices[1].link, None);
}

#[test]
fn parse_notices_maps_unknown_kind_and_severity() {
    let body = NOTICES
        .replace(r#""kind":"terms""#, r#""kind":"recall""#)
        .replace(r#""severity":"change""#, r#""severity":"banner""#);
    let file = parse_notices(&res(200, &body)).expect("unknowns map");
    assert_eq!(file.notices[0].kind, NoticeKind::Other);
    assert_eq!(file.notices[0].severity, Severity::Change);
    for (word, kind) in [
        ("limits", NoticeKind::Limits),
        ("price", NoticeKind::Price),
        ("terms", NoticeKind::Terms),
        ("collection", NoticeKind::Collection),
        ("feature", NoticeKind::Feature),
        ("shutdown", NoticeKind::Shutdown),
        ("other", NoticeKind::Other),
    ] {
        let body = NOTICES.replace(r#""kind":"terms""#, &format!(r#""kind":"{word}""#));
        let file = parse_notices(&res(200, &body)).expect("the kind parses");
        assert_eq!(file.notices[0].kind, kind);
    }
    for (word, severity) in [
        ("info", Severity::Info),
        ("change", Severity::Change),
        ("urgent", Severity::Urgent),
    ] {
        let body = NOTICES.replace(r#""severity":"change""#, &format!(r#""severity":"{word}""#));
        let file = parse_notices(&res(200, &body)).expect("the severity parses");
        assert_eq!(file.notices[0].severity, severity);
    }
}

#[test]
fn parse_notices_refuses_misshapen_files() {
    for body in [
        "oops".to_owned(),
        NOTICES.replace(r#""v":1"#, r#""v":2"#),
        NOTICES.replace(r#""v":1"#, r#""v":0"#),
        NOTICES.replace(r#""rev":"2027-01-05.1""#, r#""rev":"""#),
        NOTICES.replace(r#""publishedOn":"2027-01-05""#, r#""publishedOn":"soon""#),
        NOTICES.replace(
            r#""link":"https://kalem.ink/terms/next/""#,
            r#""link":"http://kalem.ink/terms/next/""#,
        ),
        NOTICES.replace(
            r#""link":"https://kalem.ink/terms/next/""#,
            r#""link":"https://evil.example/x""#,
        ),
        NOTICES.replace(
            r#""title":{"en":"New terms from 6 February 2027","id":"Ketentuan baru mulai 6 Februari 2027"}"#,
            r#""title":{"en":"New terms from 6 February 2027"}"#,
        ),
    ] {
        assert!(
            matches!(
                parse_notices(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn parse_ticket_reads_opaque() {
    let ticket = parse_ticket(&res(200, r#"{"ticket":"sealed-live-1"}"#)).expect("the 200 parses");
    assert_eq!(ticket.expose(), "sealed-live-1");
    for body in [r#"{"ticket":""}"#, r#"{}"#, "oops"] {
        assert!(
            matches!(
                parse_ticket(&res(200, body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn parse_publish_assertion_validates_strictly_and_zeroizes() {
    let mut ok_res = res(
        200,
        r#"{"assertion":"kpa_secret_123","expiresAt":1793500060000,"extra":true}"#,
    );
    let parsed = parse_publish_assertion(&ok_res).expect("valid assertion parses");
    assert_eq!(parsed.expose(), "kpa_secret_123");
    ok_res.zeroize_body();
    assert!(ok_res.body().iter().all(|&b| b == 0));

    let moved = parsed.into_zeroizing();
    assert_eq!(moved.as_str(), "kpa_secret_123");

    for bad in [
        r#"{"assertion":"","expiresAt":1793500060000}"#,
        r#"{"assertion":"abc"}"#,
        r#"{"expiresAt":1793500060000}"#,
        r#"{"assertion":"a","assertion":"b","expiresAt":1793500060000}"#,
        r#"{"assertion":"a","expiresAt":1,"expiresAt":2}"#,
        r#"{"assertion":"a","expiresAt":1.5}"#,
        r#"{"assertion":"a","expiresAt":1e3}"#,
        r#"{"assertion":"a","expiresAt":"1793500060000"}"#,
        r#"{"assertion":"a","expiresAt":-1}"#,
        r#"{"assertion":"a","expiresAt":9007199254740992}"#,
        r#"{"assertion":"a","expiresAt":01}"#,
        r#"{"assertion":"a","expiresAt":10} trailing"#,
        r#"[]"#,
        "oops",
    ] {
        assert!(
            matches!(
                parse_publish_assertion(&res(200, bad)),
                Err(HostedError::Refused(200))
            ),
            "{bad:?} must refuse"
        );
    }
}

#[test]
fn account_errors_carry_no_ids() {
    let bodies = [
        ACCOUNT.replace(r#""state":"trial""#, r#""state":"lapsed""#),
        META.replace(r#""checkout":true"#, r#""checkout":"yes""#),
        NOTICES.replace(r#""v":1"#, r#""v":2"#),
    ];
    for body in &bodies {
        let err = parse_account(&res(200, body)).expect_err("refused");
        let rendering = format!("{err}");
        assert!(!rendering.contains(ID_A), "{rendering:?} leaks the ID");
    }
    let err = parse_meta(&res(200, &bodies[1])).expect_err("refused");
    assert!(!format!("{err}").contains("0.2.0"));
    let err = parse_notices(&res(200, &bodies[2])).expect_err("refused");
    assert!(!format!("{err}").contains("2027-01-05.1"));
}
