use super::*;
use crate::sync::http::Http;
use crate::sync::stub::{Answer, Stub};
use kalem_sync_engine::hosted::auth::Signup;

#[derive(Clone, Copy)]
enum Builder {
    Meta,
    Challenge,
    ChallengePoll,
    Params,
    Signup,
    Signin,
    RecoverBegin,
    RecoverFinish,
    Account,
    Vaults,
    Ticket,
    Devices,
    DevicePatch,
    DeviceDelete,
    Redeem,
    Billing,
    Portal,
    Password,
    Recovery,
    Signout,
    AccountDelete,
    VaultDelete,
    KProjectRead,
    KProjectWrite,
    VaultsPoll,
    VaultCreate,
}

struct Kit {
    auth: AuthKey,
    rec: RecoveryAuth,
    account: AccountKey,
    salt: [u8; SALT_LEN],
    kdf: KdfParams,
    ticket: Ticket,
    kproject: Vec<u8>,
    khash: String,
}

fn kit() -> Kit {
    let account = account_key();
    let meta = project_meta();
    let sealed = seal_project(&account, VAULT, &meta).expect("a test seal");
    let begun = must(parse_recover_begin(&canned(
        200,
        &[],
        format!(
            r#"{{"accountId":"{}","ticket":"{TICKET_TEXT}","wrap":{{"rec":"{}"}}}}"#,
            id('q'),
            wrap_text()
        )
        .as_bytes(),
    )));
    Kit {
        auth: auth_key(),
        rec: recovery_auth(),
        account,
        salt: [3u8; SALT_LEN],
        kdf: kdf(),
        ticket: begun.ticket,
        khash: hex256(sealed.sha256()),
        kproject: sealed.bytes().to_vec(),
    }
}

fn serve(builder: Builder, kproject: &[u8], khash: &str) -> Answer {
    let token = token_text();
    let wrap = wrap_text();
    let trial = account_json("trial", "null", "[]");
    let salt = kalem_sync_engine::crypto::encoding::to_b64url(&[7u8; 16]);
    match builder {
        Builder::Meta => Answer::json(200, &meta_json("0.1.0-alpha.1", "[]")),
        Builder::Challenge => Answer::json(
            201,
            r#"{"id":"ch-9f2k","url":"https://sync.kalem.ink/challenge#ch-9f2k"}"#,
        ),
        Builder::ChallengePoll => Answer::json(200, r#"{"passed":true}"#),
        Builder::Params => Answer::json(
            200,
            &format!(
                r#"{{"salt":"{salt}","kdf":{{"alg":"argon2id","v":19,"m":65536,"t":3,"p":4}}}}"#
            ),
        ),
        Builder::Signup => Answer::json(
            201,
            &format!(
                r#"{{"accountId":"{}","deviceId":"{}","token":"{token}","account":{trial}}}"#,
                id('q'),
                id('r')
            ),
        ),
        Builder::Signin => Answer::json(
            200,
            &format!(
                r#"{{"accountId":"{}","deviceId":"{}","token":"{token}","wrap":{{"pw":"{wrap}"}},"account":{trial}}}"#,
                id('q'),
                id('r')
            ),
        ),
        Builder::RecoverBegin => Answer::json(
            200,
            &format!(
                r#"{{"accountId":"{}","ticket":"{TICKET_TEXT}","wrap":{{"rec":"{wrap}"}}}}"#,
                id('q')
            ),
        ),
        Builder::RecoverFinish => Answer::json(
            200,
            &format!(
                r#"{{"deviceId":"{}","token":"{token}","account":{trial}}}"#,
                id('r')
            ),
        ),
        Builder::Account | Builder::Redeem => {
            if matches!(builder, Builder::Account) {
                Answer::json(200, &trial)
            } else {
                Answer::json(200, &format!(r#"{{"account":{trial}}}"#))
            }
        }
        Builder::Vaults | Builder::VaultsPoll => Answer::json(200, r#"{"vaults":[],"next":null}"#),
        Builder::Ticket => Answer::json(200, &format!(r#"{{"ticket":"{TICKET_TEXT}"}}"#)),
        Builder::Devices => Answer::json(200, r#"{"devices":[]}"#),
        Builder::DevicePatch | Builder::DeviceDelete => Answer::status(204),
        Builder::Billing => Answer::json(200, r#"{"subscriptions":[]}"#),
        Builder::Portal => Answer::json(200, r#"{"url":"https://billing.kalem.ink/p/9f2k"}"#),
        Builder::Password | Builder::Recovery | Builder::Signout => Answer::status(204),
        Builder::AccountDelete => Answer::status(202),
        Builder::VaultDelete => Answer::json(202, r#"{"purgeOn":1794709600000}"#),
        Builder::KProjectRead => Answer::status(200)
            .header("ETag", "\"1\"")
            .header("Kalem-Parts", "1")
            .header("Kalem-Hash", khash)
            .body(kproject.to_vec()),
        Builder::KProjectWrite => Answer::json(
            201,
            r#"{"object":{"key":"k/project","version":"1","size":100,"hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","parts":1,"modified":1799150400000}}"#,
        ),
        Builder::VaultCreate => Answer::status(201).header("Kalem-Vault-Epoch", "fixture-epoch"),
    }
}

fn invoke(
    builder: Builder,
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    kit: &Kit,
) -> Result<(), FlowError> {
    use kalem_sync_engine::hosted::auth::RecoverFinish;
    match builder {
        Builder::Meta => meta(http, gov, now).map(|_| ()),
        Builder::Challenge => challenge(http, gov, now).map(|_| ()),
        Builder::ChallengePoll => challenge_poll(http, gov, now, "ch-9f2k").map(|_| ()),
        Builder::Params => params(http, gov, now, "writer", None).map(|_| ()),
        Builder::Signup => {
            let args = Signup {
                challenge: "ch-9f2k",
                login: "writer",
                salt: &kit.salt,
                kdf: &kit.kdf,
                auth_key: &kit.auth,
                recovery_auth: &kit.rec,
                wrap_pw: b"pw",
                wrap_rec: b"rec",
                platform: Platform::Linux,
            };
            signup(http, gov, now, &args).map(|_| ())
        }
        Builder::Signin => {
            signin(http, gov, now, "writer", &kit.auth, Platform::Linux, None).map(|_| ())
        }
        Builder::RecoverBegin => recover_begin(http, gov, now, "writer", &kit.rec).map(|_| ()),
        Builder::RecoverFinish => {
            let args = RecoverFinish {
                ticket: &kit.ticket,
                salt: &kit.salt,
                kdf: &kit.kdf,
                auth_key: &kit.auth,
                wrap_pw: b"new-wrap-pw",
                recovery: None,
                platform: Platform::Linux,
            };
            recover_finish(http, gov, now, &args).map(|_| ())
        }
        Builder::Account => account(http, gov, now, TOKEN).map(|_| ()),
        Builder::Vaults => vaults_list(http, gov, now, TOKEN).map(|_| ()),
        Builder::Ticket => ticket(http, gov, now, TOKEN).map(|_| ()),
        Builder::Devices => devices(http, gov, now, TOKEN).map(|_| ()),
        Builder::DevicePatch => device_patch(http, gov, now, TOKEN, &id('r'), b"label").map(|_| ()),
        Builder::DeviceDelete => device_delete(http, gov, now, TOKEN, &id('s')).map(|_| ()),
        Builder::Redeem => redeem(http, gov, now, TOKEN, "KALEM-CODE").map(|_| ()),
        Builder::Billing => billing(http, gov, now, TOKEN).map(|_| ()),
        Builder::Portal => portal(http, gov, now, TOKEN).map(|_| ()),
        Builder::Password => {
            let new = auth_key();
            password(
                http, gov, now, TOKEN, &kit.auth, &kit.salt, &kit.kdf, &new, b"wrap", false,
            )
            .map(|_| ())
        }
        Builder::Recovery => {
            let rotated = recovery_auth();
            recovery(http, gov, now, TOKEN, &kit.auth, &rotated, b"wrap").map(|_| ())
        }
        Builder::Signout => signout(http, gov, now, TOKEN).map(|_| ()),
        Builder::AccountDelete => account_delete(http, gov, now, TOKEN, &kit.auth).map(|_| ()),
        Builder::VaultDelete => vault_delete(http, gov, now, TOKEN, VAULT, &kit.auth).map(|_| ()),
        Builder::KProjectRead => {
            read_kproject(http, gov, now, VAULT, TOKEN, &kit.account).map(|_| ())
        }
        Builder::KProjectWrite => {
            let meta = project_meta();
            write_kproject(
                http,
                gov,
                now,
                VAULT,
                TOKEN,
                &kit.account,
                &meta,
                &Cond::IfNoneMatchAny,
            )
            .map(|_| ())
        }
        Builder::VaultsPoll => vaults_poll(http, gov, now, TOKEN, Some("\"etag-1\"")).map(|_| ()),
        Builder::VaultCreate => {
            vault_create(http, gov, now, TOKEN, &id('u'), &|| id('v')).map(|_| ())
        }
    }
}

fn check_cell(stop: StopKind, builder: Builder, sent: bool) {
    let kit = kit();
    let stub = Stub::start({
        let kproject = kit.kproject.clone();
        let khash = kit.khash.clone();
        move |_| serve(builder, &kproject, &khash)
    });
    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    gov.lock().set_stop(stop);
    let out = invoke(builder, &http, &gov, Millis::from_u64(NOW), &kit);
    if sent {
        out.expect("the builder sends under the stop");
        assert_eq!(stub.seen().len(), 1);
    } else {
        let err = out.flow_err("the builder refuses under the stop");
        assert!(matches!(err, FlowError::Refused { .. }));
        assert!(stub.seen().is_empty());
    }
}

#[test]
fn stop_426_sends_meta() {
    check_cell(StopKind::ClientTooOld, Builder::Meta, true);
}

#[test]
fn stop_426_refuses_challenge() {
    check_cell(StopKind::ClientTooOld, Builder::Challenge, false);
}

#[test]
fn stop_426_refuses_challenge_poll() {
    check_cell(StopKind::ClientTooOld, Builder::ChallengePoll, false);
}

#[test]
fn stop_426_refuses_params() {
    check_cell(StopKind::ClientTooOld, Builder::Params, false);
}

#[test]
fn stop_426_refuses_signup() {
    check_cell(StopKind::ClientTooOld, Builder::Signup, false);
}

#[test]
fn stop_426_refuses_signin() {
    check_cell(StopKind::ClientTooOld, Builder::Signin, false);
}

#[test]
fn stop_426_refuses_recover_begin() {
    check_cell(StopKind::ClientTooOld, Builder::RecoverBegin, false);
}

#[test]
fn stop_426_refuses_recover_finish() {
    check_cell(StopKind::ClientTooOld, Builder::RecoverFinish, false);
}

#[test]
fn stop_426_refuses_account() {
    check_cell(StopKind::ClientTooOld, Builder::Account, false);
}

#[test]
fn stop_426_refuses_vaults() {
    check_cell(StopKind::ClientTooOld, Builder::Vaults, false);
}

#[test]
fn stop_426_refuses_ticket() {
    check_cell(StopKind::ClientTooOld, Builder::Ticket, false);
}

#[test]
fn stop_426_refuses_devices() {
    check_cell(StopKind::ClientTooOld, Builder::Devices, false);
}

#[test]
fn stop_426_refuses_device_patch() {
    check_cell(StopKind::ClientTooOld, Builder::DevicePatch, false);
}

#[test]
fn stop_426_refuses_device_delete() {
    check_cell(StopKind::ClientTooOld, Builder::DeviceDelete, false);
}

#[test]
fn stop_426_refuses_redeem() {
    check_cell(StopKind::ClientTooOld, Builder::Redeem, false);
}

#[test]
fn stop_426_refuses_billing() {
    check_cell(StopKind::ClientTooOld, Builder::Billing, false);
}

#[test]
fn stop_426_refuses_portal() {
    check_cell(StopKind::ClientTooOld, Builder::Portal, false);
}

#[test]
fn stop_426_refuses_password() {
    check_cell(StopKind::ClientTooOld, Builder::Password, false);
}

#[test]
fn stop_426_refuses_recovery() {
    check_cell(StopKind::ClientTooOld, Builder::Recovery, false);
}

#[test]
fn stop_426_refuses_signout() {
    check_cell(StopKind::ClientTooOld, Builder::Signout, false);
}

#[test]
fn stop_426_refuses_account_delete() {
    check_cell(StopKind::ClientTooOld, Builder::AccountDelete, false);
}

#[test]
fn stop_426_refuses_vault_delete() {
    check_cell(StopKind::ClientTooOld, Builder::VaultDelete, false);
}

#[test]
fn stop_426_refuses_kproject_read() {
    check_cell(StopKind::ClientTooOld, Builder::KProjectRead, false);
}

#[test]
fn stop_426_refuses_kproject_write() {
    check_cell(StopKind::ClientTooOld, Builder::KProjectWrite, false);
}

#[test]
fn stop_426_refuses_vaults_poll() {
    check_cell(StopKind::ClientTooOld, Builder::VaultsPoll, false);
}

#[test]
fn stop_426_refuses_vault_create() {
    check_cell(StopKind::ClientTooOld, Builder::VaultCreate, false);
}

#[test]
fn stop_401_sends_meta() {
    check_cell(StopKind::Unauthorized, Builder::Meta, true);
}

#[test]
fn stop_401_sends_challenge() {
    check_cell(StopKind::Unauthorized, Builder::Challenge, true);
}

#[test]
fn stop_401_sends_challenge_poll() {
    check_cell(StopKind::Unauthorized, Builder::ChallengePoll, true);
}

#[test]
fn stop_401_sends_params() {
    check_cell(StopKind::Unauthorized, Builder::Params, true);
}

#[test]
fn stop_401_sends_signup() {
    check_cell(StopKind::Unauthorized, Builder::Signup, true);
}

#[test]
fn stop_401_sends_signin() {
    check_cell(StopKind::Unauthorized, Builder::Signin, true);
}

#[test]
fn stop_401_sends_recover_begin() {
    check_cell(StopKind::Unauthorized, Builder::RecoverBegin, true);
}

#[test]
fn stop_401_sends_recover_finish() {
    check_cell(StopKind::Unauthorized, Builder::RecoverFinish, true);
}

#[test]
fn stop_401_refuses_account() {
    check_cell(StopKind::Unauthorized, Builder::Account, false);
}

#[test]
fn stop_401_refuses_vaults() {
    check_cell(StopKind::Unauthorized, Builder::Vaults, false);
}

#[test]
fn stop_401_refuses_ticket() {
    check_cell(StopKind::Unauthorized, Builder::Ticket, false);
}

#[test]
fn stop_401_refuses_devices() {
    check_cell(StopKind::Unauthorized, Builder::Devices, false);
}

#[test]
fn stop_401_refuses_device_patch() {
    check_cell(StopKind::Unauthorized, Builder::DevicePatch, false);
}

#[test]
fn stop_401_refuses_device_delete() {
    check_cell(StopKind::Unauthorized, Builder::DeviceDelete, false);
}

#[test]
fn stop_401_refuses_redeem() {
    check_cell(StopKind::Unauthorized, Builder::Redeem, false);
}

#[test]
fn stop_401_refuses_billing() {
    check_cell(StopKind::Unauthorized, Builder::Billing, false);
}

#[test]
fn stop_401_refuses_portal() {
    check_cell(StopKind::Unauthorized, Builder::Portal, false);
}

#[test]
fn stop_401_refuses_password() {
    check_cell(StopKind::Unauthorized, Builder::Password, false);
}

#[test]
fn stop_401_refuses_recovery() {
    check_cell(StopKind::Unauthorized, Builder::Recovery, false);
}

#[test]
fn stop_401_refuses_signout() {
    check_cell(StopKind::Unauthorized, Builder::Signout, false);
}

#[test]
fn stop_401_refuses_account_delete() {
    check_cell(StopKind::Unauthorized, Builder::AccountDelete, false);
}

#[test]
fn stop_401_refuses_vault_delete() {
    check_cell(StopKind::Unauthorized, Builder::VaultDelete, false);
}

#[test]
fn stop_401_refuses_kproject_read() {
    check_cell(StopKind::Unauthorized, Builder::KProjectRead, false);
}

#[test]
fn stop_401_refuses_kproject_write() {
    check_cell(StopKind::Unauthorized, Builder::KProjectWrite, false);
}

#[test]
fn stop_401_refuses_vaults_poll() {
    check_cell(StopKind::Unauthorized, Builder::VaultsPoll, false);
}

#[test]
fn stop_401_refuses_vault_create() {
    check_cell(StopKind::Unauthorized, Builder::VaultCreate, false);
}

#[test]
fn stop_402_sends_meta() {
    check_cell(StopKind::ReadOnly, Builder::Meta, true);
}

#[test]
fn stop_402_sends_challenge() {
    check_cell(StopKind::ReadOnly, Builder::Challenge, true);
}

#[test]
fn stop_402_sends_challenge_poll() {
    check_cell(StopKind::ReadOnly, Builder::ChallengePoll, true);
}

#[test]
fn stop_402_sends_params() {
    check_cell(StopKind::ReadOnly, Builder::Params, true);
}

#[test]
fn stop_402_sends_signup() {
    check_cell(StopKind::ReadOnly, Builder::Signup, true);
}

#[test]
fn stop_402_sends_signin() {
    check_cell(StopKind::ReadOnly, Builder::Signin, true);
}

#[test]
fn stop_402_sends_recover_begin() {
    check_cell(StopKind::ReadOnly, Builder::RecoverBegin, true);
}

#[test]
fn stop_402_sends_recover_finish() {
    check_cell(StopKind::ReadOnly, Builder::RecoverFinish, true);
}

#[test]
fn stop_402_sends_account() {
    check_cell(StopKind::ReadOnly, Builder::Account, true);
}

#[test]
fn stop_402_sends_vaults() {
    check_cell(StopKind::ReadOnly, Builder::Vaults, true);
}

#[test]
fn stop_402_sends_ticket() {
    check_cell(StopKind::ReadOnly, Builder::Ticket, true);
}

#[test]
fn stop_402_sends_devices() {
    check_cell(StopKind::ReadOnly, Builder::Devices, true);
}

#[test]
fn stop_402_sends_device_patch() {
    check_cell(StopKind::ReadOnly, Builder::DevicePatch, true);
}

#[test]
fn stop_402_sends_device_delete() {
    check_cell(StopKind::ReadOnly, Builder::DeviceDelete, true);
}

#[test]
fn stop_402_sends_redeem() {
    check_cell(StopKind::ReadOnly, Builder::Redeem, true);
}

#[test]
fn stop_402_sends_billing() {
    check_cell(StopKind::ReadOnly, Builder::Billing, true);
}

#[test]
fn stop_402_sends_portal() {
    check_cell(StopKind::ReadOnly, Builder::Portal, true);
}

#[test]
fn stop_402_sends_password() {
    check_cell(StopKind::ReadOnly, Builder::Password, true);
}

#[test]
fn stop_402_sends_recovery() {
    check_cell(StopKind::ReadOnly, Builder::Recovery, true);
}

#[test]
fn stop_402_sends_signout() {
    check_cell(StopKind::ReadOnly, Builder::Signout, true);
}

#[test]
fn stop_402_sends_account_delete() {
    check_cell(StopKind::ReadOnly, Builder::AccountDelete, true);
}

#[test]
fn stop_402_sends_vault_delete() {
    check_cell(StopKind::ReadOnly, Builder::VaultDelete, true);
}

#[test]
fn stop_402_sends_kproject_read() {
    check_cell(StopKind::ReadOnly, Builder::KProjectRead, true);
}

#[test]
fn stop_402_sends_kproject_write() {
    check_cell(StopKind::ReadOnly, Builder::KProjectWrite, true);
}

#[test]
fn stop_402_sends_vaults_poll() {
    check_cell(StopKind::ReadOnly, Builder::VaultsPoll, true);
}

#[test]
fn stop_402_refuses_vault_create() {
    check_cell(StopKind::ReadOnly, Builder::VaultCreate, false);
}

#[test]
fn stop_held_sends_meta() {
    check_cell(StopKind::Held, Builder::Meta, true);
}

#[test]
fn stop_held_sends_challenge() {
    check_cell(StopKind::Held, Builder::Challenge, true);
}

#[test]
fn stop_held_sends_challenge_poll() {
    check_cell(StopKind::Held, Builder::ChallengePoll, true);
}

#[test]
fn stop_held_sends_params() {
    check_cell(StopKind::Held, Builder::Params, true);
}

#[test]
fn stop_held_sends_signup() {
    check_cell(StopKind::Held, Builder::Signup, true);
}

#[test]
fn stop_held_sends_signin() {
    check_cell(StopKind::Held, Builder::Signin, true);
}

#[test]
fn stop_held_sends_recover_begin() {
    check_cell(StopKind::Held, Builder::RecoverBegin, true);
}

#[test]
fn stop_held_sends_recover_finish() {
    check_cell(StopKind::Held, Builder::RecoverFinish, true);
}

#[test]
fn stop_held_sends_account() {
    check_cell(StopKind::Held, Builder::Account, true);
}

#[test]
fn stop_held_sends_vaults() {
    check_cell(StopKind::Held, Builder::Vaults, true);
}

#[test]
fn stop_held_sends_ticket() {
    check_cell(StopKind::Held, Builder::Ticket, true);
}

#[test]
fn stop_held_sends_devices() {
    check_cell(StopKind::Held, Builder::Devices, true);
}

#[test]
fn stop_held_sends_device_patch() {
    check_cell(StopKind::Held, Builder::DevicePatch, true);
}

#[test]
fn stop_held_sends_device_delete() {
    check_cell(StopKind::Held, Builder::DeviceDelete, true);
}

#[test]
fn stop_held_sends_redeem() {
    check_cell(StopKind::Held, Builder::Redeem, true);
}

#[test]
fn stop_held_sends_billing() {
    check_cell(StopKind::Held, Builder::Billing, true);
}

#[test]
fn stop_held_sends_portal() {
    check_cell(StopKind::Held, Builder::Portal, true);
}

#[test]
fn stop_held_sends_password() {
    check_cell(StopKind::Held, Builder::Password, true);
}

#[test]
fn stop_held_sends_signout() {
    check_cell(StopKind::Held, Builder::Signout, true);
}

#[test]
fn stop_held_sends_account_delete() {
    check_cell(StopKind::Held, Builder::AccountDelete, true);
}

#[test]
fn stop_held_sends_vault_delete() {
    check_cell(StopKind::Held, Builder::VaultDelete, true);
}

#[test]
fn stop_held_sends_kproject_read() {
    check_cell(StopKind::Held, Builder::KProjectRead, true);
}

#[test]
fn stop_held_sends_kproject_write() {
    check_cell(StopKind::Held, Builder::KProjectWrite, true);
}

#[test]
fn stop_held_sends_vaults_poll() {
    check_cell(StopKind::Held, Builder::VaultsPoll, true);
}

#[test]
fn stop_held_refuses_vault_create() {
    check_cell(StopKind::Held, Builder::VaultCreate, false);
}

#[test]
fn no_token_key_id_or_login_reaches_the_log() {
    const MARK: &str = "e3c4lc";
    let account_id = format!("{MARK}{}a", "d".repeat(19));
    let device_id = format!("{MARK}{}a", "e".repeat(19));
    let vault_id = format!("{MARK}{}a", "f".repeat(19));
    let object_key = format!("f/{MARK}{}a", "x".repeat(19));
    let token = format!("ks1_{MARK}{}", "g".repeat(58));
    let login = format!("{MARK}-writer");
    let ticket_text = format!("{MARK}-ticket-opaque");
    let code = format!("{MARK}-CODE-1");
    let project_id = format!("{MARK}-book");
    let title = format!("{MARK} Title");
    let label_raw = format!("{MARK}-label");
    let portal_url = format!("https://billing.kalem.ink/p/{MARK}");
    let b64 = kalem_sync_engine::crypto::encoding::to_b64url;
    let label_b64 = b64(label_raw.as_bytes());
    let salt_b64 = b64(&[7u8; 16]);
    let wrap_raw = format!("{MARK}-wrap-bytes");
    let wrap_b64 = b64(wrap_raw.as_bytes());
    let object_body = format!("{MARK}-object-bytes").into_bytes();
    let object_hash = hex256(&part_hash(&object_body));
    let auth = auth_key();
    let auth_b64 = b64(auth.expose());
    let account_k = account_key();
    let account_key_b64 = b64(account_k.expose());
    let stored_key_b64 = b64(&[0x1cu8; 32]);
    let rec2 = recovery_auth();
    let rec2_b64 = b64(rec2.expose());

    let project = ProjectMeta {
        pk: project_key(),
        project_id: project_id.clone(),
        title: title.clone(),
    };
    let sealed = seal_project(&account_k, &vault_id, &project).expect("a test seal");
    let sealed_hash = hex256(sealed.sha256());
    let sealed_bytes = sealed.bytes().to_vec();
    let account_body = format!(
        r#"{{"id":"{account_id}","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#
    );
    let descriptor = format!(
        r#"{{"key":"{object_key}","version":"1","size":{},"hash":"{object_hash}","parts":1,"modified":{NOW}}}"#,
        object_body.len()
    );
    let stub = Stub::start({
        let (account_body, token, ticket_text, salt_b64, wrap_b64) = (
            account_body.clone(),
            token.clone(),
            ticket_text.clone(),
            salt_b64.clone(),
            wrap_b64.clone(),
        );
        let (account_id, device_id, vault_id, label_b64, portal_url) = (
            account_id.clone(),
            device_id.clone(),
            vault_id.clone(),
            label_b64.clone(),
            portal_url.clone(),
        );
        let (descriptor, object_body, object_hash, sealed_bytes, sealed_hash) = (
            descriptor.clone(),
            object_body.clone(),
            object_hash.clone(),
            sealed_bytes.clone(),
            sealed_hash.clone(),
        );
        move |seen: &crate::sync::stub::Seen| {
            let path = seen.path.as_str();
            let method = seen.method.as_str();
            if method == "POST" && path == "/v1/challenge" {
                return Answer::json(
                    201,
                    &format!(
                        r#"{{"id":"ch-{MARK}","url":"https://sync.kalem.ink/challenge#ch-{MARK}"}}"#
                    ),
                );
            }
            if method == "GET" && path.starts_with("/v1/challenge/") {
                return Answer::json(200, r#"{"passed":true}"#);
            }
            if method == "POST" && path == "/v1/auth/params" {
                return Answer::json(
                    200,
                    &format!(
                        r#"{{"salt":"{salt_b64}","kdf":{{"alg":"argon2id","v":19,"m":65536,"t":3,"p":4}}}}"#
                    ),
                );
            }
            if method == "POST" && path == "/v1/auth/sign-up" {
                return Answer::json(
                    201,
                    &format!(
                        r#"{{"accountId":"{account_id}","deviceId":"{device_id}","token":"{token}","account":{account_body}}}"#
                    ),
                );
            }
            if method == "POST" && path == "/v1/auth/sign-in" {
                return Answer::json(
                    200,
                    &format!(
                        r#"{{"accountId":"{account_id}","deviceId":"{device_id}","token":"{token}","wrap":{{"pw":"{wrap_b64}"}},"account":{account_body}}}"#
                    ),
                );
            }
            if method == "POST" && path == "/v1/auth/recover/begin" {
                return Answer::json(
                    200,
                    &format!(
                        r#"{{"accountId":"{account_id}","ticket":"{ticket_text}","wrap":{{"rec":"{wrap_b64}"}}}}"#
                    ),
                );
            }
            if method == "POST" && path == "/v1/auth/recover/finish" {
                return Answer::json(
                    200,
                    &format!(
                        r#"{{"deviceId":"{device_id}","token":"{token}","account":{account_body}}}"#
                    ),
                );
            }
            if method == "POST" && path == "/v1/auth/password" {
                return Answer::status(204);
            }
            if method == "POST" && path == "/v1/auth/recovery" {
                return Answer::status(204);
            }
            if method == "POST" && path == "/v1/auth/sign-out" {
                return Answer::status(204);
            }
            if method == "GET" && path == "/v1/account" {
                return Answer::json(200, &account_body);
            }
            if method == "POST" && path == "/v1/account/delete" {
                return Answer::status(202);
            }
            if method == "GET" && path == "/v1/devices" {
                return Answer::json(
                    200,
                    &format!(
                        r#"{{"devices":[{{"id":"{device_id}","platform":"linux","label":"{label_b64}","createdDay":"2027-01-04","seenDay":"2027-01-05","current":true}}]}}"#
                    ),
                );
            }
            if method == "PATCH" && path.starts_with("/v1/devices/") {
                return Answer::status(204);
            }
            if method == "DELETE" && path.starts_with("/v1/devices/") {
                return Answer::status(204);
            }
            if method == "POST" && path == "/v1/redeem" {
                return Answer::json(200, &format!(r#"{{"account":{account_body}}}"#));
            }
            if method == "GET" && path == "/v1/billing" {
                return Answer::json(200, r#"{"subscriptions":[]}"#);
            }
            if method == "POST" && path == "/v1/billing/portal" {
                return Answer::json(200, &format!(r#"{{"url":"{portal_url}"}}"#));
            }
            if method == "GET" && path == "/v1/meta" {
                return Answer::json(200, &meta_json("0.1.0-alpha.1", "[]"));
            }
            if method == "POST" && path == "/v1/live/ticket" {
                return Answer::json(200, &format!(r#"{{"ticket":"{ticket_text}"}}"#));
            }
            if method == "GET" && path == "/v1/notices.json" {
                return Answer::json(200, r#"{"v":1,"rev":"r1","notices":[]}"#);
            }
            if method == "POST" && path == "/test/advance" {
                return Answer::status(204);
            }
            if method == "PUT"
                && path
                    .strip_prefix("/v1/vaults/")
                    .is_some_and(|rest| !rest.contains('/'))
            {
                return Answer::status(201).header("Kalem-Vault-Epoch", "fixture-epoch");
            }
            if path.ends_with("/delete") {
                return Answer::json(202, r#"{"purgeOn":1794709600000}"#);
            }
            if method == "GET" && path.starts_with("/v1/vaults?") {
                return Answer::json(
                    200,
                    &format!(
                        r#"{{"vaults":[{{"id":"{vault_id}","bytes":100,"objects":1,"createdDay":"2027-01-04","cursor":"c1"}}],"next":null}}"#
                    ),
                );
            }
            if path.ends_with("/o/k/project") {
                if method == "GET" {
                    return Answer::status(200)
                        .header("ETag", "\"1\"")
                        .header("Kalem-Parts", "1")
                        .header("Kalem-Hash", &sealed_hash)
                        .body(sealed_bytes.clone());
                }
                return Answer::json(
                    201,
                    r#"{"object":{"key":"k/project","version":"1","size":100,"hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","parts":1,"modified":1799150400000}}"#,
                );
            }
            if path.contains("/uploads") {
                if method == "POST" && path.ends_with("/uploads") {
                    return Answer::json(201, r#"{"upload":"e3c4lcup01","partSize":16777216}"#);
                }
                if method == "PUT" {
                    let n: u32 = path.rsplit('/').next().expect("n").parse().expect("n");
                    return Answer::json(200, &format!(r#"{{"n":{n}}}"#));
                }
                if path.ends_with("/complete") {
                    return Answer::json(200, &format!(r#"{{"object":{descriptor}}}"#));
                }
                return Answer::status(204);
            }
            if path.contains("/objects") {
                return Answer::json(
                    200,
                    &format!(r#"{{"items":[{descriptor}],"next":null,"cursor":"c1"}}"#),
                );
            }
            if path.contains("/changes") {
                return Answer::json(
                    200,
                    &format!(r#"{{"changes":[{descriptor}],"cursor":"c2","more":false}}"#),
                );
            }
            if path.contains("/o/") {
                if method == "GET" {
                    if seen.header("range").is_some() {
                        return Answer::status(206)
                            .header("ETag", "\"1\"")
                            .header("Content-Range", "bytes 0-9/250")
                            .header("Kalem-Parts", "2")
                            .header(
                                "Kalem-Hash",
                                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                            )
                            .body(b"0123456789".to_vec());
                    }
                    return Answer::status(200)
                        .header("ETag", "\"1\"")
                        .header("Kalem-Parts", "1")
                        .header("Kalem-Hash", &object_hash)
                        .body(object_body.clone());
                }
                if method == "PUT" {
                    return Answer::json(201, &format!(r#"{{"object":{descriptor}}}"#));
                }
                return Answer::status(204);
            }
            panic!("unexpected request: {method} {path}");
        }
    });

    let http = door(&stub);
    let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let now = Millis::from_u64(NOW);
    challenge(&http, &gov, now).expect("challenge runs");
    challenge_poll(&http, &gov, now, "ch-e3c4lc").expect("poll runs");
    params(&http, &gov, now, &login, None).expect("params runs");
    let salt = [3u8; SALT_LEN];
    let kdf = kdf();
    let rec = recovery_auth();
    let wrap_pw = wrap_raw.as_bytes().to_vec();
    let wrap_rec = wrap_raw.as_bytes().to_vec();
    signup(
        &http,
        &gov,
        now,
        &Signup {
            challenge: "ch-e3c4lc",
            login: &login,
            salt: &salt,
            kdf: &kdf,
            auth_key: &auth,
            recovery_auth: &rec,
            wrap_pw: &wrap_pw,
            wrap_rec: &wrap_rec,
            platform: Platform::Linux,
        },
    )
    .expect("signup runs");
    signin(&http, &gov, now, &login, &auth, Platform::Linux, None).expect("signin runs");
    let begun = match recover_begin(&http, &gov, now, &login, &rec).expect("begin runs") {
        RecoverBeginOut::Begun(begun) => begun,
        RecoverBeginOut::BadCredentials => panic!("begin succeeds"),
    };
    {
        use kalem_sync_engine::hosted::auth::RecoverFinish;
        recover_finish(
            &http,
            &gov,
            now,
            &RecoverFinish {
                ticket: &begun.ticket,
                salt: &salt,
                kdf: &kdf,
                auth_key: &auth,
                wrap_pw: &wrap_pw,
                recovery: None,
                platform: Platform::Linux,
            },
        )
        .expect("finish runs");
    }
    password(
        &http, &gov, now, &token, &auth, &salt, &kdf, &auth, &wrap_pw, false,
    )
    .expect("password runs");
    recovery(&http, &gov, now, &token, &auth, &rec2, &wrap_pw).expect("recovery runs");
    signout(&http, &gov, now, &token).expect("signout runs");
    account(&http, &gov, now, &token).expect("account runs");
    account_delete(&http, &gov, now, &token, &auth).expect("account delete runs");
    devices(&http, &gov, now, &token).expect("devices runs");
    device_patch(&http, &gov, now, &token, &device_id, label_raw.as_bytes()).expect("patch runs");
    device_delete(&http, &gov, now, &token, &device_id).expect("device delete runs");
    redeem(&http, &gov, now, &token, &code).expect("redeem runs");
    billing(&http, &gov, now, &token).expect("billing runs");
    portal(&http, &gov, now, &token).expect("portal runs");
    meta(&http, &gov, now).expect("meta runs");
    ticket(&http, &gov, now, &token).expect("ticket runs");
    vault_create(&http, &gov, now, &token, &vault_id, &|| "unused".to_owned())
        .expect("vault create runs");
    vault_delete(&http, &gov, now, &token, &vault_id, &auth).expect("vault delete runs");
    vaults_list(&http, &gov, now, &token).expect("vaults runs");
    vaults_poll(&http, &gov, now, &token, Some("\"etag-1\"")).expect("poll runs");
    write_kproject(
        &http,
        &gov,
        now,
        &vault_id,
        &token,
        &account_k,
        &project,
        &Cond::IfNoneMatchAny,
    )
    .expect("kproject write runs");
    read_kproject(&http, &gov, now, &vault_id, &token, &account_k).expect("kproject read runs");
    discover_vault(&http, &gov, now, &token, &account_k, &project_id).expect("discover runs");
    Notices::new(&http, &gov)
        .fetch(now, None)
        .expect("notices runs");
    let (mut remote, _) = remote_on(&stub, &gov);
    let key = Key::parse(&object_key).expect("a marked key");
    remote
        .exec(&RemoteOp::List {
            prefix: kalem_sync_engine::remote::Prefix::F,
            after: None,
        })
        .expect("list runs");
    remote
        .exec(&RemoteOp::Changes {
            since: None,
            prefix: kalem_sync_engine::remote::Prefix::F,
        })
        .expect("changes runs");
    remote
        .exec(&RemoteOp::Get { key: key.clone() })
        .expect("get runs");
    let keys = vault_keys();
    let (_, sealed_file) = sealed_file(&keys, "scene.md", b"content");
    remote
        .exec(&RemoteOp::Put {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            body: sealed_file,
        })
        .expect("put runs");
    remote
        .exec(&RemoteOp::UploadCreate {
            epoch: None,
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: 20_000_000,
            parts: 2,
            hash: [0xabu8; 32],
        })
        .expect("create runs");
    remote
        .exec(&RemoteOp::UploadPart {
            epoch: None,
            upload: "e3c4lcup01".to_owned(),
            n: 1,
            body: Body::inline(vec![9u8; 100]),
            hash: [0xabu8; 32],
        })
        .expect("part runs");
    remote
        .exec(&RemoteOp::UploadComplete {
            epoch: None,
            upload: "e3c4lcup01".to_owned(),
        })
        .expect("complete runs");
    remote
        .exec(&RemoteOp::UploadAbort {
            upload: "e3c4lcup01".to_owned(),
        })
        .expect("abort runs");
    remote
        .exec(&RemoteOp::GetRange {
            key: key.clone(),
            start: 0,
            end: 9,
        })
        .expect("range runs");
    remote.control_server_delete(&key);
    remote.set_expire_advance_ms(172_800_000);
    remote.control_expire();
    {
        use crate::sync::keys::{
            MemorySecrets, SecretStore, account_key_user, service, token_user,
        };
        let store = MemorySecrets::new(&service(Some("dev")));
        store
            .set(&token_user(&account_id), &token)
            .expect("token stores");
        store
            .set(&account_key_user(&account_id), &stored_key_b64)
            .expect("key stores");
        assert_eq!(
            store
                .get(&token_user(&account_id))
                .expect("reads")
                .as_deref(),
            Some(&token)
        );
        store.delete(&token_user(&account_id)).expect("deletes");
    }
    {
        let closed = Http::for_test(
            &format!("http://127.0.0.1:{}", {
                let l = std::net::TcpListener::bind("127.0.0.1:0").expect("binds");
                let p = l.local_addr().expect("port").port();
                drop(l);
                p
            }),
            timeouts(),
        );
        let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
        let _ = meta(&closed, &gov, now);
    }
    {
        let stub = Stub::start(|_| Answer::json(401, r#"{"error":"unauthorized"}"#));
        let http = door(&stub);
        let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
        let _ = account(&http, &gov, now, &token);
    }
    {
        let stub = Stub::start(|_| Answer::json(200, r#"{"nope":true}"#));
        let http = door(&stub);
        let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
        let _ = signin(&http, &gov, now, &login, &auth, Platform::Linux, None);
    }
    let cursor = format!("{MARK}-cursor-9");
    let rev = format!("{MARK}-rev-1");
    {
        use crate::sync::live::{Config as LiveConfig, Live};
        use crate::sync::stub::WsStub;

        let live_config = || LiveConfig {
            backoff_base: std::time::Duration::from_millis(100),
            backoff_cap: std::time::Duration::from_millis(800),
            open_reset: std::time::Duration::from_millis(500),
            ping_min: std::time::Duration::from_millis(100),
            ping_max: std::time::Duration::from_millis(200),
            pong_grace: std::time::Duration::from_millis(400),
            replaced_wait: std::time::Duration::from_millis(600),
            connect: std::time::Duration::from_secs(2),
            connect_deadline: std::time::Duration::from_millis(300),
            read: std::time::Duration::from_millis(10),
            foreground_delay: std::time::Duration::ZERO,
        };
        let ticket_door = || {
            let ticket_text = ticket_text.clone();
            let stub = Stub::start(move |seen| {
                if seen.method == "POST" && seen.path == "/v1/live/ticket" {
                    return Answer::json(200, &format!(r#"{{"ticket":"{ticket_text}"}}"#));
                }
                Answer::status(404)
            });
            (
                stub,
                SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted),
            )
        };
        {
            let (tickets, gov) = ticket_door();
            let ws = WsStub::start({
                let (vault_id, cursor, device_id, account_body, rev) = (
                    vault_id.clone(),
                    cursor.clone(),
                    device_id.clone(),
                    account_body.clone(),
                    rev.clone(),
                );
                move |mut script| {
                    script.send(&format!(
                            r#"{{"t":"hello","vaults":{{"{vault_id}":"{cursor}"}},"account":{account_body},"notices":"{rev}"}}"#
                        ));
                    script.send(&format!(
                            r#"{{"t":"changed","vault":"{vault_id}","cursor":"{cursor}","by":"{device_id}"}}"#
                        ));
                    script.send(&format!(r#"{{"t":"account","account":{account_body}}}"#));
                    script.close_and_drain(4001);
                }
            });
            let http = Http::for_test(tickets.base(), timeouts());
            let mut live =
                Live::for_test(http, gov, token.clone(), ws.url(), live_config(), 77, now);
            live.set_vault_cursor(&vault_id, "c0");
            let _ = live.step(now);
        }
        {
            let (tickets, gov) = ticket_door();
            let ws = WsStub::start(|mut script| {
                script.send(r#"{"t":"hello","vaults":null}"#);
                script.close_and_drain(1000);
            });
            let http = Http::for_test(tickets.base(), timeouts());
            let mut live =
                Live::for_test(http, gov, token.clone(), ws.url(), live_config(), 77, now);
            let _ = live.step(now);
        }
        {
            let (tickets, gov) = ticket_door();
            let ws = WsStub::start(|mut script| {
                script.close_and_drain(1003);
            });
            let http = Http::for_test(tickets.base(), timeouts());
            let mut live =
                Live::for_test(http, gov, token.clone(), ws.url(), live_config(), 77, now);
            let _ = live.step(now);
        }
        {
            let (tickets, gov) = ticket_door();
            let port = {
                let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("binds");
                let port = listener.local_addr().expect("port").port();
                drop(listener);
                port
            };
            let http = Http::for_test(tickets.base(), timeouts());
            let mut live = Live::for_test(
                http,
                gov,
                token.clone(),
                &format!("ws://127.0.0.1:{port}"),
                live_config(),
                77,
                now,
            );
            let _ = live.step(now);
        }
        {
            let (tickets, gov) = ticket_door();
            let ws = WsStub::start(|mut script| {
                script.send(r#"{"t":"hello","vaults":{},"notices":"r0"}"#);
                script.park();
            });
            let http = Http::for_test(tickets.base(), timeouts());
            let mut live =
                Live::for_test(http, gov, token.clone(), ws.url(), live_config(), 77, now);
            let _ = live.step(now);
            let _ = live.step(Millis::from_u64(NOW + 400));
        }
    }

    let log = crate::core::captured_log().join("\n");
    assert!(
        log.contains("sync http: GET meta failed (network:"),
        "a transport failure logs its line"
    );
    assert!(
        log.contains("sync hosted: account stopped (Unauthorized)"),
        "a stop logs its line"
    );
    assert!(
        log.contains("sync hosted: sign-in failed to use a 200"),
        "an unusable answer logs its line"
    );
    assert!(
        log.contains("sync live: closed (4001)"),
        "a 4001 logs its line"
    );
    assert!(
        log.contains("sync live: closed (bad hello)"),
        "a bad hello logs its line"
    );
    assert!(
        log.contains("sync live: off until restart (1003)"),
        "a 1003 logs its line"
    );
    assert!(
        log.contains("sync live: connect failed (network)"),
        "a refused connect logs its line"
    );
    assert!(
        log.contains("sync live: closed (silent)"),
        "silence logs its line"
    );
    let object_text = String::from_utf8_lossy(&object_body);
    let secrets = [
        token.as_str(),
        auth_b64.as_str(),
        rec2_b64.as_str(),
        account_key_b64.as_str(),
        stored_key_b64.as_str(),
        wrap_b64.as_str(),
        wrap_raw.as_str(),
        salt_b64.as_str(),
        ticket_text.as_str(),
        login.as_str(),
        code.as_str(),
        account_id.as_str(),
        device_id.as_str(),
        vault_id.as_str(),
        project_id.as_str(),
        title.as_str(),
        label_raw.as_str(),
        label_b64.as_str(),
        portal_url.as_str(),
        object_key.as_str(),
        object_text.as_ref(),
        cursor.as_str(),
        rev.as_str(),
    ];
    for secret in secrets {
        assert!(
            !log.contains(secret),
            "no secret reaches the log, found: {secret}"
        );
    }
}
