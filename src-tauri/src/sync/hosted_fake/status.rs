use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::hosted::account::checkout_open_url;

use crate::sync::hosted::{FlowError, Notices, NoticesOut, meta, meta_sizes_ok, ticket};

use super::{FlowErr, Fx};

#[test]
fn hosted_ticket_and_429() {
    let Some(fx) = Fx::setup(serde_json::json!({
        "socketOpens": { "perHour": 1 },
    })) else {
        return;
    };
    let first = ticket(&fx.http, &fx.gov, fx.now, fx.token()).expect("the ticket mints");
    assert!(!first.expose().is_empty(), "the ticket is opaque text");
    assert_eq!(
        ticket(&fx.http, &fx.gov, fx.now, fx.token()).flow_err("past the budget waits"),
        FlowError::Transient,
        "past the socket budget the ticket waits"
    );
}

#[test]
fn hosted_notices_headers_byte_for_byte() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    fx.http.set_tap();
    let notices = Notices::new(&fx.http, &fx.gov);
    let etag = match notices.fetch(fx.now, None).expect("the file fetches") {
        NoticesOut::File(file, etag) => {
            assert_eq!(file.rev, "2026-11-02.0", "the default file's rev crosses");
            assert!(file.notices.is_empty(), "the default file is empty");
            etag.expect("the answer carries an ETag")
        }
        NoticesOut::NotModified => panic!("the first fetch reads"),
    };
    let later = kalem_sync_engine::model::Millis::from_u64(fx.now.as_u64() + 3_600_001);
    assert!(
        matches!(
            notices.fetch(later, Some(&etag)).expect("the poll answers"),
            NoticesOut::NotModified
        ),
        "the held ETag polls to 304"
    );
    let taps: Vec<_> = fx
        .http
        .take_tap()
        .into_iter()
        .filter(|t| t.path.contains("notices.json"))
        .collect();
    assert_eq!(taps.len(), 2, "two notices fetches went out");
    assert_eq!(
        taps[0].headers,
        vec![
            ("Accept".to_owned(), "application/json".to_owned()),
            ("User-Agent".to_owned(), "kalem".to_owned()),
        ],
        "the first fetch sends exactly two headers"
    );
    assert_eq!(
        taps[1].headers,
        vec![
            ("Accept".to_owned(), "application/json".to_owned()),
            ("User-Agent".to_owned(), "kalem".to_owned()),
            ("If-None-Match".to_owned(), etag),
        ],
        "the poll adds only If-None-Match"
    );
}

#[test]
fn hosted_meta_pin_and_426_recheck() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let viewed = meta(&fx.http, &fx.gov, fx.now).expect("meta answers");
    assert_eq!(viewed.contract, "0.15", "the contract pin holds");
    assert!(meta_sizes_ok(&viewed), "the sizes match the compiled ones");
    assert_eq!(viewed.api, 1, "the api version crosses");
    assert_eq!(
        viewed.notices_rev, "2026-11-02.0",
        "the notices rev crosses"
    );
    assert!(viewed.checkout, "the checkout shows");
    assert!(viewed.blocked_clients.is_empty(), "nobody is blocked");
    let mut changed = viewed.clone();
    changed.single_put_max = 1;
    assert!(
        !meta_sizes_ok(&changed),
        "a moved size trips the update rule"
    );
    crate::sync::hosted::signout(&fx.http, &fx.gov, fx.now, fx.token()).expect("sign-out lands");
    assert_eq!(
        crate::sync::hosted::account(&fx.http, &fx.gov, fx.now, fx.token()).flow_err("401 stops"),
        FlowError::Stopped(StopKind::Unauthorized),
        "the dead token stops"
    );
    meta(&fx.http, &fx.gov, fx.now).expect("meta goes under 401");
}

#[test]
fn hosted_meta_checkout_url() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let viewed = meta(&fx.http, &fx.gov, fx.now).expect("meta answers");
    assert!(viewed.checkout, "the checkout shows");
    assert_eq!(
        viewed.checkout_url.as_deref(),
        Some("https://kalem.ink/sync/checkout"),
        "the fake defaults to the production page while checkout is true"
    );
    let opened = checkout_open_url(
        viewed.checkout_url.as_deref().expect("a checkout page"),
        fx.account_id(),
        "2027-03-01",
    );
    assert_eq!(
        opened,
        format!(
            "https://kalem.ink/sync/checkout#account={}&codeUntil=2027-03-01",
            fx.account_id()
        ),
        "Subscribe opens the meta page with the fragment"
    );
    let Some(custom) = Fx::setup(serde_json::json!({
        "checkoutUrl": "https://sandbox.example/pay",
    })) else {
        return;
    };
    let viewed = meta(&custom.http, &custom.gov, custom.now).expect("meta answers");
    assert!(viewed.checkout, "the checkout still shows");
    assert_eq!(
        viewed.checkout_url.as_deref(),
        Some("https://sandbox.example/pay"),
        "the reset page crosses"
    );
    let opened = checkout_open_url(
        viewed.checkout_url.as_deref().expect("a checkout page"),
        custom.account_id(),
        "2027-03-01",
    );
    assert!(
        opened.starts_with("https://sandbox.example/pay#account="),
        "a staging build opens its own page, never the live one: {opened}"
    );
    let Some(plain) = Fx::setup(serde_json::json!({ "checkout": false })) else {
        return;
    };
    let viewed = meta(&plain.http, &plain.gov, plain.now).expect("meta answers");
    assert!(!viewed.checkout, "the checkout hides");
    assert_eq!(viewed.checkout_url, None, "null exactly when false");
}
