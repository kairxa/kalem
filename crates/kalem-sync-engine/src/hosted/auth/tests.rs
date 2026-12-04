use super::*;
use crate::crypto::kdf::{KDF_CEILING, KDF_FLOOR};
use crate::crypto::recovery::decode_recovery;
use crate::hosted::{RequestBody, parse_empty, parse_purge_on};

const ID_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
const ID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbba";

fn token() -> String {
    format!("ks1_{}", "A".repeat(64))
}
const SALT16: &str = "AAECAwQFBgcICQoLDA0ODw";
const WRAP8: &str = "S1NZMXRlc3Q";
const KEY_A5: &str = "paWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaU";

const ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

fn res(status: u16, body: &str) -> Response {
    Response::new(status, Vec::new(), body.as_bytes().to_vec())
}

fn sent_json(req: &Request) -> &str {
    match req.body() {
        RequestBody::Json(body) => body,
        _ => panic!("expected a JSON body"),
    }
}

fn sent(body: &str) -> BTreeMap<String, Box<RawValue>> {
    strict::object(body.as_bytes()).expect("built bodies are JSON objects")
}

fn auth_key(byte: u8) -> AuthKey {
    AuthKey::from_bytes(Zeroizing::new([byte; 32]))
}

fn recovery_auth(byte: u8) -> RecoveryAuth {
    RecoveryAuth::from_bytes(Zeroizing::new([byte; 32]))
}

fn params_body(salt: &str, alg: &str, v: u32, m: u32, t: u32, p: u32) -> String {
    format!(r#"{{"salt":"{salt}","kdf":{{"alg":"{alg}","v":{v},"m":{m},"t":{t},"p":{p}}}}}"#)
}

fn params_at(m: u32, t: u32, p: u32) -> String {
    params_body(SALT16, "argon2id", 19, m, t, p)
}

#[test]
fn challenge_request_builds_post_without_body() {
    let req = challenge_request();
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/challenge");
    assert_eq!(req.body(), &RequestBody::None);
}

#[test]
fn challenge_poll_builds_get_with_id() {
    let req = challenge_poll_request("ch-9f2k");
    assert_eq!(req.method(), Method::Get);
    assert_eq!(req.path(), "/v1/challenge/ch-9f2k");
    assert_eq!(req.body(), &RequestBody::None);
}

#[test]
fn challenge_parses_id_and_url() {
    let parsed = parse_challenge(&res(
        201,
        r#"{"id":"ch-9f2k","url":"https://sync.kalem.ink/challenge#ch-9f2k"}"#,
    ))
    .expect("the 201 parses");
    assert_eq!(parsed.id, "ch-9f2k");
    assert_eq!(parsed.url, "https://sync.kalem.ink/challenge#ch-9f2k");
}

#[test]
fn challenge_url_passes_through_byte_for_byte() {
    for url in [
        "https://sync.kalem.ink/challenge#ch-9f2k",
        "https://sync.example.test/challenge#ch-9f2k",
        "https://sync.kalem.ink/challenge#ch-9f2k?odd=1&x=%20",
        "https://unknown.example/challenge#ch-9f2k",
    ] {
        let body = format!(r#"{{"id":"ch-9f2k","url":"{url}"}}"#);
        let parsed = parse_challenge(&res(201, &body)).expect("the 201 parses");
        assert_eq!(parsed.url, url, "carried byte for byte");
    }
}

#[test]
fn challenge_refuses_misshapen_bodies() {
    for body in [
        r#"{"id":"ch-9f2k"}"#,
        r#"{"url":"https://sync.kalem.ink/challenge#x"}"#,
        r#"{"id":"","url":"https://sync.kalem.ink/challenge#x"}"#,
        r#"{"id":"ch-9f2k","url":""}"#,
        r#"{"id":9,"url":"https://sync.kalem.ink/challenge#x"}"#,
        "[1]",
        "oops",
        "",
    ] {
        assert!(
            matches!(
                parse_challenge(&res(201, body)),
                Err(HostedError::Refused(201))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn challenge_state_parses_passed() {
    assert!(parse_challenge_state(&res(200, r#"{"passed":true}"#)).expect("true parses"));
    assert!(!parse_challenge_state(&res(200, r#"{"passed":false}"#)).expect("false parses"));
    for body in [r#"{}"#, r#"{"passed":"yes"}"#, r#"{"passed":1}"#, "oops"] {
        assert!(
            matches!(
                parse_challenge_state(&res(200, body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn login_text_strips_numbers_sends_usernames() {
    assert_eq!(login_text("1234 5678 9012 3456"), "1234567890123456");
    assert_eq!(login_text("1234-5678-9012-3456"), "1234567890123456");
    assert_eq!(login_text("1234567890123456"), "1234567890123456");
    assert_eq!(
        login_text("１２３４５６７８９０１２３４５６"),
        "1234567890123456"
    );
    assert_eq!(login_text("Ada Lovelace"), "Ada Lovelace");
    assert_eq!(login_text("  ada  "), "  ada  ");
    assert_eq!(login_text("123456789012345"), "123456789012345");
    assert_eq!(login_text("12345678901234567"), "12345678901234567");
    assert_eq!(login_text(" Pena 123 "), " Pena 123 ");
}

#[test]
fn signup_login_kind_and_value() {
    assert_eq!(classify_login("1234 5678 9012 3456"), LoginKind::Number);
    assert_eq!(classify_login("1234567890123456"), LoginKind::Number);
    assert_eq!(
        classify_login("１２３４５６７８９０１２３４５６"),
        LoginKind::Number
    );
    assert_eq!(classify_login("Ada Lovelace"), LoginKind::Username);
    assert_eq!(classify_login("ab"), LoginKind::Username);
    assert_eq!(login_text("ab"), "ab");
}

#[test]
fn display_login_spaces_numbers() {
    assert_eq!(display_login("1234567890123456"), "1234 5678 9012 3456");
    assert_eq!(display_login("1234 5678 9012 3456"), "1234 5678 9012 3456");
    assert_eq!(display_login("Ada Lovelace"), "Ada Lovelace");
}

#[test]
fn params_request_carries_login() {
    let req = params_request("1234 5678 9012 3456");
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/params");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "login").as_deref(),
        Some("1234567890123456")
    );
    let req = params_request("Ada Lovelace");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "login").as_deref(),
        Some("Ada Lovelace")
    );
}

#[test]
fn params_accept_floor_ceiling_and_middle() {
    for (m, t, p) in [(65_536, 3, 4), (262_144, 10, 4), (131_072, 4, 4)] {
        let body = params_at(m, t, p);
        let params = checked_params(&res(200, &body), None).expect("in-range params parse");
        assert_eq!(params.kdf, KdfParams { m, t, p });
        assert_eq!(
            params.salt,
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
        );
    }
    assert_eq!((KDF_FLOOR.m, KDF_FLOOR.t, KDF_FLOOR.p), (65_536, 3, 4));
    assert_eq!(
        (KDF_CEILING.m, KDF_CEILING.t, KDF_CEILING.p),
        (262_144, 10, 4)
    );
}

#[test]
fn params_refuse_below_floor() {
    for (m, t, p) in [
        (65_535, 3, 4),
        (0, 3, 4),
        (65_536, 2, 4),
        (65_536, 0, 4),
        (65_536, 3, 3),
        (65_536, 3, 5),
        (65_536, 3, 0),
        (65_536, 3, 1),
    ] {
        let body = params_at(m, t, p);
        assert!(
            matches!(
                checked_params(&res(200, &body), None),
                Err(ParamsError::Kdf(KdfError::TooWeak))
            ),
            "m={m} t={t} p={p} refuses as too weak"
        );
    }
    for salt in [to_b64url(&[9u8; 15]), to_b64url(&[9u8; 17]), to_b64url(&[])] {
        let body = params_body(&salt, "argon2id", 19, 65_536, 3, 4);
        assert!(
            matches!(
                checked_params(&res(200, &body), None),
                Err(ParamsError::Kdf(KdfError::Invalid))
            ),
            "a {}-byte salt refuses",
            from_b64url(&salt).map_or(0, |b| b.len())
        );
    }
}

#[test]
fn params_refuse_above_ceiling_and_never_pin() {
    let pins = pin_accepted(&Pins::empty(), "Wulan Dewi", &KDF_FLOOR).expect("the floor pins");
    for (m, t) in [(262_145, 3), (65_536, 11), (u32::MAX, u32::MAX)] {
        let body = params_at(m, t, 4);
        assert!(
            matches!(
                checked_params(&res(200, &body), None),
                Err(ParamsError::Kdf(KdfError::Invalid))
            ),
            "m={m} t={t} refuses as invalid"
        );
        let over = KdfParams { m, t, p: 4 };
        assert!(
            matches!(
                pin_accepted(&pins, "Wulan Dewi", &over),
                Err(KdfError::Invalid)
            ),
            "m={m} t={t} never pins"
        );
    }
    assert_eq!(pinned(&pins, "Wulan Dewi"), Some(KDF_FLOOR));
}

#[test]
fn params_refuse_not_argon2id_v19() {
    for (alg, v) in [
        ("argon2i", 19),
        ("argon2d", 19),
        ("bcrypt", 19),
        ("", 19),
        ("argon2id", 0),
        ("argon2id", 16),
        ("argon2id", 18),
        ("argon2id", 20),
    ] {
        let body = params_body(SALT16, alg, v, 65_536, 3, 4);
        assert!(
            matches!(
                checked_params(&res(200, &body), None),
                Err(ParamsError::Kdf(KdfError::Invalid))
            ),
            "alg={alg:?} v={v} refuses"
        );
    }
}

#[test]
fn params_refuse_decrease_from_pin() {
    let pin = KdfParams {
        m: 131_072,
        t: 4,
        p: 4,
    };
    for (m, t, ok) in [
        (65_536, 3, false),
        (131_071, 4, false),
        (131_072, 3, false),
        (131_072, 4, true),
        (131_073, 4, true),
        (131_072, 5, true),
        (262_144, 10, true),
    ] {
        let body = params_at(m, t, 4);
        let out = checked_params(&res(200, &body), Some(&pin));
        if ok {
            assert!(out.is_ok(), "m={m} t={t} holds or rises");
        } else {
            assert!(
                matches!(out, Err(ParamsError::Kdf(KdfError::Decreased))),
                "m={m} t={t} refuses as decreased"
            );
        }
    }
}

#[test]
fn params_refuse_misshapen_bodies() {
    for body in [
        "oops".to_owned(),
        "[1]".to_owned(),
        r#"{"salt":"AAECAwQFBgcICQoLDA0ODw"}"#.to_owned(),
        r#"{"kdf":{"alg":"argon2id","v":19,"m":65536,"t":3,"p":4}}"#.to_owned(),
        params_body("!!!not-base64!!!", "argon2id", 19, 65_536, 3, 4),
        r#"{"salt":"AAECAwQFBgcICQoLDA0ODw","kdf":null}"#.to_owned(),
        r#"{"salt":"AAECAwQFBgcICQoLDA0ODw","kdf":{"alg":"argon2id"}}"#.to_owned(),
        r#"{"salt":"AAECAwQFBgcICQoLDA0ODw","kdf":{"alg":"argon2id","v":19,"m":"big","t":3,"p":4}}"#.to_owned(),
    ] {
        assert!(
            matches!(
                checked_params(&res(200, &body), None),
                Err(ParamsError::Malformed)
            ),
            "{body:?} refuses as malformed"
        );
    }
}

#[test]
fn checked_params_ceiling_beats_pin() {
    let pins = pin_accepted(&Pins::empty(), "Wulan Dewi", &KDF_CEILING).expect("the ceiling pins");
    let pin = pinned(&pins, "Wulan Dewi").expect("the pin holds");
    let body = params_at(262_145, 10, 4);
    assert!(matches!(
        checked_params(&res(200, &body), Some(&pin)),
        Err(ParamsError::Kdf(KdfError::Invalid))
    ));
    assert_eq!(pinned(&pins, "Wulan Dewi"), Some(KDF_CEILING));
}

#[test]
fn signup_request_builds_full_body() {
    let salt = [3u8; SALT_LEN];
    let auth = auth_key(0xA5);
    let rec = recovery_auth(0xCC);
    let req = signup_request(&Signup {
        challenge: "ch-9f2k",
        login: "Ada Lovelace",
        salt: &salt,
        kdf: &KDF_FLOOR,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: b"KSY1test",
        wrap_rec: b"KSY1test",
        platform: Platform::Linux,
    });
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/sign-up");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "challenge").as_deref(),
        Some("ch-9f2k")
    );
    let login = strict::object_field(&map, "login").expect("a login object");
    assert_eq!(strict::string(&login, "kind").as_deref(), Some("username"));
    assert_eq!(
        strict::string(&login, "value").as_deref(),
        Some("Ada Lovelace")
    );
    assert_eq!(
        from_b64url(&strict::string(&map, "salt").expect("a salt")).as_deref(),
        Some(salt.as_slice())
    );
    let kdf = strict::object_field(&map, "kdf").expect("a kdf object");
    assert_eq!(strict::string(&kdf, "alg").as_deref(), Some("argon2id"));
    assert_eq!(strict::integer(&kdf, "v"), Some(19));
    assert_eq!(strict::integer(&kdf, "m"), Some(65_536));
    assert_eq!(strict::integer(&kdf, "t"), Some(3));
    assert_eq!(strict::integer(&kdf, "p"), Some(4));
    assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
    assert_eq!(
        from_b64url(&strict::string(&map, "recoveryAuth").expect("recoveryAuth")).as_deref(),
        Some([0xCCu8; 32].as_slice())
    );
    let wrap = strict::object_field(&map, "wrap").expect("a wrap object");
    assert_eq!(strict::string(&wrap, "pw").as_deref(), Some(WRAP8));
    assert_eq!(strict::string(&wrap, "rec").as_deref(), Some(WRAP8));
    let device = strict::object_field(&map, "device").expect("a device object");
    assert_eq!(
        strict::string(&device, "platform").as_deref(),
        Some("linux")
    );
}

#[test]
fn signup_number_login_kind() {
    let salt = [3u8; SALT_LEN];
    let auth = auth_key(0xA5);
    let rec = recovery_auth(0xCC);
    let req = signup_request(&Signup {
        challenge: "ch-9f2k",
        login: "1234 5678 9012 3456",
        salt: &salt,
        kdf: &KDF_FLOOR,
        auth_key: &auth,
        recovery_auth: &rec,
        wrap_pw: b"KSY1test",
        wrap_rec: b"KSY1test",
        platform: Platform::Android,
    });
    let map = sent(sent_json(&req));
    let login = strict::object_field(&map, "login").expect("a login object");
    assert_eq!(strict::string(&login, "kind").as_deref(), Some("number"));
    assert_eq!(
        strict::string(&login, "value").as_deref(),
        Some("1234567890123456")
    );
}

#[test]
fn parse_signup_reads_ids_token_and_account() {
    let body = format!(
        r#"{{"accountId":"{ID_A}","deviceId":"{ID_B}","token":"{token}","account":{ACCOUNT}}}"#,
        token = token()
    );
    let up = parse_signup(&res(201, &body)).expect("the 201 parses");
    assert_eq!(up.account_id, ID_A);
    assert_eq!(up.device_id, ID_B);
    assert_eq!(up.token.expose(), token());
    assert_eq!(up.account.id, ID_A);
    assert_eq!(
        up.account.state,
        crate::hosted::account::AccountState::Trial
    );
}

#[test]
fn parse_signup_refuses_bad_ids_and_token() {
    let good = token();
    for (account_id, device_id, token) in [
        ("nope", ID_B, good.as_str()),
        (ID_A, "NOPE", good.as_str()),
        (ID_A, ID_B, "ks1_short"),
        (
            ID_A,
            ID_B,
            "ks2_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        ),
        (
            ID_A,
            ID_B,
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        ),
    ] {
        let body = format!(
            r#"{{"accountId":"{account_id}","deviceId":"{device_id}","token":"{token}","account":{ACCOUNT}}}"#
        );
        assert!(
            matches!(
                parse_signup(&res(201, &body)),
                Err(HostedError::Refused(201))
            ),
            "{account_id}/{device_id}/{token} refuses"
        );
    }
    let body = format!(r#"{{"accountId":"{ID_A}","deviceId":"{ID_B}","token":"{good}"}}"#,);
    assert!(matches!(
        parse_signup(&res(201, &body)),
        Err(HostedError::Refused(201))
    ));
}

#[test]
fn signin_request_builds_body_and_replace() {
    let auth = auth_key(0xA5);
    let req = signin_request("Ada Lovelace", &auth, Platform::MacOs, None);
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/sign-in");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "login").as_deref(),
        Some("Ada Lovelace")
    );
    assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
    assert_eq!(strict::raw(&map, "replaceDevice"), None);
    let req = signin_request("Ada Lovelace", &auth, Platform::MacOs, Some(ID_B));
    let map = sent(sent_json(&req));
    assert_eq!(strict::string(&map, "replaceDevice").as_deref(), Some(ID_B));
}

#[test]
fn parse_signin_reads_wrap_and_account() {
    let body = format!(
        r#"{{"accountId":"{ID_A}","deviceId":"{ID_B}","token":"{token}","wrap":{{"pw":"{WRAP8}"}},"account":{ACCOUNT}}}"#,
        token = token()
    );
    let ink = parse_signin(&res(200, &body)).expect("the 200 parses");
    assert_eq!(ink.account_id, ID_A);
    assert_eq!(ink.device_id, ID_B);
    assert_eq!(ink.token.expose(), token());
    assert_eq!(ink.wrap_pw.as_slice(), b"KSY1test");
    assert_eq!(ink.account.id, ID_A);
}

#[test]
fn parse_signin_refuses_bad_wrap() {
    for wrap in [to_b64url(&[]), "!!!".to_owned(), to_b64url(&[1u8; 4097])] {
        let body = format!(
            r#"{{"accountId":"{ID_A}","deviceId":"{ID_B}","token":"{token}","wrap":{{"pw":"{wrap}"}},"account":{ACCOUNT}}}"#,
            token = token()
        );
        assert!(
            matches!(
                parse_signin(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "wrap {wrap:?} refuses"
        );
    }
}

#[test]
fn recover_begin_request_round_trip() {
    let req = recover_begin_request("Ada Lovelace", &recovery_auth(0xCC));
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/recover/begin");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "login").as_deref(),
        Some("Ada Lovelace")
    );
    assert_eq!(
        from_b64url(&strict::string(&map, "recoveryAuth").expect("recoveryAuth")).as_deref(),
        Some([0xCCu8; 32].as_slice())
    );
}

#[test]
fn parse_recover_begin_reads_ticket_and_wrap() {
    let body = format!(
        r#"{{"accountId":"{ID_A}","ticket":"sealed-ticket-1","wrap":{{"rec":"{WRAP8}"}}}}"#
    );
    let begun = parse_recover_begin(&res(200, &body)).expect("the 200 parses");
    assert_eq!(begun.account_id, ID_A);
    assert_eq!(begun.ticket.expose(), "sealed-ticket-1");
    assert_eq!(begun.wrap_rec.as_slice(), b"KSY1test");
    for body in [
        format!(r#"{{"accountId":"{ID_A}","wrap":{{"rec":"{WRAP8}"}}}}"#),
        format!(r#"{{"accountId":"{ID_A}","ticket":"","wrap":{{"rec":"{WRAP8}"}}}}"#),
    ] {
        assert!(
            matches!(
                parse_recover_begin(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
}

#[test]
fn recover_finish_request_round_trip() {
    let started = parse_recover_begin(&res(
        200,
        &format!(
            r#"{{"accountId":"{ID_A}","ticket":"sealed-ticket-1","wrap":{{"rec":"{WRAP8}"}}}}"#
        ),
    ))
    .expect("the begin parses");
    let salt = [5u8; SALT_LEN];
    let req = recover_finish_request(&RecoverFinish {
        ticket: &started.ticket,
        salt: &salt,
        kdf: &KDF_FLOOR,
        auth_key: &auth_key(0xA5),
        wrap_pw: b"KSY1test",
        recovery: None,
        platform: Platform::Ios,
    });
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/recover/finish");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "ticket").as_deref(),
        Some("sealed-ticket-1")
    );
    assert_eq!(
        from_b64url(&strict::string(&map, "salt").expect("a salt")).as_deref(),
        Some(salt.as_slice())
    );
    let kdf = strict::object_field(&map, "kdf").expect("a kdf object");
    assert_eq!(strict::integer(&kdf, "m"), Some(65_536));
    assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
    let wrap = strict::object_field(&map, "wrap").expect("a wrap object");
    assert_eq!(strict::string(&wrap, "pw").as_deref(), Some(WRAP8));
    assert_eq!(strict::raw(&map, "recovery"), None);
}

#[test]
fn recover_finish_request_carries_new_pair() {
    let started = parse_recover_begin(&res(
        200,
        &format!(
            r#"{{"accountId":"{ID_A}","ticket":"sealed-ticket-1","wrap":{{"rec":"{WRAP8}"}}}}"#
        ),
    ))
    .expect("the begin parses");
    let salt = [5u8; SALT_LEN];
    let req = recover_finish_request(&RecoverFinish {
        ticket: &started.ticket,
        salt: &salt,
        kdf: &KDF_FLOOR,
        auth_key: &auth_key(0xA5),
        wrap_pw: b"KSY1test",
        recovery: Some(RecoveryPair {
            recovery_auth: &recovery_auth(0xCC),
            wrap_rec: b"KSY1test",
        }),
        platform: Platform::Web,
    });
    let map = sent(sent_json(&req));
    let recovery = strict::object_field(&map, "recovery").expect("a recovery object");
    assert_eq!(
        from_b64url(&strict::string(&recovery, "recoveryAuth").expect("recoveryAuth")).as_deref(),
        Some([0xCCu8; 32].as_slice())
    );
    let wrap = strict::object_field(&recovery, "wrap").expect("a rec wrap");
    assert_eq!(strict::string(&wrap, "rec").as_deref(), Some(WRAP8));
}

#[test]
fn parse_recover_finish_reads_device_token_and_account() {
    let body = format!(
        r#"{{"deviceId":"{ID_B}","token":"{token}","account":{ACCOUNT}}}"#,
        token = token()
    );
    let done = parse_recover_finish(&res(200, &body)).expect("the 200 parses");
    assert_eq!(done.device_id, ID_B);
    assert_eq!(done.token.expose(), token());
    assert_eq!(done.account.id, ID_A);
}

#[test]
fn password_request_round_trip() {
    let salt = [7u8; SALT_LEN];
    for sign_out in [false, true] {
        let req = password_request(
            &auth_key(0xA5),
            &salt,
            &KDF_FLOOR,
            &auth_key(0x5A),
            b"KSY1test",
            sign_out,
        );
        assert_eq!(req.method(), Method::Post);
        assert_eq!(req.path(), "/v1/auth/password");
        let map = sent(sent_json(&req));
        assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
        assert_eq!(
            from_b64url(&strict::string(&map, "salt").expect("a salt")).as_deref(),
            Some(salt.as_slice())
        );
        let kdf = strict::object_field(&map, "kdf").expect("a kdf object");
        assert_eq!(strict::string(&kdf, "alg").as_deref(), Some("argon2id"));
        assert_eq!(
            from_b64url(&strict::string(&map, "newAuthKey").expect("newAuthKey")).as_deref(),
            Some([0x5Au8; 32].as_slice())
        );
        let wrap = strict::object_field(&map, "wrap").expect("a wrap object");
        assert_eq!(strict::string(&wrap, "pw").as_deref(), Some(WRAP8));
        assert_eq!(strict::boolean(&map, "signOutOthers"), Some(sign_out));
    }
}

#[test]
fn recovery_request_round_trip() {
    let req = recovery_request(&auth_key(0xA5), &recovery_auth(0xCC), b"KSY1test");
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/recovery");
    let map = sent(sent_json(&req));
    assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
    assert_eq!(
        from_b64url(&strict::string(&map, "recoveryAuth").expect("recoveryAuth")).as_deref(),
        Some([0xCCu8; 32].as_slice())
    );
    let wrap = strict::object_field(&map, "wrap").expect("a wrap object");
    assert_eq!(strict::string(&wrap, "rec").as_deref(), Some(WRAP8));
    assert!(parse_empty(&res(204, "")).is_ok());
    assert!(matches!(
        parse_empty(&res(204, "{}")),
        Err(HostedError::Refused(204))
    ));
}

#[test]
fn device_builders_spell_their_routes() {
    let req = devices_request();
    assert_eq!(req.method(), Method::Get);
    assert_eq!(req.path(), "/v1/devices");
    let req = device_patch_request(ID_B, b"hello");
    assert_eq!(req.method(), Method::Patch);
    assert_eq!(req.path(), format!("/v1/devices/{ID_B}"));
    let map = sent(sent_json(&req));
    assert_eq!(
        from_b64url(&strict::string(&map, "label").expect("a label")).as_deref(),
        Some(b"hello".as_slice())
    );
    let req = device_delete_request(ID_B);
    assert_eq!(req.method(), Method::Delete);
    assert_eq!(req.path(), format!("/v1/devices/{ID_B}"));
    assert_eq!(req.body(), &RequestBody::None);
}

const DEVICES: &str = r#"{"devices":[{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","platform":"linux","label":null,"createdDay":"2026-11-01","seenDay":"2026-11-11","current":true},{"id":"bbbbbbbbbbbbbbbbbbbbbbbbba","platform":"android","label":"aGVsbG8","createdDay":"2026-11-02","seenDay":"2026-11-10","current":false}]}"#;

#[test]
fn parse_devices_reads_rows() {
    let devices = parse_devices(&res(200, DEVICES)).expect("the 200 parses");
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].id, ID_A);
    assert_eq!(devices[0].platform, Platform::Linux);
    assert!(devices[0].label.is_none());
    assert_eq!(devices[0].created_day, "2026-11-01");
    assert_eq!(devices[0].seen_day, "2026-11-11");
    assert!(devices[0].current);
    assert_eq!(devices[1].id, ID_B);
    assert_eq!(devices[1].platform, Platform::Android);
    assert_eq!(
        devices[1].label.as_ref().map(|label| label.as_slice()),
        Some(b"hello".as_slice())
    );
    assert!(!devices[1].current);
}

#[test]
fn parse_devices_refuses_bad_rows() {
    let row = |id: &str, platform: &str, label: &str, day: &str| {
        format!(
            r#"{{"devices":[{{"id":"{id}","platform":"{platform}","label":{label},"createdDay":"{day}","seenDay":"2026-11-11","current":true}}]}}"#
        )
    };
    for body in [
        row("nope", "linux", "null", "2026-11-01"),
        row(ID_A, "amiga", "null", "2026-11-01"),
        row(ID_A, "linux", "null", "2026-1-1"),
        row(
            ID_A,
            "linux",
            &format!(r#""{}""#, to_b64url(&[1u8; 1025])),
            "2026-11-01",
        ),
        r#"{"devices":[{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa"}]}"#.to_owned(),
        r#"{"devices":null}"#.to_owned(),
    ] {
        assert!(
            matches!(
                parse_devices(&res(200, &body)),
                Err(HostedError::Refused(200))
            ),
            "{body:?} refuses"
        );
    }
    assert!(
        parse_devices(&res(200, r#"{"devices":[]}"#))
            .expect("empty parses")
            .is_empty()
    );
}

#[test]
fn parse_flow_devices_reads_409_list() {
    let body = format!(
        r#"{{"error":"device_limit","devices":{}}}"#,
        &DEVICES[11..DEVICES.len() - 1]
    );
    let devices = parse_flow_devices(body.as_bytes()).expect("the 409 parses");
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].id, ID_A);
    assert!(parse_flow_devices(br#"{"error":"login_taken"}"#).is_none());
    assert!(parse_flow_devices(br#"{"error":"device_limit"}"#).is_none());
    assert!(parse_flow_devices(br#"{"error":"device_limit","devices":[{}]}"#).is_none());
    assert!(parse_flow_devices(b"oops").is_none());
}

#[test]
fn redeem_request_and_response() {
    let req = redeem_request("KALEM-2027-ALPHA");
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/redeem");
    let map = sent(sent_json(&req));
    assert_eq!(
        strict::string(&map, "code").as_deref(),
        Some("KALEM-2027-ALPHA")
    );
    let body = format!(r#"{{"account":{ACCOUNT}}}"#);
    let account = parse_redeem(&res(200, &body)).expect("the 200 parses");
    assert_eq!(account.id, ID_A);
    assert!(matches!(
        parse_redeem(&res(200, r#"{}"#)),
        Err(HostedError::Refused(200))
    ));
}

#[test]
fn billing_request_and_response() {
    let req = billing_request();
    assert_eq!(req.method(), Method::Get);
    assert_eq!(req.path(), "/v1/billing");
    let billing = parse_billing(&res(
        200,
        r#"{"subscriptions":[{"status":"active","until":1796112000000,"endedAt":null},{"status":"canceled","until":1793512000000,"endedAt":1793500000000}]}"#,
    ))
    .expect("the 200 parses");
    assert_eq!(billing.subscriptions.len(), 2);
    assert_eq!(billing.subscriptions[0].status, "active");
    assert_eq!(billing.subscriptions[0].until.as_u64(), 1_796_112_000_000);
    assert_eq!(billing.subscriptions[0].ended_at, None);
    assert_eq!(
        billing.subscriptions[1].ended_at.map(|at| at.as_u64()),
        Some(1_793_500_000_000)
    );
    assert!(matches!(
        parse_billing(&res(
            200,
            r#"{"subscriptions":[{"status":"active","until":1}]}"#
        )),
        Err(HostedError::Refused(200))
    ));
}

#[test]
fn portal_request_and_response() {
    let req = portal_request();
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/billing/portal");
    let portal = parse_portal(&res(200, r#"{"url":"https://billing.kalem.ink/p/abc"}"#))
        .expect("the 200 parses");
    assert_eq!(portal.url, "https://billing.kalem.ink/p/abc");
    assert!(matches!(
        parse_portal(&res(200, r#"{"url":""}"#)),
        Err(HostedError::Refused(200))
    ));
}

#[test]
fn signout_request_builds_post() {
    let req = signout_request();
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/auth/sign-out");
    assert_eq!(req.body(), &RequestBody::None);
    assert!(parse_empty(&res(204, "")).is_ok());
}

#[test]
fn account_delete_builds_with_authkey() {
    let req = account_delete_request(&auth_key(0xA5));
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), "/v1/account/delete");
    let map = sent(sent_json(&req));
    assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
    assert!(parse_empty(&res(202, "")).is_ok());
}

#[test]
fn vault_delete_builds_and_parses_purge_on() {
    let req = vault_delete_request(ID_A, &auth_key(0xA5));
    assert_eq!(req.method(), Method::Post);
    assert_eq!(req.path(), format!("/v1/vaults/{ID_A}/delete"));
    let map = sent(sent_json(&req));
    assert_eq!(strict::string(&map, "authKey").as_deref(), Some(KEY_A5));
    let purge = parse_purge_on(&res(202, r#"{"purgeOn":1794112000000}"#)).expect("the 202 parses");
    assert_eq!(purge.as_u64(), 1_794_112_000_000);
}

#[test]
fn recovery_kit_shows_login_and_key() {
    let r = RecoveryR::from_bytes(Zeroizing::new([0x11; 16]));
    let kit = RecoveryKit::new("1234 5678 9012 3456", r);
    assert_eq!(kit.login_display, "1234 5678 9012 3456");
    let shown = kit.key_text();
    assert_eq!(shown.len(), 34);
    for (i, ch) in shown.chars().enumerate() {
        if i % 5 == 4 {
            assert_eq!(ch, '-', "group {i} joins with -");
        } else {
            assert!(
                ch.is_ascii_uppercase() || ch.is_ascii_digit(),
                "upper-case Crockford, not {ch}"
            );
            assert!(!"ILOU".contains(ch), "no I, L, O, or U");
        }
    }
    let back = decode_recovery(&shown).expect("the shown key parses");
    assert_eq!(encode_recovery(&back).as_str(), shown.as_str());
    let r = RecoveryR::from_bytes(Zeroizing::new([0x22; 16]));
    let kit = RecoveryKit::new("Ada Lovelace", r);
    assert_eq!(kit.login_display, "Ada Lovelace");
}

#[test]
fn pins_round_trip() {
    let pins = pin_accepted(&Pins::empty(), "Wulan Dewi", &KDF_FLOOR).expect("the first pins");
    let pins = pin_accepted(
        &pins,
        "1234 5678 9012 3456",
        &KdfParams {
            m: 131_072,
            t: 4,
            p: 4,
        },
    )
    .expect("the second pins");
    let text = pins_json(&pins);
    let map = strict::object(text.as_bytes()).expect("pins are JSON");
    assert_eq!(strict::integer(&map, "v"), Some(1));
    let back = parse_pins(&text).expect("pins parse back");
    assert_eq!(back, pins);
    assert_eq!(pinned(&back, "Wulan Dewi"), Some(KDF_FLOOR));
    assert_eq!(
        pinned(&back, "1234567890123456"),
        Some(KdfParams {
            m: 131_072,
            t: 4,
            p: 4
        })
    );
    let newer = text.replace(r#""v":1"#, r#""v":1,"next":{"x":1}"#);
    assert_eq!(parse_pins(&newer).expect("forward-compatible"), pins);
}

#[test]
fn pins_never_hold_logins() {
    let pins = pin_accepted(&Pins::empty(), "Wulan Dewi", &KDF_FLOOR).expect("a username pins");
    let pins = pin_accepted(&pins, "1234 5678 9012 3456", &KDF_FLOOR).expect("a number pins");
    let text = pins_json(&pins);
    assert!(!text.contains("Wulan Dewi"));
    assert!(!text.contains("wulan dewi"));
    assert!(!text.contains("1234567890123456"));
    assert!(!text.contains("1234 5678 9012 3456"));
}

#[test]
fn pin_key_is_canonical() {
    let (a, b, c) = (
        pin_key("Wulan Dewi"),
        pin_key("wulan dewi"),
        pin_key("  WULAN   DEWI "),
    );
    assert!(a.is_some() && a == b && b == c);
    assert_eq!(pin_key("1234 5678 9012 3456"), pin_key("1234567890123456"));
    assert_ne!(pin_key("Wulan Dewi"), pin_key("Wulan Dewa"));
}

#[test]
fn pin_accepted_only_after_accept_and_never_decreases() {
    let login = "Wulan Dewi";
    let floor = pin_accepted(&Pins::empty(), login, &KDF_FLOOR).expect("fresh pins");
    let higher = KdfParams {
        m: 131_072,
        t: 4,
        p: 4,
    };
    let raised = pin_accepted(&floor, login, &higher).expect("a rise pins");
    assert_eq!(pinned(&raised, login), Some(higher));
    for (params, weak) in [
        (
            KdfParams {
                m: 65_535,
                t: 3,
                p: 4,
            },
            true,
        ),
        (
            KdfParams {
                m: 262_145,
                t: 4,
                p: 4,
            },
            false,
        ),
        (KDF_FLOOR, false),
        (
            KdfParams {
                m: 131_072,
                t: 3,
                p: 4,
            },
            false,
        ),
    ] {
        let out = pin_accepted(&raised, login, &params);
        if weak {
            assert!(matches!(out, Err(KdfError::TooWeak)), "too weak refuses");
        } else {
            assert!(out.is_err(), "a bad pin refuses");
        }
    }
    assert_eq!(pinned(&raised, login), Some(higher));
    assert!(pin_accepted(&raised, "ab", &higher).is_err());
}

#[test]
fn unpin_drops_only_that_login() {
    let floor = KDF_FLOOR;
    let pins = pin_accepted(&Pins::empty(), "Wulan Dewi", &floor).expect("a pin");
    let pins = pin_accepted(&pins, "Bimo Sakti", &floor).expect("a second pin");
    let dropped = unpin(&pins, "wulan dewi");
    assert_eq!(pinned(&dropped, "Wulan Dewi"), None);
    assert_eq!(pinned(&dropped, "Bimo Sakti"), Some(floor));
    assert_eq!(pinned(&pins, "Wulan Dewi"), Some(floor));
    assert_eq!(unpin(&dropped, "nobody here"), dropped);
    assert_eq!(unpin(&dropped, "ab"), dropped);
}

#[test]
fn parse_pins_refuses() {
    let key = to_b64url(&pin_key("Wulan Dewi").expect("a key"));
    let good = format!(r#"{{"v":1,"pins":{{"{key}":{{"m":65536,"t":3,"p":4}}}}}}"#);
    assert!(parse_pins(&good).is_ok());
    for body in [
        "".to_owned(),
        "oops".to_owned(),
        "[1]".to_owned(),
        r#"{"pins":{}}"#.to_owned(),
        r#"{"v":1}"#.to_owned(),
        format!(r#"{{"v":1,"pins":{{"{key}":{{"m":65536,"t":3}}}}}}"#),
        r#"{"v":1,"pins":{"!!!":{"m":65536,"t":3,"p":4}}}"#.to_owned(),
        format!(r#"{{"v":1,"pins":{{"{key}":{{"m":0,"t":3,"p":4}}}}}}"#),
    ] {
        assert!(
            matches!(parse_pins(&body), Err(PinsError::Malformed)),
            "{body:?} refuses as malformed"
        );
    }
    for v in ["2", "0", r#""1""#] {
        let body = good.replace(r#""v":1"#, &format!(r#""v":{v}"#));
        let out = parse_pins(&body);
        if v == r#""1""# {
            assert!(matches!(out, Err(PinsError::Malformed)), "{body:?}");
        } else {
            assert!(matches!(out, Err(PinsError::Version)), "{body:?}");
        }
    }
}

#[test]
fn pins_fold_refused() {
    assert_eq!(pin_key("ab"), None);
    assert_eq!(pinned(&Pins::empty(), "ab"), None);
    assert!(matches!(
        pin_accepted(&Pins::empty(), "ab", &KDF_FLOOR),
        Err(KdfError::Invalid)
    ));
}

#[test]
fn auth_errors_carry_no_secrets() {
    let tok = token();
    let secrets = [
        KEY_A5,
        tok.as_str(),
        "sealed-ticket-9917",
        WRAP8,
        SALT16,
        "rahasia-login-7741",
        ID_A,
    ];
    let mut renderings = Vec::new();
    for body in [
        params_at(65_535, 3, 4),
        params_at(262_145, 3, 4),
        params_at(65_536, 3, 5),
        params_body(SALT16, "argon2i", 19, 65_536, 3, 4),
        "oops".to_owned(),
    ] {
        let err = checked_params(&res(200, &body), None).expect_err("refused");
        renderings.push(format!("{err:?} {err}"));
    }
    let pin = KdfParams {
        m: 131_072,
        t: 4,
        p: 4,
    };
    let err =
        checked_params(&res(200, &params_at(65_536, 3, 4)), Some(&pin)).expect_err("decreased");
    renderings.push(format!("{err:?} {err}"));
    for body in [
        format!(r#"{{"token":"{}","oops":true}}"#, token()),
        format!(r#"{{"login":"rahasia-login-7741","authKey":"{KEY_A5}"}}"#),
    ] {
        match parse_signup(&res(201, &body)) {
            Err(err) => renderings.push(format!("{err}")),
            Ok(_) => panic!("refused"),
        }
        match parse_signin(&res(200, &body)) {
            Err(err) => renderings.push(format!("{err}")),
            Ok(_) => panic!("refused"),
        }
    }
    for err in [PinsError::Malformed, PinsError::Version] {
        renderings.push(format!("{err:?} {err}"));
    }
    for rendering in &renderings {
        for secret in &secrets {
            assert!(
                !rendering.contains(*secret),
                "{rendering:?} leaks {secret:?}"
            );
        }
    }
    assert!(!renderings.is_empty());
}

#[test]
fn secret_wrappers_never_print() {
    let hidden = Zeroizing::new(String::from("S3cr3t-Password-9917"));
    assert!(!format!("{hidden:?}").contains("S3cr3t-Password-9917"));
    let hidden = Zeroizing::new(vec![0xA5u8; 32]);
    assert!(!format!("{hidden:?}").contains("A5"));
}
