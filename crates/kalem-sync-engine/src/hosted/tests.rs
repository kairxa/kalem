use super::*;

fn key(text: &str) -> Key {
    Key::parse(text).expect("test key parses")
}

fn res(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Response {
    Response::new(
        status,
        headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body.to_vec(),
    )
}

fn json(status: u16, body: &str) -> Response {
    res(status, &[], body.as_bytes())
}

fn err(status: u16, code: &str) -> Response {
    json(status, &format!(r#"{{"error":{code:?}}}"#))
}

#[test]
fn methods_spell_their_words() {
    assert_eq!(Method::Get.as_str(), "GET");
    assert_eq!(Method::Post.as_str(), "POST");
    assert_eq!(Method::Put.as_str(), "PUT");
    assert_eq!(Method::Delete.as_str(), "DELETE");
    assert_eq!(Method::Patch.as_str(), "PATCH");
}

#[test]
fn request_builds_method_path_headers_and_body() {
    let req = Request::new(Method::Get, "/v1/meta".to_owned())
        .header("Kalem-Client", "kalem/0.2.0 (linux)".to_owned())
        .header("Accept", "application/json".to_owned());
    assert_eq!(req.method(), Method::Get);
    assert_eq!(req.path(), "/v1/meta");
    assert_eq!(
        req.headers(),
        &[
            ("Kalem-Client".to_owned(), "kalem/0.2.0 (linux)".to_owned()),
            ("Accept".to_owned(), "application/json".to_owned()),
        ]
    );
    assert_eq!(req.body(), &RequestBody::None);
}

#[test]
fn request_bodies_are_json_or_bytes_or_none() {
    let definite = Request::new(Method::Post, "/v1/auth/params".to_owned())
        .json(r#"{"login":"ada"}"#.to_owned());
    assert_eq!(
        definite.body(),
        &RequestBody::Json(r#"{"login":"ada"}"#.to_owned())
    );
    let raw = Request::new(Method::Put, "/v1/vaults/v/o/f/k".to_owned()).bytes(vec![1, 2, 3]);
    assert_eq!(raw.body(), &RequestBody::Bytes(vec![1, 2, 3]));
}

#[test]
fn response_header_lookup_ignores_case() {
    let response = res(200, &[("etag", "\"1043\""), ("KALEM-PARTS", "1")], b"");
    assert_eq!(response.header("ETag"), Some("\"1043\""));
    assert_eq!(response.header("etag"), Some("\"1043\""));
    assert_eq!(response.header("kalem-parts"), Some("1"));
    assert_eq!(response.header("Kalem-Hash"), None);
    assert_eq!(response.status(), 200);
    assert_eq!(response.body(), b"");
}

#[test]
fn platform_words_are_the_six() {
    assert_eq!(Platform::Windows.as_str(), "windows");
    assert_eq!(Platform::MacOs.as_str(), "macos");
    assert_eq!(Platform::Linux.as_str(), "linux");
    assert_eq!(Platform::Android.as_str(), "android");
    assert_eq!(Platform::Ios.as_str(), "ios");
    assert_eq!(Platform::Web.as_str(), "web");
}

#[test]
fn kalem_client_spelling() {
    assert_eq!(
        kalem_client("0.2.0", Platform::Linux),
        "kalem/0.2.0 (linux)"
    );
    assert_eq!(
        kalem_client("0.2.0-alpha.2", Platform::MacOs),
        "kalem/0.2.0-alpha.2 (macos)"
    );
    assert_eq!(
        kalem_client("1.10.3", Platform::Android),
        "kalem/1.10.3 (android)"
    );
}

#[test]
fn etag_quotes_versions() {
    let version = Version::new("1043".to_owned());
    assert_eq!(quote_etag(&version), "\"1043\"");
}

#[test]
fn unquote_accepts_strictly_quoted_tags() {
    let version = unquote_etag("\"1043\"").expect("quoted tag parses");
    assert_eq!(version.as_str(), "1043");
    let version = Version::new("1043".to_owned());
    assert_eq!(unquote_etag(&quote_etag(&version)).as_ref(), Some(&version));
}

#[test]
fn unquote_refuses_bare_weak_and_empty_tags() {
    for bad in [
        "1043",
        "",
        "\"\"",
        "W/\"1043\"",
        "\"1043",
        "1043\"",
        "\"10\"43\"",
        "*",
    ] {
        assert_eq!(unquote_etag(bad), None, "{bad:?}");
    }
}

#[test]
fn json_versions_stay_bare() {
    let body = format!(
        r#"{{"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa","version":"1043","size":19,"hash":"{}","parts":1,"modified":1793500000000}}"#,
        "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28"
    );
    let map = strict::object(body.as_bytes()).expect("test JSON parses");
    let listed = object_info(&map).expect("bare version parses");
    assert_eq!(listed.version.as_str(), "1043");
    assert_eq!(unquote_etag("1043"), None);
}

#[test]
fn scope_words_are_the_four() {
    assert_eq!(BudgetScope::Writes.as_str(), "writes");
    assert_eq!(BudgetScope::Reads.as_str(), "reads");
    assert_eq!(BudgetScope::File.as_str(), "file");
    assert_eq!(BudgetScope::Large.as_str(), "large");
}

#[test]
fn hex256_parses_lowercase_digits() {
    let bytes = parse_hex256("6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28")
        .expect("lowercase hex parses");
    assert_eq!(bytes[0], 0x6d);
    assert_eq!(bytes[31], 0x28);
}

#[test]
fn hex256_refuses_anything_else() {
    let good = "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28";
    let upper = good.to_uppercase();
    let wrong_digits = "z".repeat(64);
    for bad in [
        upper.as_str(),
        &good[..63],
        &format!("{good}00"),
        "",
        wrong_digits.as_str(),
    ] {
        assert_eq!(parse_hex256(bad), None, "{bad:?}");
    }
}

#[test]
fn parse_id_accepts_one_spelling() {
    assert_eq!(
        parse_id("aaaaaaaaaaaaaaaaaaaaaaaaaa").as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
        parse_id("bbbbbbbbbbbbbbbbbbbbbbbbba").as_deref(),
        Some("bbbbbbbbbbbbbbbbbbbbbbbbba")
    );
    for bad in [
        "",
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "AAAAAAAAAAAAAAAAAAAAAAAAAA",
        "aaaaaaaaaaaaaaaaaaaaaaaaa!",
        "aaaaaaaaaaaaaaaaaaaaaaaaab",
        "aaaaaaaaaaaaaaaaaaaaaaaaa=",
    ] {
        assert_eq!(parse_id(bad), None, "{bad:?}");
    }
}

#[test]
fn parse_day_accepts_days() {
    assert_eq!(parse_day("2027-01-05").as_deref(), Some("2027-01-05"));
    for bad in [
        "",
        "2027-1-5",
        "2027/01/05",
        "2027-01-05x",
        "2027-01-0",
        "202-01-05",
        "2027-0a-05",
        " 2027-01-05",
    ] {
        assert_eq!(parse_day(bad), None, "{bad:?}");
    }
}

#[test]
fn retry_after_reads_delay_seconds() {
    let response = res(429, &[("Retry-After", "30")], b"");
    assert_eq!(retry_after(&response), Some(30));
    let response = res(503, &[("retry-after", "600")], b"");
    assert_eq!(retry_after(&response), Some(600));
}

#[test]
fn retry_after_ignores_anything_but_digits() {
    for bad in [
        "Wed, 21 Oct 2015 07:28:00 GMT",
        "-1",
        "1.5",
        "",
        "99999999999999999999999999",
    ] {
        let response = res(429, &[("Retry-After", bad)], b"");
        assert_eq!(retry_after(&response), None, "{bad:?}");
    }
    assert_eq!(retry_after(&json(429, "")), None);
}

fn descriptor(key: &str) -> String {
    format!(
        r#"{{"key":{key:?},"version":"1043","size":19,"hash":"6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28","parts":1,"modified":1793500000000}}"#
    )
}

#[test]
fn page_parses_items_next_and_cursor() {
    let body = format!(
        r#"{{"items":[{}],"next":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa","cursor":"cursor-1"}}"#,
        descriptor("f/baaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let reply = parse_page(&json(200, &body)).expect("page parses");
    assert_eq!(
        reply,
        Reply::Listed {
            items: vec![Listed {
                key: key("f/baaaaaaaaaaaaaaaaaaaaaaaaa"),
                version: Version::new("1043".to_owned()),
                size: 19,
                hash: parse_hex256(
                    "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28"
                ),
                parts: 1,
            }],
            next: Some(key("f/aaaaaaaaaaaaaaaaaaaaaaaaaa")),
            cursor: Some(Cursor::new("cursor-1".to_owned())),
        }
    );
}

#[test]
fn hosted_inventory_keeps_history_and_opaque_paging_keys() {
    let history = "h/abcd2345/0000000000001";
    let project = "k/project";
    let items = [descriptor(history), descriptor(project)].join(",");
    let listing = format!(r#"{{"items":[{items}],"next":"{project}","cursor":"before-list"}}"#);
    let Reply::Listed { items, next, .. } = parse_page(&json(200, &listing)).unwrap() else {
        panic!("listing did not parse");
    };
    assert_eq!(
        items.iter().map(|row| row.key.as_str()).collect::<Vec<_>>(),
        [history, project]
    );
    assert_eq!(next.as_ref().map(Key::as_str), Some(project));

    let feed = format!(
        r#"{{"changes":[{},{{"key":"{project}","version":"later","gone":true}}],"more":false,"cursor":"end"}}"#,
        descriptor(history)
    );
    let Reply::Changes { items, .. } = parse_changes(&json(200, &feed)).unwrap() else {
        panic!("feed did not parse");
    };
    assert!(matches!(&items[..], [Change::Now(row), Change::Gone(key)]
        if row.key.as_str() == history && key.as_str() == project));
}

#[test]
fn page_last_page_carries_nulls() {
    let body = r#"{"items":[],"next":null,"cursor":null}"#;
    let reply = parse_page(&json(200, body)).expect("last page parses");
    assert_eq!(
        reply,
        Reply::Listed {
            items: Vec::new(),
            next: None,
            cursor: None,
        }
    );
}

#[test]
fn page_ignores_unknown_fields() {
    let body = format!(
        r#"{{"items":[{}],"next":null,"cursor":"c","future":{{"deep":[1,2]}}}}"#,
        descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let reply = parse_page(&json(200, &body)).expect("unknown fields ignored");
    assert!(matches!(reply, Reply::Listed { .. }));
}

#[test]
fn page_refuses_misshapen_bodies() {
    let good_item = descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let bad_hash = good_item.replace("6d58", "6d5z");
    for body in [
        String::new(),
        "not json".to_owned(),
        "[]".to_owned(),
        r#"{"next":null,"cursor":null}"#.to_owned(),
        r#"{"items":{},"next":null,"cursor":null}"#.to_owned(),
        format!(r#"{{"items":[{bad_hash}],"next":null,"cursor":null}}"#),
        format!(r#"{{"items":[{good_item}],"cursor":null}}"#),
        format!(r#"{{"items":[{good_item}],"next":null}}"#),
        format!(r#"{{"items":[{good_item}],"next":"nope","cursor":null}}"#),
        format!(r#"{{"items":[{good_item}],"next":42,"cursor":null}}"#),
        format!(r#"{{"items":[{good_item}],"next":null,"cursor":7}}"#),
    ] {
        assert_eq!(
            parse_page(&json(200, &body)),
            Err(HostedError::Refused(200)),
            "{body}"
        );
    }
}

#[test]
fn changes_parses_now_and_gone() {
    let body = format!(
        r#"{{"changes":[{now},{gone}],"cursor":"cursor-9","more":false}}"#,
        now = descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa"),
        gone = r#"{"key":"f/baaaaaaaaaaaaaaaaaaaaaaaaa","version":"7","gone":true}"#,
    );
    let reply = parse_changes(&json(200, &body)).expect("changes parse");
    assert_eq!(
        reply,
        Reply::Changes {
            items: vec![
                Change::Now(Listed {
                    key: key("f/aaaaaaaaaaaaaaaaaaaaaaaaaa"),
                    version: Version::new("1043".to_owned()),
                    size: 19,
                    hash: parse_hex256(
                        "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28"
                    ),
                    parts: 1,
                }),
                Change::Gone(key("f/baaaaaaaaaaaaaaaaaaaaaaaaa")),
            ],
            cursor: Cursor::new("cursor-9".to_owned()),
            more: false,
        }
    );
}

#[test]
fn changes_accepts_short_pages() {
    let body = r#"{"changes":[],"cursor":"cursor-9","more":true}"#;
    let reply = parse_changes(&json(200, body)).expect("short page parses");
    assert_eq!(
        reply,
        Reply::Changes {
            items: Vec::new(),
            cursor: Cursor::new("cursor-9".to_owned()),
            more: true,
        }
    );
}

#[test]
fn changes_refuses_misshapen_bodies() {
    let good_item = descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa");
    for body in [
        String::new(),
        r#"{"cursor":"c","more":false}"#.to_owned(),
        r#"{"changes":[],"cursor":"c"}"#.to_owned(),
        r#"{"changes":[],"more":false}"#.to_owned(),
        r#"{"changes":[],"cursor":null,"more":false}"#.to_owned(),
        r#"{"changes":[],"cursor":"c","more":"false"}"#.to_owned(),
        format!(r#"{{"changes":[{good_item}],"cursor":"c""#),
    ] {
        assert_eq!(
            parse_changes(&json(200, &body)),
            Err(HostedError::Refused(200)),
            "{body}"
        );
    }
    for entry in [
        r#"{"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa","version":"7","gone":false}"#.to_owned(),
        r#"{"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa","version":"7","gone":"yes"}"#.to_owned(),
        r#"{"key":"nope","version":"7","gone":true}"#.to_owned(),
        r#"{"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa","gone":true}"#.to_owned(),
    ] {
        let body = format!(r#"{{"changes":[{entry}],"cursor":"c","more":false}}"#);
        assert_eq!(
            parse_changes(&json(200, &body)),
            Err(HostedError::Refused(200)),
            "{body}"
        );
    }
}

#[test]
fn stored_parses_created_and_replaced() {
    for status in [200, 201] {
        let body = format!(
            r#"{{"object":{}}}"#,
            descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let reply = parse_stored(&json(status, &body)).expect("stored parses");
        assert_eq!(
            reply,
            Reply::Stored {
                receipt: Some(crate::remote::WriteReceipt {
                    key: key("f/aaaaaaaaaaaaaaaaaaaaaaaaaa"),
                    hash: parse_hex256(
                        "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28"
                    )
                    .unwrap(),
                    size: 19,
                    parts: 1,
                }),
                version: Some(Version::new("1043".to_owned())),
            },
            "status {status}"
        );
    }
}

#[test]
fn stored_refuses_multipart_and_mangled_shapes() {
    let multi = descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").replace("\"parts\":1", "\"parts\":2");
    for body in [
        format!(r#"{{"object":{multi}}}"#),
        r#"{"object":null}"#.to_owned(),
        r#"{}"#.to_owned(),
        String::new(),
    ] {
        assert_eq!(
            parse_stored(&json(201, &body)),
            Err(HostedError::Unusable(201)),
            "{body}"
        );
    }
}

#[test]
fn object_parses_bytes_with_verified_hash() {
    let body = b"kalem-sealed-object";
    let response = res(
        200,
        &[
            ("ETag", "\"1043\""),
            (
                "Kalem-Hash",
                "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28",
            ),
            ("Kalem-Parts", "1"),
        ],
        body,
    );
    let reply = parse_object(&response).expect("object parses");
    assert_eq!(
        reply,
        Reply::Object {
            version: Version::new("1043".to_owned()),
            parts: 1,
            body: Body::inline(body.to_vec()),
        }
    );
}

#[test]
fn object_parses_multipart_whole_with_its_hash() {
    use sha2::{Digest, Sha256};
    let body = vec![0x51u8; PART_SIZE as usize + 1];
    let first = Sha256::digest(&body[..PART_SIZE as usize]);
    let second = Sha256::digest(&body[PART_SIZE as usize..]);
    let mut whole = Sha256::new();
    whole.update(first);
    whole.update(second);
    let hash: String = whole
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let response = res(
        200,
        &[
            ("ETag", "\"1043\""),
            ("Kalem-Hash", hash.as_str()),
            ("Kalem-Parts", "2"),
        ],
        &body,
    );
    let reply = parse_object(&response).expect("a multipart object parses");
    assert_eq!(
        reply,
        Reply::Object {
            version: Version::new("1043".to_owned()),
            parts: 2,
            body: Body::inline(body),
        }
    );
}

#[test]
fn object_refuses_unquoted_etag_wrong_hash_and_miscounted_parts() {
    let body = b"kalem-sealed-object";
    let good_hash = "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28";
    let wrong_hash = "0".repeat(64);
    let cases: &[&[(&str, &str)]] = &[
        &[
            ("ETag", "1043"),
            ("Kalem-Hash", good_hash),
            ("Kalem-Parts", "1"),
        ],
        &[
            ("ETag", "\"1043\""),
            ("Kalem-Hash", wrong_hash.as_str()),
            ("Kalem-Parts", "1"),
        ],
        &[
            ("ETag", "\"1043\""),
            ("Kalem-Hash", good_hash),
            ("Kalem-Parts", "2"),
        ],
        &[("ETag", "\"1043\""), ("Kalem-Hash", good_hash)],
        &[("ETag", "\"1043\""), ("Kalem-Parts", "1")],
        &[("Kalem-Hash", good_hash), ("Kalem-Parts", "1")],
    ];
    for headers in cases {
        assert_eq!(
            parse_object(&res(200, headers, body)),
            Err(HostedError::Refused(200)),
            "{headers:?}"
        );
    }
}

#[test]
fn range_parses_206_with_its_headers() {
    let body = b"range-part-bytes";
    let response = res(
        206,
        &[
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes 0-15/100"),
            ("Kalem-Parts", "3"),
            (
                "Kalem-Hash",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
        ],
        body,
    );
    let part = parse_range(&response).expect("range parses");
    assert_eq!(part.version.as_str(), "1043");
    assert_eq!((part.start, part.end, part.total), (0, 15, 100));
    assert_eq!(part.parts, 3);
    assert_eq!(
        part.hash,
        parse_hex256("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
            .expect("test hash parses")
    );
    assert_eq!(part.body.bytes(), body);
}

#[test]
fn range_refuses_short_body_and_bad_headers() {
    let body = b"range-part-bytes";
    let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let short: &[u8] = &body[..body.len() - 1];
    let full = &[
        ("ETag", "\"1043\""),
        ("Content-Range", "bytes 0-15/100"),
        ("Kalem-Parts", "3"),
        ("Kalem-Hash", hash),
    ];
    assert_eq!(
        parse_range(&res(206, full, short)),
        Err(HostedError::Refused(206))
    );
    for range in [
        "bytes */100",
        "bytes 0-100/100",
        "bytes 16-15/100",
        "bytes 0-15",
        "bytes a-b/100",
        "items 0-15/100",
    ] {
        let headers = [
            ("ETag", "\"1043\""),
            ("Content-Range", range),
            ("Kalem-Parts", "3"),
            ("Kalem-Hash", hash),
        ];
        assert_eq!(
            parse_range(&res(206, &headers, body)),
            Err(HostedError::Refused(206)),
            "{range}"
        );
    }
    for headers in [
        vec![
            ("Content-Range", "bytes 0-15/100"),
            ("Kalem-Parts", "3"),
            ("Kalem-Hash", hash),
        ],
        vec![
            ("ETag", "\"1043\""),
            ("Kalem-Parts", "3"),
            ("Kalem-Hash", hash),
        ],
        vec![
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes 0-15/100"),
            ("Kalem-Parts", "0"),
            ("Kalem-Hash", hash),
        ],
        vec![
            ("ETag", "\"1043\""),
            ("Content-Range", "bytes 0-15/100"),
            ("Kalem-Parts", "3"),
        ],
    ] {
        let owned: Vec<(String, String)> = headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        assert_eq!(
            parse_range(&Response::new(206, owned, body.to_vec())),
            Err(HostedError::Refused(206)),
            "{headers:?}"
        );
    }
}

#[test]
fn empty_parses_bodiless_successes() {
    for status in [202, 204, 304] {
        assert_eq!(parse_empty(&json(status, "")), Ok(()), "status {status}");
    }
}

#[test]
fn empty_refuses_a_body() {
    assert_eq!(
        parse_empty(&json(204, "{}")),
        Err(HostedError::Refused(204))
    );
}

#[test]
fn purge_on_parses_vault_delete() {
    let response = json(202, r#"{"purgeOn":1794100000000}"#);
    assert_eq!(
        parse_purge_on(&response),
        Ok(Millis::from_u64(1_794_100_000_000))
    );
}

#[test]
fn purge_on_refuses_misshapen_bodies() {
    for body in ["", "{}", r#"{"purgeOn":null}"#, r#"{"purgeOn":"soon"}"#] {
        assert_eq!(
            parse_purge_on(&json(202, body)),
            Err(HostedError::Refused(202)),
            "{body}"
        );
    }
}

#[test]
fn is_success_names_the_six() {
    for status in [200, 201, 202, 204, 206, 304] {
        assert!(is_success(status), "{status}");
    }
    for status in [199, 203, 207, 226, 400, 404, 429, 500, 503] {
        assert!(!is_success(status), "{status}");
    }
}

#[test]
fn map_400_invalid_never_resends() {
    let response = json(400, r#"{"error":"invalid","fields":["Kalem-Hash"]}"#);
    assert_eq!(
        map_error(&response),
        HostedError::NoResend {
            status: 400,
            max: None,
        }
    );
    assert_eq!(
        map_error(&err(400, "invalid")),
        HostedError::NoResend {
            status: 400,
            max: None,
        }
    );
}

#[test]
fn map_400_hash_mismatch() {
    assert_eq!(
        map_error(&err(400, "hash_mismatch")),
        HostedError::HashMismatch
    );
}

#[test]
fn map_400_flows_stay_flows() {
    for code in ["login_invalid", "kdf_too_weak"] {
        let response = err(400, code);
        assert_eq!(
            map_error(&response),
            HostedError::Flow {
                status: 400,
                code: code.to_owned(),
                body: response.body().to_vec(),
            },
            "{code}"
        );
    }
}

#[test]
fn map_400_unknown_code_never_resends() {
    assert_eq!(
        map_error(&err(400, "future_code")),
        HostedError::NoResend {
            status: 400,
            max: None,
        }
    );
}

#[test]
fn map_401_unauthorized_stops() {
    assert_eq!(
        map_error(&err(401, "unauthorized")),
        HostedError::Stop(StopKind::Unauthorized)
    );
}

#[test]
fn map_401_flows_stay_flows() {
    for code in ["bad_credentials", "ticket"] {
        let response = err(401, code);
        assert_eq!(
            map_error(&response),
            HostedError::Flow {
                status: 401,
                code: code.to_owned(),
                body: response.body().to_vec(),
            },
            "{code}"
        );
    }
}

#[test]
fn map_401_unknown_code_stops() {
    assert_eq!(
        map_error(&err(401, "future_code")),
        HostedError::Stop(StopKind::Unauthorized)
    );
}

#[test]
fn map_402_stops_readonly() {
    let response = json(402, r#"{"error":"payment_required","state":"read_only"}"#);
    assert_eq!(map_error(&response), HostedError::Stop(StopKind::ReadOnly));
    assert_eq!(
        map_error(&err(402, "payment_required")),
        HostedError::Stop(StopKind::ReadOnly)
    );
    assert_eq!(
        map_error(&err(402, "future_code")),
        HostedError::Stop(StopKind::ReadOnly)
    );
}

#[test]
fn map_403_held_stops() {
    assert_eq!(
        map_error(&err(403, "held")),
        HostedError::Stop(StopKind::Held)
    );
}

#[test]
fn map_403_flows_stay_flows() {
    for code in ["turnstile", "challenge", "closing"] {
        let response = err(403, code);
        assert_eq!(
            map_error(&response),
            HostedError::Flow {
                status: 403,
                code: code.to_owned(),
                body: response.body().to_vec(),
            },
            "{code}"
        );
    }
}

#[test]
fn map_403_unknown_code_stops_held() {
    assert_eq!(
        map_error(&err(403, "future_code")),
        HostedError::Stop(StopKind::Held)
    );
}

#[test]
fn map_404_not_found() {
    assert_eq!(map_error(&err(404, "not_found")), HostedError::NotFound);
}

#[test]
fn map_404_upload_expired() {
    assert_eq!(
        map_error(&err(404, "upload_expired")),
        HostedError::UploadExpired
    );
}

#[test]
fn map_404_flows_stay_flows() {
    for code in ["code_unknown", "no_customer"] {
        let response = err(404, code);
        assert_eq!(
            map_error(&response),
            HostedError::Flow {
                status: 404,
                code: code.to_owned(),
                body: response.body().to_vec(),
            },
            "{code}"
        );
    }
}

#[test]
fn map_404_unknown_code_backs_off() {
    assert_eq!(
        map_error(&err(404, "future_code")),
        HostedError::Refused(404)
    );
}

#[test]
fn map_405_backs_off_like_5xx() {
    assert_eq!(map_error(&err(405, "method")), HostedError::Refused(405));
    assert_eq!(
        map_error(&err(405, "future_code")),
        HostedError::Refused(405)
    );
}

#[test]
fn map_409_flows_stay_flows() {
    for code in ["login_taken", "device_limit", "code_used", "not_applicable"] {
        let response = err(409, code);
        assert_eq!(
            map_error(&response),
            HostedError::Flow {
                status: 409,
                code: code.to_owned(),
                body: response.body().to_vec(),
            },
            "{code}"
        );
    }
}

#[test]
fn map_409_unknown_code_backs_off() {
    assert_eq!(
        map_error(&err(409, "future_code")),
        HostedError::Refused(409)
    );
}

#[test]
fn map_410_relists() {
    assert_eq!(
        map_error(&err(410, "cursor_expired")),
        HostedError::CursorExpired
    );
    assert_eq!(
        map_error(&err(410, "future_code")),
        HostedError::CursorExpired
    );
}

#[test]
fn map_411_416_428_park() {
    for (status, code) in [
        (411, "length_required"),
        (416, "range"),
        (428, "precondition_required"),
    ] {
        assert_eq!(
            map_error(&err(status, code)),
            HostedError::NoResend { status, max: None },
            "{status} {code}"
        );
        assert_eq!(
            map_error(&err(status, "future_code")),
            HostedError::NoResend { status, max: None },
            "{status} unknown"
        );
    }
}

#[test]
fn map_412_current_shapes() {
    let body = format!(
        r#"{{"error":"precondition_failed","current":{}}}"#,
        descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
        map_error(&json(412, &body)),
        HostedError::Precondition {
            current: Current::Known(Some(Listed {
                key: key("f/aaaaaaaaaaaaaaaaaaaaaaaaaa"),
                version: Version::new("1043".to_owned()),
                size: 19,
                hash: parse_hex256(
                    "6d580a06d5c60963eb76d60fe0694a7068f7691ba72000e591e938b5716fac28"
                ),
                parts: 1,
            })),
        }
    );
    assert_eq!(
        map_error(&json(
            412,
            r#"{"error":"precondition_failed","current":null}"#
        )),
        HostedError::Precondition {
            current: Current::Known(None),
        }
    );
    assert_eq!(
        map_error(&err(412, "precondition_failed")),
        HostedError::Precondition {
            current: Current::Unknown,
        }
    );
}

#[test]
fn map_412_mangled_current_is_unknown() {
    for body in [
        r#"{"error":"precondition_failed","current":{}}"#.to_owned(),
        r#"{"error":"precondition_failed","current":42}"#.to_owned(),
        r#"{"error":"precondition_failed","current":[]}"#.to_owned(),
        format!(
            r#"{{"error":"precondition_failed","current":{}}}"#,
            descriptor("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").replace("\"parts\":1", "\"parts\":0")
        ),
    ] {
        assert_eq!(
            map_error(&json(412, &body)),
            HostedError::Precondition {
                current: Current::Unknown,
            },
            "{body}"
        );
    }
}

#[test]
fn map_413_parks_with_max() {
    let response = json(413, r#"{"error":"too_large","max":67108864}"#);
    assert_eq!(
        map_error(&response),
        HostedError::NoResend {
            status: 413,
            max: Some(67_108_864),
        }
    );
}

#[test]
fn map_413_without_max_parks_blind() {
    for body in [
        r#"{"error":"too_large"}"#.to_owned(),
        r#"{"error":"too_large","max":0}"#.to_owned(),
        r#"{"error":"too_large","max":"big"}"#.to_owned(),
        r#"{"error":"future_code"}"#.to_owned(),
    ] {
        assert_eq!(
            map_error(&json(413, &body)),
            HostedError::NoResend {
                status: 413,
                max: None,
            },
            "{body}"
        );
    }
}

#[test]
fn map_426_stops_old() {
    assert_eq!(
        map_error(&err(426, "client_too_old")),
        HostedError::Stop(StopKind::ClientTooOld)
    );
    assert_eq!(
        map_error(&err(426, "future_code")),
        HostedError::Stop(StopKind::ClientTooOld)
    );
}

#[test]
fn map_429_rate_backs_off_with_retry_after() {
    let response = res(
        429,
        &[("Retry-After", "30")],
        br#"{"error":"rate"}"#.as_slice(),
    );
    assert_eq!(
        map_error(&response),
        HostedError::Busy {
            retry_after: Some(30),
        }
    );
    assert_eq!(
        map_error(&err(429, "rate")),
        HostedError::Busy { retry_after: None }
    );
}

#[test]
fn map_429_download_budget_pauses_reads() {
    let response = res(
        429,
        &[("Retry-After", "3600")],
        br#"{"error":"download_budget"}"#.as_slice(),
    );
    assert_eq!(
        map_error(&response),
        HostedError::Budget {
            scope: BudgetScope::Download,
            until: None,
            key: None,
            retry_after: Some(3600),
        }
    );
    let response = res(
        429,
        &[("Retry-After", "3600")],
        br#"{"error":"download_budget","until":"soon"}"#.as_slice(),
    );
    assert_eq!(
        map_error(&response),
        HostedError::Budget {
            scope: BudgetScope::Download,
            until: None,
            key: None,
            retry_after: Some(3600),
        }
    );
}

#[test]
fn map_429_download_budget_carries_until() {
    let response = res(
        429,
        &[("Retry-After", "3600")],
        br#"{"error":"download_budget","until":1793500000000}"#.as_slice(),
    );
    assert_eq!(
        map_error(&response),
        HostedError::Budget {
            scope: BudgetScope::Download,
            until: Some(Millis::from_u64(1_793_500_000_000)),
            key: None,
            retry_after: Some(3600),
        }
    );
}

#[test]
fn map_429_budget_scopes() {
    for (scope_text, scope) in [
        ("writes", BudgetScope::Writes),
        ("reads", BudgetScope::Reads),
        ("large", BudgetScope::Large),
    ] {
        let body = format!(r#"{{"error":"budget","scope":"{scope_text}","until":1793500000000}}"#);
        let response = res(429, &[("Retry-After", "5")], body.as_bytes());
        assert_eq!(
            map_error(&response),
            HostedError::Budget {
                scope,
                until: Some(Millis::from_u64(1_793_500_000_000)),
                key: None,
                retry_after: Some(5),
            },
            "{scope_text}"
        );
    }
    let body = r#"{"error":"budget","scope":"file","until":1793500000000,"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;
    assert_eq!(
        map_error(&json(429, body)),
        HostedError::Budget {
            scope: BudgetScope::File,
            until: Some(Millis::from_u64(1_793_500_000_000)),
            key: Some(key("f/aaaaaaaaaaaaaaaaaaaaaaaaaa")),
            retry_after: None,
        }
    );
}

#[test]
fn t_fix1_a_file_pause_keeps_a_history_key() {
    for named in ["h/dbbbbbbb/0000000000001", "b/aaaaaaaaaaaaaaaaaaaaaaaaaa"] {
        let body =
            format!(r#"{{"error":"budget","scope":"file","until":1793500000000,"key":"{named}"}}"#);
        assert_eq!(
            map_error(&json(429, &body)),
            HostedError::Budget {
                scope: BudgetScope::File,
                until: Some(Millis::from_u64(1_793_500_000_000)),
                key: Key::parse_remote(named),
                retry_after: None,
            },
            "{named}"
        );
    }
}

#[test]
fn map_429_budget_key_on_other_scopes_is_ignored() {
    for scope_text in ["writes", "reads", "large"] {
        let body = format!(
            r#"{{"error":"budget","scope":"{scope_text}","until":1793500000000,"key":"f/aaaaaaaaaaaaaaaaaaaaaaaaaa"}}"#
        );
        let mapped = map_error(&json(429, &body));
        assert!(
            matches!(mapped, HostedError::Budget { key: None, .. }),
            "{scope_text}: the stray key drops, got {mapped:?}"
        );
        assert_eq!(
            mapped,
            map_error(&json(
                429,
                &format!(r#"{{"error":"budget","scope":"{scope_text}","until":1793500000000}}"#)
            )),
            "{scope_text}: the pause reads as without the key"
        );
    }
}

#[test]
fn map_429_budget_mangled_details_back_off() {
    for body in [
        r#"{"error":"budget","scope":"planetary","until":1793500000000}"#.to_owned(),
        r#"{"error":"budget","until":1793500000000}"#.to_owned(),
        r#"{"error":"budget","scope":"writes"}"#.to_owned(),
        r#"{"error":"budget","scope":"writes","until":"soon"}"#.to_owned(),
        r#"{"error":"budget","scope":"file","until":1793500000000}"#.to_owned(),
        r#"{"error":"budget","scope":"file","until":1793500000000,"key":"nope"}"#.to_owned(),
    ] {
        assert_eq!(
            map_error(&json(429, &body)),
            HostedError::Refused(429),
            "{body}"
        );
    }
}

#[test]
fn hosted_maps_429_history_reserve_with_resource_and_optional_until() {
    for (resource, expected, until) in [
        ("bytes", HistoryReserveResource::Bytes, None),
        ("objects", HistoryReserveResource::Objects, None),
        ("writes", HistoryReserveResource::Writes, Some(9000)),
    ] {
        let mut body = serde_json::json!({"error": "history_reserve", "resource": resource});
        if let Some(value) = until {
            body["until"] = serde_json::json!(value);
        }
        let response = res(429, &[("Retry-After", "8")], body.to_string().as_bytes());
        assert_eq!(
            map_error(&response),
            HostedError::HistoryReserve {
                resource: expected,
                until: until.map(Millis::from_u64),
                retry_after: Some(8),
            }
        );
    }
    for body in [
        r#"{"error":"history_reserve"}"#,
        r#"{"error":"history_reserve","resource":"unknown"}"#,
        r#"{"error":"history_reserve","resource":10}"#,
    ] {
        assert_eq!(
            map_error(&res(429, &[], body.as_bytes())),
            HostedError::Refused(429)
        );
    }
}

#[test]
fn map_429_unknown_code_backs_off() {
    let response = res(
        429,
        &[("Retry-After", "30")],
        br#"{"error":"future_code"}"#.as_slice(),
    );
    assert_eq!(
        map_error(&response),
        HostedError::Busy {
            retry_after: Some(30),
        }
    );
}

#[test]
fn map_500_backs_off_like_5xx() {
    assert_eq!(map_error(&err(500, "internal")), HostedError::Refused(500));
    assert_eq!(
        map_error(&err(500, "future_code")),
        HostedError::Refused(500)
    );
}

#[test]
fn map_503_busy_and_unavailable() {
    for code in ["busy", "unavailable", "future_code"] {
        let response = res(
            503,
            &[("Retry-After", "600")],
            format!(r#"{{"error":{code:?}}}"#).as_bytes(),
        );
        assert_eq!(
            map_error(&response),
            HostedError::Busy {
                retry_after: Some(600),
            },
            "{code}"
        );
    }
}

#[test]
fn map_507_quotas() {
    for (code, kind) in [
        ("quota_storage", QuotaKind::Storage),
        ("quota_objects", QuotaKind::Objects),
        ("quota_vaults", QuotaKind::Vaults),
    ] {
        assert_eq!(
            map_error(&err(507, code)),
            HostedError::Quota(kind),
            "{code}"
        );
    }
}

#[test]
fn map_507_unknown_code_holds_storage() {
    assert_eq!(
        map_error(&err(507, "future_code")),
        HostedError::Quota(QuotaKind::Storage)
    );
}

#[test]
fn map_unknown_status_backs_off() {
    for status in [203, 207, 418, 599] {
        assert_eq!(
            map_error(&err(status, "future_code")),
            HostedError::Refused(status),
            "{status}"
        );
    }
}

#[test]
fn map_bodyless_edge_statuses_map_as_the_edge() {
    for (status, body) in [
        (403, "<html>forbidden</html>"),
        (429, ""),
        (503, "<html>unavailable</html>"),
    ] {
        let response = res(status, &[("Retry-After", "60")], body.as_bytes());
        assert_eq!(
            map_error(&response),
            HostedError::Edge {
                status,
                retry_after: Some(60),
            },
            "{status}"
        );
    }
    assert_eq!(
        map_error(&res(429, &[], b"")),
        HostedError::Edge {
            status: 429,
            retry_after: None,
        }
    );
}

#[test]
fn map_bodyless_other_statuses_carry_no_json_body() {
    for (status, body) in [(404, ""), (412, ""), (500, "<html>oops</html>")] {
        assert_eq!(
            map_error(&res(status, &[], body.as_bytes())),
            HostedError::NoJsonBody { status },
            "{status}"
        );
    }
}

#[test]
fn map_json_without_an_error_field_is_bodyless() {
    for body in ["{}", "[]", r#"{"error":42}"#, r#"{"error":null}"#] {
        assert_eq!(
            map_error(&json(503, body)),
            HostedError::Edge {
                status: 503,
                retry_after: None,
            },
            "{body}"
        );
        assert_eq!(
            map_error(&json(404, body)),
            HostedError::NoJsonBody { status: 404 },
            "{body}"
        );
    }
    assert_eq!(
        map_error(&res(404, &[], &[0xff, 0xfe])),
        HostedError::NoJsonBody { status: 404 }
    );
}

#[test]
fn map_error_on_a_2xx_refuses() {
    assert_eq!(map_error(&err(200, "invalid")), HostedError::Refused(200));
}

#[test]
fn for_objects_collapses_flows_only() {
    for (status, code) in [
        (401, "bad_credentials"),
        (409, "device_limit"),
        (404, "no_customer"),
    ] {
        let response = err(status, code);
        assert_eq!(
            map_error(&response).for_objects(),
            HostedError::Refused(status),
            "{status} {code}"
        );
    }
    assert_eq!(HostedError::NotFound.for_objects(), HostedError::NotFound);
    assert_eq!(
        HostedError::Stop(StopKind::Held).for_objects(),
        HostedError::Stop(StopKind::Held)
    );
}

#[test]
fn display_shows_fixed_text_only() {
    let key_text = "f/aaaaaaaaaaaaaaaaaaaaaaaaaa";
    let cases = [
        (HostedError::NotFound, "the key holds nothing"),
        (HostedError::CursorExpired, "the cursor expired"),
        (
            HostedError::Busy {
                retry_after: Some(30),
            },
            "the service is busy, retry after 30s",
        ),
        (
            HostedError::Busy { retry_after: None },
            "the service is busy",
        ),
        (
            HostedError::NoResend {
                status: 413,
                max: Some(5),
            },
            "the request is never sent again (status 413, max 5)",
        ),
        (
            HostedError::NoResend {
                status: 400,
                max: None,
            },
            "the request is never sent again (status 400)",
        ),
        (
            HostedError::HashMismatch,
            "the bytes differ from their hash",
        ),
        (
            HostedError::Budget {
                scope: BudgetScope::File,
                until: Some(Millis::from_u64(1)),
                key: Some(key(key_text)),
                retry_after: Some(1),
            },
            "the file budget paused its scope",
        ),
        (
            HostedError::Stop(StopKind::Unauthorized),
            "the token is refused: sign in again",
        ),
        (
            HostedError::Stop(StopKind::ClientTooOld),
            "the app is too old: update Kalem",
        ),
        (
            HostedError::Stop(StopKind::ReadOnly),
            "the account is read-only",
        ),
        (HostedError::Stop(StopKind::Held), "the account is held"),
        (
            HostedError::Quota(QuotaKind::Storage),
            "the storage quota is full",
        ),
        (
            HostedError::Quota(QuotaKind::Objects),
            "the object quota is full",
        ),
        (
            HostedError::Quota(QuotaKind::Vaults),
            "the vault quota is full",
        ),
        (HostedError::UploadExpired, "the upload expired"),
        (
            HostedError::Edge {
                status: 503,
                retry_after: None,
            },
            "an edge answer paused sync (status 503)",
        ),
        (
            HostedError::Refused(418),
            "the service refused the request (status 418)",
        ),
        (
            HostedError::Precondition {
                current: Current::Known(None),
            },
            "a newer version won the write",
        ),
        (
            HostedError::Flow {
                status: 409,
                code: "device_limit".to_owned(),
                body: br#"{"error":"device_limit"}"#.to_vec(),
            },
            "an account-flow answer (status 409)",
        ),
        (
            HostedError::NoJsonBody { status: 404 },
            "an error answer carried no JSON body (status 404)",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
        assert!(!error.to_string().contains(key_text));
    }
}
