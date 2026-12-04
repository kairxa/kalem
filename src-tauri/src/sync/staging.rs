use std::time::{Duration, Instant};

use kalem_sync_engine::crypto::derive::{
    auth_key, blob_key, content_key, ident_key, master, name_key, salt,
};
use kalem_sync_engine::crypto::kdf::{KdfParams, SALT_LEN};
use kalem_sync_engine::crypto::secret::{
    AuthKey, ProjectKey, RecoveryAuth, Zeroizing, random_array,
};
use kalem_sync_engine::crypto::unicode::fold_login;
use kalem_sync_engine::gov::{Policy, SharedGovernor};
use kalem_sync_engine::hosted::Platform;
use kalem_sync_engine::hosted::auth::{Signup, classify_login, login_text};
use kalem_sync_engine::meta::{FileMeta, RULE};
use kalem_sync_engine::model::{B3, DeviceId, IdentOf, Key, Millis, Stamp};
use kalem_sync_engine::remote::{Cond, Prefix, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::vault::{Sealed, VaultKeys, seal_file};

use super::hosted::{
    AccountDeleteOut, ChallengePoll, FlowError, HostedRemote, ParamsOut, SigninOut, SignupOut,
    account_delete, challenge, challenge_poll, device_delete, meta, meta_sizes_ok, params,
    random_rpid, signin, signup, vault_create_proven,
};
use super::http::{Http, STAGING_BASE_URL, Timeouts};
use super::live::{Action, Live};

use super::staging_file::{Mode, SECRET_VAR, Secrets, resolve};

const CONTRACT_PIN: &str = "0.15";

struct Step {
    name: &'static str,
    ok: bool,
}

fn render_summary(steps: &[Step], requests: usize, account: &str, utc: &str) -> String {
    let mut out = String::new();
    let held = steps.iter().filter(|step| step.ok).count();
    out.push_str(&format!(
        "staging smoke: {held}/{} steps held\n",
        steps.len()
    ));
    for step in steps {
        out.push_str(&format!(
            "{}: {}\n",
            step.name,
            if step.ok { "ok" } else { "FAILED" }
        ));
    }
    out.push_str(&format!(
        "requests: {requests}\naccount: {account}\nutc: {utc}\n"
    ));
    out
}

struct TeardownReport {
    device: bool,
    account: Option<bool>,
    causes: Vec<String>,
}

impl TeardownReport {
    fn held(&self) -> bool {
        self.device && self.account.unwrap_or(true)
    }

    fn describe(&self) -> String {
        if self.causes.is_empty() {
            "the teardown failed".to_owned()
        } else {
            format!("the teardown failed: {}", self.causes.join("; "))
        }
    }
}

struct Teardown {
    http: Http,
    gov: SharedGovernor,
    token: Zeroizing<String>,
    device: String,
    auth: Option<AuthKey>,
}

impl Teardown {
    fn run(&self) -> TeardownReport {
        let now = elapsed_now();
        let mut causes = Vec::new();
        let account = self.auth.as_ref().map(|auth| {
            match account_delete(&self.http, &self.gov, now, &self.token, auth) {
                Ok(AccountDeleteOut::Deleted) => true,
                Ok(AccountDeleteOut::BadCredentials) => {
                    causes.push("account-delete bad credentials".to_owned());
                    false
                }
                Err(error) => {
                    causes.push(self.cause("account-delete", &error));
                    false
                }
            }
        });
        let device = if account == Some(true) {
            true
        } else {
            match device_delete(&self.http, &self.gov, now, &self.token, &self.device) {
                Ok(()) => true,
                Err(error) => {
                    causes.push(self.cause("device-delete", &error));
                    false
                }
            }
        };
        TeardownReport {
            device,
            account,
            causes,
        }
    }

    fn cause(&self, flow: &str, error: &FlowError) -> String {
        match error {
            FlowError::Stopped(kind) => format!("{flow} stopped ({kind:?})"),
            FlowError::Refused { retry_at: None, .. } => match self.gov.lock().stopped() {
                Some(kind) => format!("{flow} refused under stop ({kind:?})"),
                None => format!("{flow} failed: {error:?}"),
            },
            error => format!("{flow} failed: {error:?}"),
        }
    }
}

struct Guard {
    inner: Option<Teardown>,
}

impl Guard {
    fn finish(&mut self) -> TeardownReport {
        match self.inner.take() {
            Some(teardown) => teardown.run(),
            None => TeardownReport {
                device: true,
                account: None,
                causes: Vec::new(),
            },
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(teardown) = self.inner.take() {
            let _ = teardown.run();
        }
    }
}

fn elapsed_now() -> Millis {
    crate::sync::worker::elapsed_clock()()
}

fn utc_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn smoke_keys(rpid: &str) -> VaultKeys {
    let pk =
        ProjectKey::from_bytes(random_array::<32>().expect("os randomness for the smoke keys"));
    VaultKeys {
        rpid: rpid.to_owned(),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn seal_smoke(keys: &VaultKeys, path: &str, content: &[u8]) -> (Key, Sealed) {
    let key = keys.key_of(path, &IdentOf::NoId);
    let meta = FileMeta {
        path: path.to_owned(),
        stamp: Stamp {
            counter: 1,
            device: DeviceId::parse("smokedev").expect("the smoke device parses"),
        },
        base: None,
        size: content.len() as u64,
        blake3: B3::of(content),
        deflate: false,
        blob: None,
        ident: None,
        rule: RULE,
    };
    let sealed = seal_file(keys, &key, &meta, content).expect("the smoke seals");
    (key, sealed)
}

struct Session {
    token: Zeroizing<String>,
    device: String,
    account: String,
    auth: Option<AuthKey>,
}

fn smoke_login() -> String {
    format!(
        "smoke{:016x}{:016x}",
        rand::random::<u64>(),
        rand::random::<u64>()
    )
}

fn signup_session(http: &Http, gov: &SharedGovernor) -> Result<Session, String> {
    let asked = challenge(http, gov, elapsed_now())
        .map_err(|error| format!("challenge failed: {error:?}"))?;
    let want = format!("{STAGING_BASE_URL}/challenge#");
    if !asked.url.starts_with(&want) {
        return Err("the challenge names a page off the staging host".to_owned());
    }
    let status = http
        .solve_staging_challenge(gov, elapsed_now(), &asked.id)
        .ok_or("the staging solve request failed")?;
    if status != 204 {
        return Err(format!("the solve answered {status}, want 204"));
    }
    let mut passed = false;
    for _ in 0..30 {
        match challenge_poll(http, gov, elapsed_now(), &asked.id) {
            Ok(ChallengePoll::Passed) => {
                passed = true;
                break;
            }
            Ok(ChallengePoll::Pending) => std::thread::sleep(Duration::from_secs(1)),
            _ => return Err("the challenge poll failed".to_owned()),
        }
    }
    if !passed {
        return Err("the challenge never passed".to_owned());
    }
    let server_salt: [u8; SALT_LEN] = rand::random();
    let kdf = KdfParams::new("argon2id", 19, 65536, 3, 4).expect("the floor builds");
    let auth = AuthKey::from_bytes(random_array::<32>().expect("os randomness for the smoke auth"));
    let rec = RecoveryAuth::from_bytes(
        random_array::<32>().expect("os randomness for the smoke recovery"),
    );
    let wrap_pw = b"staging-smoke-wrap-pw".to_vec();
    let wrap_rec = b"staging-smoke-wrap-rec".to_vec();
    for _ in 0..3 {
        let login = smoke_login();
        let args = Signup {
            challenge: &asked.id,
            login: &login,
            salt: &server_salt,
            kdf: &kdf,
            auth_key: &auth,
            recovery_auth: &rec,
            wrap_pw: &wrap_pw,
            wrap_rec: &wrap_rec,
            platform: Platform::Linux,
        };
        match signup(http, gov, elapsed_now(), &args) {
            Ok(SignupOut::SignedUp(signed, _)) => {
                return Ok(Session {
                    token: signed.token.into_zeroizing(),
                    device: signed.device_id.clone(),
                    account: signed.account_id.clone(),
                    auth: Some(auth),
                });
            }
            Ok(SignupOut::LoginTaken) => continue,
            Ok(SignupOut::LoginInvalid) => {
                return Err("sign-up refused the smoke login".to_owned());
            }
            Ok(SignupOut::Closing) => return Err("sign-up refused: closing".to_owned()),
            Ok(SignupOut::NoChallenge) => return Err("sign-up refused: challenge".to_owned()),
            Ok(SignupOut::KdfTooWeak) => return Err("sign-up refused: kdf".to_owned()),
            Err(error) => return Err(format!("sign-up failed: {error:?}")),
        }
    }
    Err("sign-up took no login".to_owned())
}

fn signin_session(
    http: &Http,
    gov: &SharedGovernor,
    login: &str,
    password: &str,
) -> Result<Session, String> {
    let held = match params(http, gov, elapsed_now(), login, None) {
        Ok(ParamsOut::Params(held)) => held,
        Ok(ParamsOut::KdfRefused(_)) => {
            return Err("params refused the KDF settings".to_owned());
        }
        Ok(ParamsOut::LoginInvalid) => return Err("params refused the login".to_owned()),
        Err(error) => return Err(format!("params failed: {error:?}")),
    };
    let folded = fold_login(classify_login(login), &login_text(login))
        .ok_or_else(|| "the login would not fold".to_owned())?;
    let salted = salt(&folded, &held.salt);
    let derived = master(password, &salted, &held.kdf, None)
        .map_err(|_| "the password hash failed".to_owned())?;
    let auth = auth_key(&derived);
    match signin(
        http,
        gov,
        elapsed_now(),
        login,
        &auth,
        Platform::Linux,
        None,
    ) {
        Ok(SigninOut::SignedIn(signed, _)) => Ok(Session {
            token: signed.token.into_zeroizing(),
            device: signed.device_id.clone(),
            account: signed.account_id.clone(),
            auth: None,
        }),
        Ok(SigninOut::BadCredentials) => Err("sign-in refused the credentials".to_owned()),
        Ok(SigninOut::DeviceLimit(_)) => Err("sign-in hit the device limit".to_owned()),
        Err(error) => Err(format!("sign-in failed: {error:?}")),
    }
}

fn check_meta(http: &Http, gov: &SharedGovernor) -> Result<(), String> {
    let viewed =
        meta(http, gov, elapsed_now()).map_err(|error| format!("meta failed: {error:?}"))?;
    if viewed.contract != CONTRACT_PIN {
        return Err("meta moved the contract pin".to_owned());
    }
    if !meta_sizes_ok(&viewed) {
        return Err("meta moved the sizes (Update Kalem)".to_owned());
    }
    Ok(())
}

fn round_trip(http: &Http, gov: &SharedGovernor, token: &str) -> Result<String, String> {
    let rpid = random_rpid().ok_or_else(|| "no randomness for the vault id".to_owned())?;
    let (vault, epoch) = vault_create_proven(http, gov, elapsed_now(), token, &rpid, &|| {
        random_rpid().expect("os randomness for the vault id")
    })
    .map_err(|error| format!("vault create failed: {error:?}"))?;
    let keys = smoke_keys(&vault);
    let mut remote = HostedRemote::bind(http, gov, vault.clone(), token, elapsed_now());
    let (key, sealed) = seal_smoke(
        &keys,
        "smoke/scene.md",
        b"the staging smoke writes this scene",
    );
    let want = sealed.bytes().to_vec();
    remote.set_now(elapsed_now());
    let proof = remote.exec_proven(&RemoteOp::Put {
        epoch: Some(epoch.clone()),
        key: key.clone(),
        cond: Cond::IfNoneMatchAny,
        body: sealed,
    });
    if proof.epoch.as_ref() != Some(&epoch) {
        return Err("the put epoch differs from vault creation".to_owned());
    }
    let stored = match proof.result {
        Ok(Reply::Stored { version, .. }) => version,
        Ok(_) => return Err("the put answered beside Stored".to_owned()),
        Err(error) => return Err(format!("the put failed: {error:?}")),
    };
    remote.set_now(elapsed_now());
    let page = remote.exec_proven(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    });
    if page.epoch.as_ref() != Some(&epoch) {
        return Err("the listing epoch differs from the put".to_owned());
    }
    let items = match page.result {
        Ok(Reply::Listed { items, .. }) => items,
        Ok(_) => return Err("the list answered beside Listed".to_owned()),
        Err(error) => return Err(format!("the list failed: {error:?}")),
    };
    if !items.iter().any(|row| row.key == key) {
        return Err("the list misses the smoke key".to_owned());
    }
    remote.set_now(elapsed_now());
    let read = remote.exec_proven(&RemoteOp::Get { key });
    if read.epoch.as_ref() != Some(&epoch) {
        return Err("the read epoch differs from the put".to_owned());
    }
    match read.result {
        Ok(Reply::Object { version, body, .. }) => {
            if Some(version) != stored {
                return Err("the get version differs from the stored one".to_owned());
            }
            if body.bytes() != want.as_slice() {
                return Err("the get bytes differ from the put bytes".to_owned());
            }
        }
        Ok(_) => return Err("the get answered beside Object".to_owned()),
        Err(error) => return Err(format!("the get failed: {error:?}")),
    }
    Ok(vault)
}

fn write_second(http: &Http, gov: &SharedGovernor, token: &str, vault: &str) -> Result<(), String> {
    let keys = smoke_keys(vault);
    let mut remote = HostedRemote::bind(http, gov, vault.to_owned(), token, elapsed_now());
    let (key, sealed) = seal_smoke(
        &keys,
        "smoke/scene2.md",
        b"the staging smoke edits the scene",
    );
    remote.set_now(elapsed_now());
    let page = remote.exec_proven(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    });
    let epoch = page
        .epoch
        .ok_or_else(|| "the vault listing lacks an epoch".to_owned())?;
    if !matches!(page.result, Ok(Reply::Listed { .. })) {
        return Err("the vault listing failed".to_owned());
    }
    let proof = remote.exec_proven(&RemoteOp::Put {
        epoch: Some(epoch.clone()),
        key,
        cond: Cond::IfNoneMatchAny,
        body: sealed,
    });
    if proof.epoch.as_ref() != Some(&epoch) {
        return Err("the second put epoch differs from the listing".to_owned());
    }
    match proof.result {
        Ok(Reply::Stored { .. }) => Ok(()),
        Ok(_) => Err("the second put answered beside Stored".to_owned()),
        Err(error) => Err(format!("the second put failed: {error:?}")),
    }
}

fn wait_for(live: &mut Live, bound: Duration, mut seen: impl FnMut(&Action) -> bool) -> bool {
    let end = Instant::now() + bound;
    while Instant::now() < end {
        for action in live.step(elapsed_now()) {
            if seen(&action) {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    false
}

fn live_connect(live: &mut Live, vault: &str) -> Result<(), String> {
    let mut up = false;
    let mut moved = false;
    let end = Instant::now() + Duration::from_secs(90);
    while Instant::now() < end {
        for action in live.step(elapsed_now()) {
            match &action {
                Action::Up => up = true,
                Action::RemoteMoved { vault: at } if at.as_str() == vault => moved = true,
                _ => {}
            }
        }
        if up && moved {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    if !up {
        return Err("live never came up".to_owned());
    }
    Err("hello never moved the smoke vault".to_owned())
}

fn live_changed(live: &mut Live, vault: &str) -> Result<(), String> {
    if wait_for(
        live,
        Duration::from_secs(60),
        |action| matches!(action, Action::RemoteMoved { vault: at } if at.as_str() == vault),
    ) {
        Ok(())
    } else {
        Err("changed never moved the smoke vault".to_owned())
    }
}

fn live_replaced(
    http: &Http,
    gov: &SharedGovernor,
    token: &str,
    live: &mut Live,
    header: &(String, String),
) -> Result<(), String> {
    let mut second = Live::for_staging_test(
        http.for_vault(),
        gov.clone(),
        Zeroizing::new(token.to_owned()),
        rand::random(),
        elapsed_now(),
    );
    second.set_extra_header(&header.0, &header.1);
    if !wait_for(&mut second, Duration::from_secs(90), |action| {
        matches!(action, Action::Up)
    }) {
        return Err("the second channel never came up".to_owned());
    }
    if !wait_for(live, Duration::from_secs(60), |action| {
        matches!(action, Action::Down)
    }) {
        return Err("the first channel never went down".to_owned());
    }
    drop(second);
    std::thread::sleep(Duration::from_secs(2));
    let mut up = live
        .note_focus(elapsed_now())
        .iter()
        .any(|action| matches!(action, Action::Up));
    if !up {
        up = wait_for(live, Duration::from_secs(90), |action| {
            matches!(action, Action::Up)
        });
    }
    if up {
        Ok(())
    } else {
        Err("the channel never reconnected".to_owned())
    }
}

fn run_smoke(
    secrets: &Secrets,
    http: &Http,
    gov: &SharedGovernor,
    steps: &mut Vec<Step>,
    account: &mut String,
    guard: &mut Guard,
) -> Option<String> {
    if let Err(line) = check_meta(http, gov) {
        steps.push(Step {
            name: "meta",
            ok: false,
        });
        return Some(line);
    }
    steps.push(Step {
        name: "meta",
        ok: true,
    });
    let session = match &secrets.mode {
        Mode::SignIn { login, password } => signin_session(http, gov, login, password),
        Mode::SignUp => signup_session(http, gov),
    };
    let session = match session {
        Ok(session) => {
            steps.push(Step {
                name: "auth",
                ok: true,
            });
            session
        }
        Err(line) => {
            steps.push(Step {
                name: "auth",
                ok: false,
            });
            return Some(line);
        }
    };
    *account = session.account.clone();
    guard.inner = Some(Teardown {
        http: http.for_vault(),
        gov: gov.clone(),
        token: session.token.clone(),
        device: session.device.clone(),
        auth: session.auth,
    });
    let vault = match round_trip(http, gov, &session.token) {
        Ok(vault) => {
            steps.push(Step {
                name: "objects",
                ok: true,
            });
            vault
        }
        Err(line) => {
            steps.push(Step {
                name: "objects",
                ok: false,
            });
            return Some(line);
        }
    };
    let mut live = Live::for_staging_test(
        http.for_vault(),
        gov.clone(),
        session.token.clone(),
        rand::random(),
        elapsed_now(),
    );
    live.set_extra_header(&secrets.header.0, &secrets.header.1);
    if let Err(line) = live_connect(&mut live, &vault) {
        steps.push(Step {
            name: "live-connect",
            ok: false,
        });
        return Some(line);
    }
    steps.push(Step {
        name: "live-connect",
        ok: true,
    });
    if let Err(line) = write_second(http, gov, &session.token, &vault)
        .and_then(|()| live_changed(&mut live, &vault))
    {
        steps.push(Step {
            name: "live-changed",
            ok: false,
        });
        return Some(line);
    }
    steps.push(Step {
        name: "live-changed",
        ok: true,
    });
    if let Err(line) = live_replaced(http, gov, &session.token, &mut live, &secrets.header) {
        steps.push(Step {
            name: "live-4002",
            ok: false,
        });
        return Some(line);
    }
    steps.push(Step {
        name: "live-4002",
        ok: true,
    });
    None
}

#[test]
#[ignore = "staging: the smoke runs by hand with KALEM_SYNC_STAGING_SECRET_FILE, never in the gate (D6.4)"]
fn staging_smoke() {
    let secrets = match resolve(std::env::var(SECRET_VAR).ok().as_deref()) {
        Ok(None) => {
            println!(
                "staging smoke SKIP: {SECRET_VAR} names no readable secret file; the smoke runs by hand only, never in the gate (D6.4)"
            );
            return;
        }
        Ok(Some(secrets)) => secrets,
        Err(error) => panic!("staging smoke: the secret file would not parse: {error}"),
    };
    let mut steps: Vec<Step> = Vec::new();
    let mut account = String::from("none");
    let http = Http::for_staging_test(&secrets.host, Timeouts::default());
    http.set_extra_header(&secrets.header.0, &secrets.header.1);
    http.set_tap();
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let mut guard = Guard { inner: None };
    let phases = run_smoke(&secrets, &http, &gov, &mut steps, &mut account, &mut guard);
    let mut failure = phases;
    if guard.inner.is_some() {
        let report = guard.finish();
        steps.push(Step {
            name: "teardown-device",
            ok: report.device,
        });
        if let Some(ok) = report.account {
            steps.push(Step {
                name: "teardown-account",
                ok,
            });
        }
        if !report.held() {
            failure = failure.or_else(|| Some(report.describe()));
        }
    }
    let summary = render_summary(&steps, http.take_tap().len(), &account, &utc_now());
    println!("{summary}");
    if let Some(line) = failure {
        panic!("staging smoke: {line}");
    }
}

#[cfg(test)]
#[path = "staging_tests.rs"]
mod tests;
