use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kalem_sync_engine::crypto::derive::{
    master as derive_master, recovery_auth as derive_recovery_auth,
    recovery_unseal as derive_recovery_unseal, salt as derive_salt, unlock_key as derive_unlock,
};
use kalem_sync_engine::crypto::encoding::to_b64url;
use kalem_sync_engine::crypto::kdf::{KDF_FLOOR, SALT_LEN};
use kalem_sync_engine::crypto::multipart::part_hash;
use kalem_sync_engine::crypto::recovery::{decode_recovery, encode_recovery};
use kalem_sync_engine::crypto::secret::{AccountKey, ProjectKey, Zeroizing, random_array};
use kalem_sync_engine::crypto::unicode::fold_login;
use kalem_sync_engine::crypto::wrap::{
    new_recovery, seal_device_label, seal_wrap_pw, seal_wrap_rec,
};
use kalem_sync_engine::gov::{AccountOutcome, Policy, SharedGovernor};
use kalem_sync_engine::hosted::auth::{classify_login, login_text};
use kalem_sync_engine::hosted::{Platform, StopKind};
use kalem_sync_engine::meta::ProjectMeta;
use kalem_sync_engine::model::{B3, DeviceId, Key, Millis, Stamp, Version};
use kalem_sync_engine::state::{Base, Entry};
use kalem_sync_engine::vault::seal_project;

use super::account::{Lane, Reply, Req, Start, unavailable_of};
use super::hosted::FlowError;
use super::http::{Http, Timeouts};
use super::keys::{
    MemorySecrets, SecretStore, account_key_user, encode_account_key, login_user,
    recovery_pending_user, recovery_unconfirmed_user, token_user,
};
use super::store;
use super::stub::{Answer, Seen, Stub};
use super::worker::OpenBook;
use super::worker::{Clock, Handle, Msg};
use super::worker_tests as w;
use crate::core::error::ErrorKind;
use crate::core::sync_model::{
    SyncAccountDelete, SyncAsk, SyncBilling, SyncBookHandle, SyncBookRemove, SyncBookUnreadable,
    SyncBooks, SyncChallengePoll, SyncDeviceLabel, SyncDeviceRemove, SyncDevices, SyncFetch,
    SyncHint, SyncKeys, SyncKeysChoice, SyncKeysRetry, SyncLogin, SyncLoginKind, SyncOffReason,
    SyncOpen, SyncPassword, SyncRecoverBegin, SyncRecoverFinish, SyncRedeem, SyncRotate, SyncRun,
    SyncSignin, SyncSignout, SyncSignup, SyncStop, SyncUnavailable,
};
mod auth;
mod books;
mod notices;
mod openers;
mod signout;
mod token;
mod transcripts;
use super::account;
use super::worker;

const T0: u64 = 1_800_000_000_000;
const TOKEN: &str = "token-lane-1";
const KEY_BYTES: [u8; 32] = [0x5a; 32];

#[derive(Clone)]
pub(crate) struct LaneClock(Arc<AtomicU64>);

impl LaneClock {
    fn new(at: u64) -> Self {
        Self(Arc::new(AtomicU64::new(at)))
    }

    fn clock(&self) -> Clock {
        let at = Arc::clone(&self.0);
        Arc::new(move || Millis::from_u64(at.load(Ordering::SeqCst)))
    }

    fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

fn lane_timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        first_byte_base: Duration::from_millis(500),
        first_byte_per_mb: Duration::ZERO,
        stall: Duration::from_millis(500),
        poll: Duration::from_millis(5),
    }
}

fn id(letter: char) -> String {
    format!("{letter}{}", "a".repeat(25))
}

fn account_json() -> String {
    format!(
        r#"{{"id":"{}","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
        id('q')
    )
}

fn meta_json() -> String {
    r#"{"api":1,"contract":"0.13","minClient":"0.1.0","blockedClients":[],"kdfFloor":{"m":65536,"t":3,"p":4},"limits":{"trial":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"paid":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"singlePutMax":67108864,"partSize":16777216,"notices":"2027-01-05.1","checkout":true,"checkoutUrl":"https://kalem.ink/sync/checkout"}"#.to_owned()
}

fn device_row(id: &str, platform: &str, label: &str, current: bool) -> String {
    format!(
        r#"{{"id":"{id}","platform":"{platform}","label":{label},"createdDay":"2027-01-04","seenDay":"2027-01-05","current":{current}}}"#
    )
}

fn devices_json(key: &[u8; 32], account: &str, this: &str, other: &str) -> String {
    let engine_key = AccountKey::from_bytes(Zeroizing::new(*key));
    let sealed =
        seal_device_label(&engine_key, account, this, "Harbour desk", Platform::Linux).unwrap();
    let label = format!(r#""{}""#, to_b64url(&sealed));
    format!(
        r#"{{"devices":[{},{}]}}"#,
        device_row(this, "linux", &label, true),
        device_row(other, "windows", "null", false),
    )
}

fn billing_json() -> String {
    r#"{"subscriptions":[{"status":"active","until":1796100000000,"endedAt":null},{"status":"refunded","until":1793500000000,"endedAt":1793000000000}]}"#
        .to_owned()
}

fn redeem_json() -> String {
    format!(r#"{{"account":{}}}"#, account_json())
}

pub(crate) struct LaneRig {
    pub rig: w::Rig,
    pub stub: Stub,
    pub secrets: Arc<MemorySecrets>,
    pub lane_secrets: Option<Arc<dyn SecretStore>>,
    clock: LaneClock,
    timeouts: Timeouts,
    wall_clock: bool,
    base_override: Option<String>,
    checkout: bool,
    version: String,
    opener: super::account::Opener,
}

pub(crate) fn lane_rig(handle: impl Fn(&Seen) -> Answer + Send + 'static) -> LaneRig {
    lane_rig_with_opts(w::RigOpts::default(), handle)
}

pub(crate) fn lane_rig_with_opts(
    opts: w::RigOpts,
    handle: impl Fn(&Seen) -> Answer + Send + 'static,
) -> LaneRig {
    LaneRig {
        rig: w::rig(opts),
        stub: Stub::start(handle),
        secrets: Arc::new(MemorySecrets::new("kalem-sync-lane-test")),
        lane_secrets: None,
        clock: LaneClock::new(T0),
        timeouts: lane_timeouts(),
        wall_clock: false,
        base_override: None,
        checkout: false,
        version: "2c1-test".into(),
        opener: Arc::new(|_| Ok(())),
    }
}

impl LaneRig {
    pub(crate) fn with_wall_clock(mut self) -> Self {
        self.wall_clock = true;
        self
    }

    pub(crate) fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    pub(crate) fn with_dead_door(mut self) -> Self {
        self.base_override = Some("http://127.0.0.1:9/".to_owned());
        self
    }

    pub(crate) fn with_checkout(mut self) -> Self {
        self.checkout = true;
        self
    }

    pub(crate) fn with_version(mut self, version: &str) -> Self {
        self.version = version.to_owned();
        self
    }

    pub(crate) fn with_opener(mut self, open: super::account::Opener) -> Self {
        self.opener = open;
        self
    }

    pub(crate) fn seed(&self, account: &str) {
        store::write_current(
            self.rig.host.store_fs.as_ref(),
            &self.rig.host.paths,
            account,
        )
        .unwrap();
        self.secrets.set(&token_user(account), TOKEN).unwrap();
        self.secrets
            .set(&account_key_user(account), &encode_account_key(&KEY_BYTES))
            .unwrap();
        self.rig
            .host
            .tokens
            .lock()
            .unwrap()
            .insert(account.to_owned(), TOKEN.to_owned());
    }

    pub(crate) fn start(&self) -> (Arc<Handle>, Arc<Lane>) {
        self.start_with(|_| {})
    }

    fn start_with(&self, configure: impl FnOnce(&mut Start)) -> (Arc<Handle>, Arc<Lane>) {
        let handle = self.rig.host.start();
        let lane = self
            .rig
            .host
            .slot
            .account(|| {
                let mut start = self.start_parts(Arc::clone(&handle));
                configure(&mut start);
                Some(start)
            })
            .expect("the lane starts");
        assert!(
            self.rig.host.wait_snapshot(|s| {
                s.run
                    != SyncRun::Off {
                        reason: SyncOffReason::NotStarted,
                    }
            }),
            "the worker publishes whether it holds the Sync lock"
        );
        (handle, lane)
    }

    fn start_parts(&self, feed: Arc<Handle>) -> Start {
        let base = self
            .base_override
            .clone()
            .unwrap_or_else(|| self.stub.base().to_owned());
        let timeouts = self.timeouts.clone();
        let secrets = self
            .lane_secrets
            .clone()
            .unwrap_or_else(|| Arc::clone(&self.secrets) as Arc<dyn SecretStore>);
        let clock: Clock = if self.wall_clock {
            Arc::new(|| {
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis();
                Millis::from_u64(u64::try_from(ms).unwrap())
            })
        } else {
            self.clock.clock()
        };
        Start {
            paths: self.rig.host.paths.clone(),
            fs: Arc::clone(&self.rig.host.store_fs) as Arc<dyn crate::core::fs::ProjectFs>,
            secrets,
            door: Arc::new(move || Http::for_test(&base, timeouts.clone())),
            fresh_gov: Arc::new(|| SharedGovernor::with_policy(Policy::Hosted)),
            govs: self.rig.host.slot.govs(),
            feed,
            open: Arc::clone(&self.opener),
            wall: crate::sync::worker_tests::wall_of(clock.clone()),
            clock,
            platform: Platform::Linux,
            version: self.version.clone(),
            pin_host: "127.0.0.1".into(),
            checkout: self.checkout,
        }
    }
}

fn remove_script(seen: &Seen) -> Answer {
    if seen.path == "/v1/auth/sign-out" {
        return Answer::status(204);
    }
    if seen.method == "DELETE" {
        return Answer::status(204);
    }
    Answer::json(
        200,
        &devices_json(&KEY_BYTES, w::ACCOUNT, &id('d'), &id('e')),
    )
}

struct FailDelete(Arc<MemorySecrets>);

impl SecretStore for FailDelete {
    fn service(&self) -> &str {
        self.0.service()
    }

    fn get(&self, user: &str) -> crate::core::Result<Option<Zeroizing<String>>> {
        self.0.get(user)
    }

    fn set(&self, user: &str, secret: &str) -> crate::core::Result<()> {
        self.0.set(user, secret)
    }

    fn delete(&self, _user: &str) -> crate::core::Result<()> {
        Err(crate::core::Error::Io {
            path: "keychain".into(),
            source: std::io::Error::other("the test fails the delete"),
        })
    }
}

struct FailRead;

impl SecretStore for FailRead {
    fn service(&self) -> &str {
        "kalem-sync-lane-test"
    }

    fn get(&self, _user: &str) -> crate::core::Result<Option<Zeroizing<String>>> {
        Err(crate::core::Error::Io {
            path: "keychain".into(),
            source: std::io::Error::other("the test fails the read"),
        })
    }

    fn set(&self, _user: &str, _secret: &str) -> crate::core::Result<()> {
        Err(crate::core::Error::Io {
            path: "keychain".into(),
            source: std::io::Error::other("the test fails the write"),
        })
    }

    fn delete(&self, _user: &str) -> crate::core::Result<()> {
        Err(crate::core::Error::Io {
            path: "keychain".into(),
            source: std::io::Error::other("the test fails the delete"),
        })
    }
}

const LOGIN_B: &str = "perahu-kertas";
const LOGIN_A: &str = "layang-layang";
const PASSWORD: &str = "hujan-gerimis-pagi-42";
const NEW_PASSWORD: &str = "pantai-senja-angin-43";
const SALT: [u8; SALT_LEN] = [7u8; SALT_LEN];

fn scope_of(login: &str) -> String {
    fold_login(classify_login(login), &login_text(login)).expect("the test login folds")
}

fn wrap_pw_b64(login: &str, password: &str, salt: &[u8; SALT_LEN]) -> String {
    let scope = scope_of(login);
    let master =
        derive_master(password, &derive_salt(&scope, salt), &KDF_FLOOR, None).expect("the floor");
    let key = AccountKey::from_bytes(Zeroizing::new(KEY_BYTES));
    to_b64url(&seal_wrap_pw(&derive_unlock(&master), &scope, &key).expect("seals"))
}

fn params_json(salt: &[u8; SALT_LEN]) -> String {
    format!(
        r#"{{"salt":"{}","kdf":{{"alg":"argon2id","v":19,"m":65536,"t":3,"p":4}}}}"#,
        to_b64url(salt)
    )
}

fn challenge_json(id: &str) -> String {
    format!(r#"{{"id":"{id}","url":"http://127.0.0.1/challenge#{id}"}}"#)
}

fn token(letter: char) -> String {
    format!("ks1_{letter}{}", "a".repeat(63))
}

fn account_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
    )
}

fn held_json_for(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","loginKind":"username","state":"read_only","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":{{"code":"held","day":"2027-01-04","actBy":null}},"paused":[],"limits":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"usage":{{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}}}"#,
    )
}

fn signup_json(account: &str, device: &str, token: &str) -> String {
    format!(
        r#"{{"accountId":"{account}","deviceId":"{device}","token":"{token}","account":{}}}"#,
        account_json_for(account)
    )
}

fn signin_json(account: &str, device: &str, token: &str, wrap_pw: &str) -> String {
    format!(
        r#"{{"accountId":"{account}","deviceId":"{device}","token":"{token}","wrap":{{"pw":"{wrap_pw}"}},"account":{}}}"#,
        account_json_for(account)
    )
}

fn begin_json(account: &str, ticket: &str, wrap_rec: &str) -> String {
    format!(r#"{{"accountId":"{account}","ticket":"{ticket}","wrap":{{"rec":"{wrap_rec}"}}}}"#)
}

fn finish_json(device: &str, token: &str, account: &str) -> String {
    format!(
        r#"{{"deviceId":"{device}","token":"{token}","account":{}}}"#,
        account_json_for(account)
    )
}

fn limit_json(first: &str, second: &str) -> String {
    format!(
        r#"{{"error":"device_limit","devices":[{},{}]}}"#,
        device_row(first, "linux", "null", false),
        device_row(second, "windows", "null", false),
    )
}

impl LaneRig {
    fn seed_login(&self, account: &str, login: &str) {
        self.secrets.set(&login_user(account), login).unwrap();
    }
}

struct FailSets {
    inner: Arc<MemorySecrets>,
    fail_from: Mutex<usize>,
    sets: Mutex<usize>,
}

impl FailSets {
    fn failing(inner: &Arc<MemorySecrets>, fail_from: usize) -> Self {
        Self {
            inner: Arc::clone(inner),
            fail_from: Mutex::new(fail_from),
            sets: Mutex::new(0),
        }
    }

    fn heal(&self) {
        *self.fail_from.lock().unwrap() = usize::MAX;
    }

    fn set_fail_from(&self, n: usize) {
        *self.fail_from.lock().unwrap() = n;
    }
}

impl SecretStore for FailSets {
    fn service(&self) -> &str {
        self.inner.service()
    }

    fn get(&self, user: &str) -> crate::core::Result<Option<Zeroizing<String>>> {
        self.inner.get(user)
    }

    fn set(&self, user: &str, secret: &str) -> crate::core::Result<()> {
        let mut sets = self.sets.lock().unwrap();
        *sets += 1;
        if *sets >= *self.fail_from.lock().unwrap() {
            return Err(crate::core::Error::Io {
                path: "keychain".into(),
                source: std::io::Error::other("the test fails the write"),
            });
        }
        self.inner.set(user, secret)
    }

    fn delete(&self, user: &str) -> crate::core::Result<()> {
        self.inner.delete(user)
    }
}

fn recovery_auth_b64(kit_text: &str) -> String {
    let r = decode_recovery(kit_text).expect("the kit text decodes");
    to_b64url(derive_recovery_auth(&r).expose())
}

fn wrap_rec_b64(login: &str, kit_text: &str) -> String {
    let scope = scope_of(login);
    let r = decode_recovery(kit_text).expect("the kit text decodes");
    let key = AccountKey::from_bytes(Zeroizing::new(KEY_BYTES));
    to_b64url(&seal_wrap_rec(&derive_recovery_unseal(&r), &scope, &key).expect("seals"))
}

fn tree_snapshot(root: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        entries.sort_by_key(|e| e.as_ref().map(|e| e.path()).unwrap_or_default());
        for entry in entries {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                out.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn vaults_json(ids: &[String]) -> String {
    let rows = ids
        .iter()
        .map(|id| {
            format!(
                r#"{{"id":"{id}","bytes":100,"objects":2,"createdDay":"2027-01-04","cursor":"c1"}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"vaults":[{rows}],"next":null}}"#)
}

fn hex256(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn kproject_answer(vault: &str, title: &str) -> Answer {
    kproject_answer_under(vault, title, &KEY_BYTES)
}

fn kproject_answer_under(vault: &str, title: &str, key: &[u8; 32]) -> Answer {
    kproject_answer_with_id(vault, title, &format!("book-{title}"), key)
}

fn kproject_answer_with_id(vault: &str, title: &str, project_id: &str, key: &[u8; 32]) -> Answer {
    let key = AccountKey::from_bytes(Zeroizing::new(*key));
    let meta = ProjectMeta {
        pk: ProjectKey::from_bytes(random_array::<32>().expect("os randomness")),
        project_id: project_id.to_owned(),
        title: title.to_owned(),
    };
    let sealed = seal_project(&key, vault, &meta).expect("a test seal");
    let hash = hex256(sealed.sha256());
    Answer::status(200)
        .header("ETag", "\"1\"")
        .header("Kalem-Parts", "1")
        .header("Kalem-Hash", &hash)
        .body(sealed.bytes().to_vec())
}

fn kproject_newer_answer(vault: &str, title: &str) -> Answer {
    let key = AccountKey::from_bytes(Zeroizing::new(KEY_BYTES));
    let meta = ProjectMeta {
        pk: ProjectKey::from_bytes(random_array::<32>().expect("os randomness")),
        project_id: format!("book-{title}"),
        title: title.to_owned(),
    };
    let sealed = seal_project(&key, vault, &meta).expect("a test seal");
    let mut bytes = sealed.bytes().to_vec();
    assert!(bytes.len() > 4, "the sealed object holds a version byte");
    bytes[4] = 2;
    let hash = hex256(&part_hash(&bytes));
    Answer::status(200)
        .header("ETag", "\"1\"")
        .header("Kalem-Parts", "1")
        .header("Kalem-Hash", &hash)
        .body(bytes)
}

fn notices_json(rev: &str) -> String {
    format!(
        r#"{{"v":1,"rev":"{rev}","notices":[{{"id":"n-price","kind":"price","severity":"change","publishedOn":"2027-01-04","effectiveOn":"2027-02-01","title":{{"en":"Prices change","id":"Harga berubah"}},"body":{{"en":"New prices soon.","id":"Harga baru segera."}},"link":"https://kalem.ink/prices"}},{{"id":"n-shutdown","kind":"shutdown","severity":"urgent","publishedOn":"2027-01-04","effectiveOn":"2027-01-04","title":{{"en":"Downtime","id":"Gangguan"}},"body":{{"en":"An hour tonight.","id":"Sejam malam ini."}},"link":null}}]}}"#
    )
}

fn meta_json_with(rev: &str, checkout: bool, url: Option<&str>) -> String {
    format!(
        r#"{{"api":1,"contract":"0.13","minClient":"0.1.0","blockedClients":[],"kdfFloor":{{"m":65536,"t":3,"p":4}},"limits":{{"trial":{{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3}},"paid":{{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}}}},"singlePutMax":67108864,"partSize":16777216,"notices":"{rev}","checkout":{checkout},"checkoutUrl":{}}}"#,
        url.map_or("null".to_owned(), |url| format!(r#""{url}""#))
    )
}

fn challenge_json_https(id: &str, host: &str) -> String {
    format!(r#"{{"id":"{id}","url":"https://{host}/challenge#{id}"}}"#)
}

fn kproject_gets(rig: &LaneRig) -> Vec<String> {
    rig.stub
        .seen()
        .into_iter()
        .filter(|seen| seen.method == "GET" && seen.path.ends_with("/o/k/project"))
        .map(|seen| seen.path)
        .collect()
}

fn notices_gets(rig: &LaneRig) -> Vec<super::stub::Seen> {
    rig.stub
        .seen()
        .into_iter()
        .filter(|seen| seen.path == "/v1/notices.json")
        .collect()
}

fn meta_gets(rig: &LaneRig) -> Vec<super::stub::Seen> {
    rig.stub
        .seen()
        .into_iter()
        .filter(|seen| seen.path == "/v1/meta")
        .collect()
}

fn collect_strings(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(text) => out.push(text.clone()),
        serde_json::Value::Array(items) => {
            for item in items {
                collect_strings(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for (key, item) in map {
                out.push(key.clone());
                collect_strings(item, out);
            }
        }
        _ => {}
    }
}

fn recorder() -> (super::account::Opener, Arc<Mutex<Vec<String>>>) {
    let opened = Arc::new(Mutex::new(Vec::new()));
    let open = {
        let opened = Arc::clone(&opened);
        Arc::new(move |url: &str| {
            opened.lock().unwrap().push(url.to_owned());
            Ok(())
        })
    };
    (open, opened)
}

#[test]
fn the_openers_take_no_url() {
    let source = include_str!("../commands/sync.rs");
    for name in [
        "sync_challenge_open",
        "sync_portal_open",
        "sync_checkout_open",
        "sync_notice_open",
    ] {
        let start = source
            .find(&format!("pub async fn {name}("))
            .unwrap_or_else(|| panic!("sync.rs defines {name}"));
        let mut depth = 0;
        let mut end = start;
        for (i, c) in source[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = start + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        for param in source[start..end].split(',') {
            let Some((arg, _)) = param.trim().split_once(':') else {
                continue;
            };
            let arg = arg.trim();
            if arg.contains(' ') || arg.is_empty() {
                continue;
            }
            assert!(
                ["app", "state", "id"].contains(&arg),
                "{name} takes no URL: unexpected parameter {arg}"
            );
        }
    }
}
