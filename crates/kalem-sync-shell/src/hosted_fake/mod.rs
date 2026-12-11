use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use kalem_sync_engine::crypto::derive::{blob_key, content_key, ident_key, name_key};
use kalem_sync_engine::crypto::kdf::{KdfParams, SALT_LEN};
use kalem_sync_engine::crypto::secret::{
    AccountKey, AuthKey, ProjectKey, RecoveryAuth, random_array,
};
use kalem_sync_engine::gov::{Policy, SharedGovernor};
use kalem_sync_engine::hosted::auth::{SignedUp, Signup};
use kalem_sync_engine::hosted::{Method, Platform, Request};
use kalem_sync_engine::meta::{FileMeta, RULE};
use kalem_sync_engine::model::{B3, DeviceId, IdentOf, Key, Millis, ProofEpoch, Stamp};
use kalem_sync_engine::vault::{Sealed, VaultKeys, seal_file};

use super::hosted::{
    HostedRemote, SigninOut, SignupOut, challenge, random_rpid, signin, signup, vault_create_proven,
};
use super::http::{Http, Timeouts};

mod account_lane;
mod auth;
mod budgets;
mod canary;
mod contract;
mod door;
mod history;
mod objects;
mod quota;
mod recovery;
mod smoke;
mod status;
mod stops;
mod two_profile;
mod uploads;
mod vaults;

const T0: u64 = 2677190400000;

const DUMMY_TOKEN: &str = "XXXX.DUMMY.TOKEN.XXXX";

const NOW: u64 = 1799150400000;

fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(5),
        first_byte_base: Duration::from_millis(300),
        first_byte_per_mb: Duration::from_millis(100),
        stall: Duration::from_millis(300),
        poll: Duration::from_millis(5),
    }
}

fn require_fake() -> bool {
    std::env::var("KALEM_SYNC_REQUIRE_FAKE").is_ok_and(|v| v == "1")
}

static SEEN_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn bun_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let cand = dir.join("bun");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let cand = PathBuf::from(home).join(".bun/bin/bun");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn sibling_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KALEM_SYNC_DIR") {
        return PathBuf::from(dir);
    }
    kalem_core::workspace_root()
        .parent()
        .expect("workspace parent")
        .join("kalem-sync")
}

fn serve_path() -> PathBuf {
    if let Some(path) = std::env::var_os("KALEM_SYNC_SERVE_PATH") {
        return PathBuf::from(path);
    }
    sibling_dir().join("fake/serve.ts")
}

#[derive(serde::Deserialize)]
struct SeenRow {
    method: String,
    route: Option<String>,
    status: u16,
    code: Option<String>,
}

struct Fake {
    child: Child,
    base: String,
    control: Http,
}

impl Fake {
    fn up(now: u64, settings: &serde_json::Value) -> Option<Self> {
        Self::up_with_script(now, settings, None)
    }

    fn up_with_script(
        now: u64,
        settings: &serde_json::Value,
        script: Option<&str>,
    ) -> Option<Self> {
        let bun = bun_path().unwrap_or_else(|| {
            panic!("hosted_fake: bun is missing (a gate prerequisite); cannot start the fake")
        });
        let serve = serve_path();
        if !serve.is_file() {
            if require_fake() {
                panic!(
                    "hosted_fake: KALEM_SYNC_REQUIRE_FAKE=1 but no fake at {}",
                    serve.display()
                );
            }
            println!(
                "hosted_fake SKIP: no sibling fake at {} (set KALEM_SYNC_DIR; strict gate runs set KALEM_SYNC_REQUIRE_FAKE=1, where this fails instead)",
                serve.display()
            );
            return None;
        }
        let mut command = Command::new(&bun);
        if let Some(script) = script {
            command.args(["--eval", script]);
        } else {
            command.arg(&serve).args(["--port", "0"]);
        }
        let mut child = command
            .current_dir(sibling_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("hosted_fake: bun would not start: {e}"));
        let port = {
            let stdout = child.stdout.take().expect("piped stdout");
            let mut lines = BufReader::new(stdout).lines();
            match lines.next() {
                Some(Ok(line)) if line.starts_with("port=") => line
                    .strip_prefix("port=")
                    .expect("the prefix matched")
                    .to_owned(),
                _ => {
                    let mut err = String::new();
                    if let Some(stderr) = child.stderr.take() {
                        use std::io::Read;
                        let _ = BufReader::new(stderr).read_to_string(&mut err);
                    }
                    let _ = child.kill();
                    panic!("hosted_fake: the fake printed no port line: {err}");
                }
            }
        };
        let base = format!("http://127.0.0.1:{port}");
        let control = Http::for_test(&base, timeouts());
        let fake = Self {
            child,
            base,
            control,
        };
        fake.reset(now, settings);
        Some(fake)
    }

    fn control(&self, method: Method, path: &str, body: &str) -> (u16, Vec<u8>) {
        let req = Request::new(method, path.to_owned()).json(body.to_owned());
        match self.control.send(&req, None) {
            Ok(res) => (res.status(), res.body().to_vec()),
            Err(error) => panic!("hosted_fake: {path} did not answer: {error}"),
        }
    }

    fn control_204(&self, path: &str, body: &str) {
        let (status, _) = self.control(Method::Post, path, body);
        assert_eq!(status, 204, "{path} answers 204");
    }

    fn reset(&self, now: u64, settings: &serde_json::Value) {
        let body = serde_json::json!({ "now": now, "settings": settings }).to_string();
        self.control_204("/test/reset", &body);
    }

    fn advance(&self, ms: u64) {
        self.control_204(
            "/test/advance",
            &serde_json::json!({ "ms": ms }).to_string(),
        );
    }

    fn mint_code(&self, grant: &str, expires_day: Option<&str>) -> String {
        let mut body = serde_json::json!({ "grant": grant });
        if let Some(day) = expires_day {
            body["expiresDay"] = serde_json::Value::String(day.to_owned());
        }
        let (status, bytes) = self.control(Method::Post, "/test/mint-code", &body.to_string());
        assert_eq!(status, 200, "mint-code answers 200");
        let parsed: serde_json::Value =
            serde_json::from_slice(&bytes).expect("mint-code answers JSON");
        parsed["code"]
            .as_str()
            .expect("mint-code names a code")
            .to_owned()
    }

    fn subscription(&self, account_id: &str, id: &str, status: &str, until: u64) {
        let body = serde_json::json!({
            "accountId": account_id,
            "sub": { "id": id, "status": status, "until": until },
        })
        .to_string();
        self.control_204("/test/subscription", &body);
    }

    fn guard(&self, mode: &str) {
        let body = serde_json::json!({ "mode": mode }).to_string();
        self.control_204("/test/guard", &body);
    }

    fn hold(&self, account_id: &str) {
        let body = serde_json::json!({ "accountId": account_id }).to_string();
        self.control_204("/test/hold", &body);
    }

    fn warn(&self, account_id: &str, code: Option<&str>, act_by: Option<&str>) {
        let mut notice = serde_json::Map::new();
        if let Some(code) = code {
            notice.insert("code".into(), serde_json::Value::String(code.into()));
        }
        if let Some(act_by) = act_by {
            notice.insert("actBy".into(), serde_json::Value::String(act_by.into()));
        }
        let body = serde_json::json!({
            "accountId": account_id,
            "notice": notice,
        })
        .to_string();
        self.control_204("/test/warn", &body);
    }

    fn solve(&self, id: &str, token: &str) -> u16 {
        let path = format!("/v1/challenge/{id}/solve");
        let req = Request::new(Method::Post, path).json(format!(r#"{{"turnstile":"{token}"}}"#));
        match self.control.send(&req, None) {
            Ok(res) => res.status(),
            Err(error) => panic!("hosted_fake: the solve did not answer: {error}"),
        }
    }

    fn seen(&self) -> Vec<SeenRow> {
        let req = Request::new(Method::Get, "/test/seen".to_owned());
        match self.control.send(&req, None) {
            Ok(res) => {
                assert_eq!(res.status(), 200, "/test/seen answers 200");
                serde_json::from_slice(res.body()).expect("/test/seen answers JSON")
            }
            Err(error) => panic!("hosted_fake: /test/seen did not answer: {error}"),
        }
    }

    fn kill(&mut self) {
        self.child.stdout.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn append_seen(&self) {
        let Ok(path) = std::env::var("KALEM_SYNC_SEEN_FILE") else {
            return;
        };
        if path.is_empty() {
            return;
        }
        let req = Request::new(Method::Get, "/test/seen".to_owned());
        let Ok(res) = self.control.send(&req, None) else {
            return;
        };
        if res.status() != 200 {
            return;
        }
        let rows: Vec<SeenRow> = match serde_json::from_slice(res.body()) {
            Ok(rows) => rows,
            Err(_) => return,
        };
        let mut out = String::new();
        for row in &rows {
            out.push_str(&row.method);
            out.push('\t');
            out.push_str(row.route.as_deref().unwrap_or(""));
            out.push('\t');
            out.push_str(&row.status.to_string());
            if let Some(code) = row.code.as_deref() {
                out.push('\t');
                out.push_str(code);
            }
            out.push('\n');
        }
        let lock = SEEN_LOCK.get_or_init(|| Mutex::new(()));
        let _held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        use std::io::Write;
        let mut file = match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(_) => return,
        };
        let _ = file.write_all(out.as_bytes());
    }

    fn shutdown(&mut self) {
        drop(self.child.stdin.take());
        for _ in 0..100 {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.append_seen();
        self.shutdown();
    }
}

fn auth_key() -> AuthKey {
    AuthKey::from_bytes(random_array::<32>().expect("os randomness"))
}

fn recovery_auth() -> RecoveryAuth {
    RecoveryAuth::from_bytes(random_array::<32>().expect("os randomness"))
}

fn account_key() -> AccountKey {
    AccountKey::from_bytes(random_array::<32>().expect("os randomness"))
}

fn project_key() -> ProjectKey {
    ProjectKey::from_bytes(random_array::<32>().expect("os randomness"))
}

fn kdf() -> KdfParams {
    KdfParams::new("argon2id", 19, 65536, 3, 4).expect("the floor")
}

fn gov_hosted() -> SharedGovernor {
    SharedGovernor::with_policy(Policy::Hosted)
}

fn vault_keys() -> VaultKeys {
    let pk = project_key();
    VaultKeys {
        rpid: "aaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn sealed_file(keys: &VaultKeys, path: &str, content: &[u8]) -> (Key, Sealed) {
    let key = keys.key_of(path, &IdentOf::NoId);
    let meta = FileMeta {
        path: path.to_owned(),
        stamp: Stamp {
            counter: 1,
            device: DeviceId::parse("abcdefgh").expect("a test device"),
        },
        base: None,
        size: content.len() as u64,
        blake3: B3::of(content),
        deflate: false,
        blob: None,
        ident: None,
        rule: RULE,
    };
    let sealed = seal_file(keys, &key, &meta, content).expect("a test seal");
    (key, sealed)
}

trait FlowErr<T> {
    fn flow_err(self, msg: &str) -> super::hosted::FlowError;
}

impl<T> FlowErr<T> for Result<T, super::hosted::FlowError> {
    fn flow_err(self, msg: &str) -> super::hosted::FlowError {
        match self {
            Err(error) => error,
            Ok(_) => panic!("{msg}"),
        }
    }
}

struct Fx {
    fake: Fake,
    http: Http,
    gov: SharedGovernor,
    now: Millis,
    keys: VaultKeys,
    salt: [u8; SALT_LEN],
    kdf: KdfParams,
    auth: AuthKey,
    rec: RecoveryAuth,
    wrap_pw: Vec<u8>,
    wrap_rec: Vec<u8>,
    signed: Box<SignedUp>,
    vault: String,
    epoch: ProofEpoch,
}

fn put_history(
    fx: &Fx,
    vault: &str,
    epoch: &ProofEpoch,
    key: &str,
    bytes: &[u8],
    tip: &str,
    parent: Option<&str>,
) -> kalem_sync_engine::hosted::Response {
    use kalem_sync_engine::crypto::multipart::part_hash;
    use kalem_sync_engine::hosted::objects::VAULT_EPOCH_HEADER;

    let mut request = Request::new(Method::Put, format!("/v1/vaults/{vault}/o/{key}"))
        .header("If-None-Match", "*".to_owned())
        .header(VAULT_EPOCH_HEADER, epoch.as_str().to_owned())
        .header("Kalem-History-Tip", tip.to_owned())
        .header("Kalem-Hash", super::hosted::hex256(&part_hash(bytes)))
        .header("Content-Length", bytes.len().to_string())
        .bytes(bytes.to_vec());
    if let Some(parent) = parent {
        request = request.header("Kalem-History-Parent", parent.to_owned());
    }
    fx.http
        .send(&request, Some(fx.token()))
        .expect("the fake answers the History PUT")
}

impl Fx {
    const LOGIN: &str = "e35writer";

    fn put_scratch(&self, body: Vec<u8>) -> kalem_sync_engine::model::Version {
        use kalem_sync_engine::crypto::multipart::part_hash;
        let req = Request::new(
            Method::Put,
            format!("/v1/vaults/{}/o/x/scratch", self.vault),
        )
        .header("If-None-Match", "*".to_owned())
        .header("Content-Length", body.len().to_string())
        .header("Kalem-Hash", super::hosted::hex256(&part_hash(&body)))
        .bytes(body);
        let response = self
            .http
            .send(&req, Some(self.token()))
            .expect("scratch PUT answers");
        assert_eq!(response.status(), 201, "scratch PUT lands");
        super::hosted::other_key_version(&response).expect("scratch PUT has a version")
    }

    fn delete_scratch(&self, version: &kalem_sync_engine::model::Version) {
        let req = super::hosted::object_delete_request(&self.vault, "x/scratch", version);
        let response = self
            .http
            .send(&req, Some(self.token()))
            .expect("scratch DELETE answers");
        assert_eq!(response.status(), 204, "scratch DELETE lands");
    }

    fn setup(settings: serde_json::Value) -> Option<Self> {
        Some(Self::with_fake(Fake::up(T0, &settings)?))
    }

    fn with_fake(fake: Fake) -> Self {
        let http = Http::for_test(&fake.base, timeouts());
        let gov = SharedGovernor::with_policy(Policy::Hosted);
        let now = Millis::from_u64(NOW);
        let salt = [3u8; SALT_LEN];
        let kdf = kdf();
        let auth = auth_key();
        let rec = recovery_auth();
        let wrap_pw = b"wrap-pw-envelope-bytes".to_vec();
        let wrap_rec = b"wrap-rec-envelope-bytes".to_vec();
        let signed = match signup_login(
            &fake,
            &http,
            &gov,
            now,
            Self::LOGIN,
            &salt,
            &kdf,
            &auth,
            &rec,
            &wrap_pw,
            &wrap_rec,
        ) {
            SignupOut::SignedUp(signed, _) => signed,
            _ => panic!("the fixture's sign-up lands"),
        };
        let rpid = random_rpid().expect("os randomness for the vault id");
        let (vault, epoch) =
            vault_create_proven(&http, &gov, now, signed.token.expose(), &rpid, &|| {
                random_rpid().expect("os randomness for the vault id")
            })
            .expect("the fixture's vault creates");
        Self {
            fake,
            http,
            gov,
            now,
            keys: vault_keys(),
            salt,
            kdf,
            auth,
            rec,
            wrap_pw,
            wrap_rec,
            signed,
            vault,
            epoch,
        }
    }

    fn account_id(&self) -> &str {
        &self.signed.account_id
    }

    fn token(&self) -> &str {
        self.signed.token.expose()
    }

    fn bind(&self) -> HostedRemote {
        HostedRemote::bind(
            &self.http,
            &self.gov,
            self.vault.clone(),
            self.token(),
            self.now,
        )
    }

    fn signin_here(&self, login: &str, auth: &AuthKey, replace: Option<&str>) -> SigninOut {
        signin(
            &self.http,
            &self.gov,
            self.now,
            login,
            auth,
            Platform::Linux,
            replace,
        )
        .expect("sign-in answers")
    }
}

#[allow(clippy::too_many_arguments)]
fn signup_login(
    fake: &Fake,
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    login: &str,
    salt: &[u8; SALT_LEN],
    kdf: &KdfParams,
    auth: &AuthKey,
    rec: &RecoveryAuth,
    wrap_pw: &[u8],
    wrap_rec: &[u8],
) -> SignupOut {
    let asked = challenge(http, gov, now).expect("the challenge issues");
    assert_eq!(
        fake.solve(&asked.id, DUMMY_TOKEN),
        204,
        "the dummy token solves"
    );
    let args = Signup {
        challenge: &asked.id,
        login,
        salt,
        kdf,
        auth_key: auth,
        recovery_auth: rec,
        wrap_pw,
        wrap_rec,
        platform: Platform::Linux,
    };
    signup(http, gov, now, &args).expect("sign-up answers")
}
