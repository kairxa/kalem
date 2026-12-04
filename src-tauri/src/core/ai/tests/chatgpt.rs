use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::fake::{Fake, Reply, Req, test_timeouts};
use super::{FakeBrowser, fixture, stream};
use crate::core::ai::Ai;
use crate::core::ai::chatgpt::{REFRESH_DEAD, SCOPE};
use crate::core::ai::http::{Endpoints, Net, Timeouts, parse_query};
use crate::core::ai::model::*;
use crate::core::ai::oauth::{b64url, challenge};
use crate::core::ai::secrets::{MemorySecrets, SecretStore};
use crate::core::ai::service::lock;
use crate::core::fs::StdFs;

pub const ISSUED: &str = "app_issued_1";
pub const PLAN_SCOPE_GRANTED: &str =
    "chatgpt.tokens.use.direct email offline_access openid profile resource.invoke";
pub const NO_PLAN_SCOPE: &str = "email offline_access openid profile resource.invoke";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Callback {
    Normal,
    Denied,
    WrongStateFirst,
    NoClientId,
    OtherClientId,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IdToken {
    Good,
    BadSig,
    BadAud,
    BadNonce,
    BadIss,
    Expired,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Refresh {
    Rotate,
    Error(String),
    Unavailable,
}

#[derive(Debug, Clone)]
pub struct Scenario {
    pub callback: Callback,
    pub id_token: IdToken,
    pub scope: String,
    pub scope_in_token: bool,
    pub refresh: Refresh,
    pub revoke_status: u16,
    pub expires_in: u64,
}

impl Default for Scenario {
    fn default() -> Self {
        Scenario {
            callback: Callback::Normal,
            id_token: IdToken::Good,
            scope: PLAN_SCOPE_GRANTED.into(),
            scope_in_token: true,
            refresh: Refresh::Rotate,
            revoke_status: 200,
            expires_in: 3600,
        }
    }
}

#[derive(Default)]
pub struct AuthState {
    pub scenario: Mutex<Scenario>,
    pub authorize: Mutex<Vec<Vec<(String, String)>>>,
    pub refreshes: AtomicUsize,
    pub serial: AtomicUsize,
    pub refresh_token: Mutex<String>,
    pub held_at_inference: Mutex<Vec<String>>,
    pub secrets: Mutex<Option<Arc<MemorySecrets>>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn sign(claims: &Value, other_key: bool) -> String {
    let der = std::fs::read(fixture(if other_key {
        "ai/other-rsa.pkcs1.der"
    } else {
        "ai/test-rsa.pkcs1.der"
    }))
    .unwrap();
    let key = ring::signature::RsaKeyPair::from_der(&der).unwrap();
    let head = b64url(br#"{"alg":"RS256","kid":"kalem-test-1","typ":"JWT"}"#);
    let body = b64url(serde_json::to_string(claims).unwrap().as_bytes());
    let msg = format!("{head}.{body}");
    let mut sig = vec![0; key.public().modulus_len()];
    key.sign(
        &ring::signature::RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        msg.as_bytes(),
        &mut sig,
    )
    .unwrap();
    format!("{msg}.{}", b64url(&sig))
}

fn q(pairs: &[(String, String)], k: &str) -> String {
    pairs
        .iter()
        .find(|(a, _)| a == k)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

pub fn raw_get(url: &str) -> u16 {
    let c = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    c.get(url).send().map(|r| r.status().as_u16()).unwrap_or(0)
}

impl AuthState {
    pub fn handle(&self, r: &Req) -> Reply {
        let sc = self.scenario.lock().unwrap().clone();
        match (r.method.as_str(), r.path()) {
            ("GET", "/api/accounts/authorize") => {
                let query = r.query();
                self.authorize.lock().unwrap().push(query.clone());
                let redirect = q(&query, "redirect_uri");
                let state = q(&query, "state");
                let enc = crate::core::ai::http::enc;
                let mut cb = vec![
                    ("code", "code-CANARY-1".to_string()),
                    ("state", state.clone()),
                ];
                match sc.callback {
                    Callback::Never => return Reply::text(200, "<html>log in</html>"),
                    Callback::Denied => {
                        cb = vec![
                            ("error", "access_denied".into()),
                            ("error_description", "declined".into()),
                            ("state", state),
                        ];
                    }
                    Callback::NoClientId => cb.push(("scope", sc.scope.clone())),
                    Callback::OtherClientId => {
                        cb.push(("client_id", "app_other_9".into()));
                        cb.push(("scope", sc.scope.clone()));
                    }
                    Callback::Normal | Callback::WrongStateFirst => {
                        cb.push(("client_id", ISSUED.into()));
                        cb.push(("scope", sc.scope.clone()));
                    }
                }
                if sc.callback == Callback::WrongStateFirst {
                    let wrong = format!("{redirect}?code=evil&state=not-yours&client_id={ISSUED}");
                    assert_eq!(raw_get(&wrong), 400, "a wrong state is ignored");
                }
                let query: Vec<String> =
                    cb.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
                Reply::Redirect(format!("{redirect}?{}", query.join("&")))
            }
            ("POST", "/api/accounts/oauth/token") => {
                let f = parse_query(&String::from_utf8_lossy(&r.body));
                match q(&f, "grant_type").as_str() {
                    "authorization_code" => self.exchange(&f, &sc),
                    "refresh_token" => self.refresh(&f, &sc),
                    _ => Reply::json(400, json!({"error": "unsupported_grant_type"})),
                }
            }
            ("GET", "/.well-known/jwks.json") => Reply::Full {
                status: 200,
                headers: vec![("content-type".into(), "application/json".into())],
                body: std::fs::read(fixture("ai/jwks.json")).unwrap(),
            },
            ("POST", "/api/accounts/oauth/revoke") => Reply::text(sc.revoke_status, ""),
            ("POST", "/v1/responses") => {
                if let Some(s) = self.secrets.lock().unwrap().as_ref() {
                    let held = s
                        .get(&format!("chatgpt:{ISSUED}"))
                        .unwrap()
                        .unwrap_or_default();
                    self.held_at_inference.lock().unwrap().push(held);
                }
                Reply::stream(&stream("chatgpt", false))
            }
            ("GET", "/v1/models") => Reply::json(
                200,
                json!({"models": [{"slug": "gpt-5.5", "display_name": "GPT-5.5", "visibility": "list"}]}),
            ),
            _ => Reply::text(404, "not found"),
        }
    }

    fn exchange(&self, f: &[(String, String)], sc: &Scenario) -> Reply {
        let auth = self.authorize.lock().unwrap().last().cloned().unwrap();
        if challenge(&q(f, "code_verifier")) != q(&auth, "code_challenge")
            || q(f, "code") != "code-CANARY-1"
        {
            return Reply::json(400, json!({"error": "invalid_grant"}));
        }
        let mut claims = json!({
            "iss": "https://auth.openai.com",
            "aud": ISSUED,
            "sub": "user-mara-1",
            "email": "mara@example.org",
            "iat": now(),
            "exp": now() + 3600,
            "nonce": q(&auth, "nonce"),
        });
        match sc.id_token {
            IdToken::BadAud => claims["aud"] = json!("app_someone_else"),
            IdToken::BadNonce => claims["nonce"] = json!("another-nonce"),
            IdToken::BadIss => claims["iss"] = json!("https://auth.example.org"),
            IdToken::Expired => claims["exp"] = json!(now() - 60),
            _ => {}
        }
        let n = self.serial.fetch_add(1, Ordering::SeqCst) + 1;
        let refresh = format!("rt-CANARY-{n}");
        *self.refresh_token.lock().unwrap() = refresh.clone();
        let mut body = json!({
            "access_token": format!("at-CANARY-{n}"),
            "refresh_token": refresh,
            "id_token": sign(&claims, sc.id_token == IdToken::BadSig),
            "token_type": "Bearer",
            "expires_in": sc.expires_in,
        });
        if sc.scope_in_token {
            body["scope"] = json!(sc.scope);
        }
        Reply::json(200, body)
    }

    fn refresh(&self, f: &[(String, String)], sc: &Scenario) -> Reply {
        self.refreshes.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(150));
        match &sc.refresh {
            Refresh::Unavailable => {
                return Reply::json(503, json!({"error": "temporarily_unavailable"}));
            }
            Refresh::Error(code) => return Reply::json(400, json!({"error": code})),
            Refresh::Rotate => {}
        }
        if q(f, "refresh_token") != *self.refresh_token.lock().unwrap()
            || q(f, "client_id") != ISSUED
        {
            return Reply::json(400, json!({"error": "invalid_grant"}));
        }
        let n = self.serial.fetch_add(1, Ordering::SeqCst) + 1;
        let refresh = format!("rt-CANARY-{n}");
        *self.refresh_token.lock().unwrap() = refresh.clone();
        Reply::json(
            200,
            json!({
                "access_token": format!("at-CANARY-{n}"),
                "refresh_token": refresh,
                "token_type": "Bearer",
                "expires_in": 3600,
                "scope": sc.scope,
            }),
        )
    }
}

pub struct Rig {
    pub ai: Ai,
    pub auth: Arc<AuthState>,
    pub fake: Fake,
    pub secrets: Arc<MemorySecrets>,
    pub browser: Arc<FakeBrowser>,
    pub dir: tempfile::TempDir,
}

pub fn rig_with(sc: Scenario, browser: Arc<FakeBrowser>, timeouts: Timeouts) -> Rig {
    let auth = Arc::new(AuthState::default());
    *auth.scenario.lock().unwrap() = sc;
    let a2 = auth.clone();
    let fake = Fake::start(move |r| a2.handle(r));
    let secrets = Arc::new(MemorySecrets::new("kalem-ai-dev"));
    *auth.secrets.lock().unwrap() = Some(secrets.clone());
    let dir = tempfile::tempdir().unwrap();
    let mut ai = Ai::new(
        dir.path().join("app"),
        Arc::new(StdFs),
        secrets.clone(),
        Net::new(Endpoints::at(&fake.url), timeouts, false),
        browser.clone(),
    );
    ai.chatgpt_available = true;
    Rig {
        ai,
        auth,
        fake,
        secrets,
        browser,
        dir,
    }
}

pub fn rig(sc: Scenario) -> Rig {
    rig_with(sc, FakeBrowser::following(), test_timeouts())
}

fn ok_status(r: AiSigninResult) -> AiProviderStatus {
    match r {
        AiSigninResult::Ok { status } => status,
        other => panic!("{other:?}"),
    }
}

fn failure(r: AiSigninResult) -> AiFailure {
    match r {
        AiSigninResult::Failed { failure, .. } => failure,
        other => panic!("{other:?}"),
    }
}

fn nothing_saved(r: &Rig) {
    assert!(r.secrets.all().is_empty(), "{:?}", r.secrets.all());
    let f = r.ai.settings().unwrap();
    assert!(f.chatgpt.as_ref().is_none_or(|c| c.sub.is_none()));
    assert!(lock(&r.ai.access).is_none());
}

fn token_form(r: &Rig) -> Vec<(String, String)> {
    r.fake
        .requests()
        .into_iter()
        .filter(|q| q.path() == "/api/accounts/oauth/token")
        .map(|q| q.form())
        .next()
        .unwrap()
}

#[test]
fn first_signin() {
    let r = rig(Scenario::default());
    let host = r.ai.settings().unwrap().host_id;
    let st = ok_status(r.ai.signin(AiProviderId::Chatgpt, 7).unwrap());
    assert!(st.connected && st.available);
    assert_eq!(st.account.as_deref(), Some("mara@example.org"));
    assert_eq!(st.plan_usage, Some(true));

    let auth = r.auth.authorize.lock().unwrap()[0].clone();
    let keys: Vec<&str> = auth.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "response_type",
            "client_id",
            "agent_name_hint",
            "ext_agent_host_id",
            "redirect_uri",
            "scope",
            "resource",
            "state",
            "nonce",
            "code_challenge",
            "code_challenge_method"
        ]
    );
    assert_eq!(q(&auth, "response_type"), "code");
    assert_eq!(q(&auth, "client_id"), "dynamic_agent_client");
    assert_eq!(q(&auth, "agent_name_hint"), "Kalem");
    assert_eq!(q(&auth, "ext_agent_host_id"), host);
    assert!(host.len() == 32 && host.bytes().all(|b| b.is_ascii_hexdigit()));
    let redirect = q(&auth, "redirect_uri");
    let port = redirect
        .strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.strip_suffix("/auth/callback"))
        .unwrap_or_else(|| panic!("{redirect}"));
    assert!(port.parse::<u16>().unwrap() > 0);
    assert_eq!(q(&auth, "scope"), SCOPE);
    assert_eq!(
        SCOPE,
        "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
    );
    assert_eq!(q(&auth, "resource"), "https://api.openai.com/v1");
    assert!(q(&auth, "state").len() >= 32 && q(&auth, "nonce").len() >= 32);
    assert_ne!(q(&auth, "state"), q(&auth, "nonce"));
    assert_eq!(q(&auth, "code_challenge_method"), "S256");

    let form = token_form(&r);
    let fkeys: Vec<&str> = form.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        fkeys,
        [
            "grant_type",
            "client_id",
            "code",
            "code_verifier",
            "redirect_uri",
            "resource"
        ]
    );
    assert_eq!(q(&form, "grant_type"), "authorization_code");
    assert_eq!(q(&form, "client_id"), ISSUED);
    assert_eq!(q(&form, "code"), "code-CANARY-1");
    assert_eq!(
        challenge(&q(&form, "code_verifier")),
        q(&auth, "code_challenge")
    );
    assert_eq!(q(&form, "code_verifier").len(), 86);
    assert_eq!(q(&form, "redirect_uri"), redirect);
    assert_eq!(q(&form, "resource"), "https://api.openai.com/v1");

    assert_eq!(
        r.secrets.all(),
        [(format!("chatgpt:{ISSUED}"), "rt-CANARY-1".to_string())]
    );
    let saved = r.ai.settings().unwrap().chatgpt.unwrap();
    assert_eq!(saved.client_id, ISSUED);
    assert_eq!(saved.sub.as_deref(), Some("user-mara-1"));
    assert_eq!(lock(&r.ai.access).as_ref().unwrap().0, "at-CANARY-1");
    let text = std::fs::read_to_string(crate::core::ai::settings::path(&r.ai.dir)).unwrap();
    assert!(!text.contains("rt-CANARY-1") && !text.contains("at-CANARY-1"));
    assert_eq!(r.browser.urls().len(), 1);

    let t =
        r.ai.test(&AiModelRef {
            provider: AiProviderId::Chatgpt,
            model: "gpt-5.5".into(),
        })
        .unwrap();
    assert!(matches!(t, AiTestResult::Ok { .. }), "{t:?}");
    let inf = r
        .fake
        .requests()
        .into_iter()
        .find(|q| q.path() == "/v1/responses")
        .unwrap();
    assert_eq!(inf.header("authorization"), Some("Bearer at-CANARY-1"));
}

#[test]
fn id_token_checks() {
    for v in [
        IdToken::BadSig,
        IdToken::BadAud,
        IdToken::BadNonce,
        IdToken::BadIss,
        IdToken::Expired,
    ] {
        let r = rig(Scenario {
            id_token: v,
            ..Default::default()
        });
        let f = failure(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
        assert_eq!(f, AiFailure::BadResponse, "{v:?}");
        nothing_saved(&r);
    }
}

#[test]
fn plan_usage_and_enable() {
    let r = rig(Scenario {
        scope: NO_PLAN_SCOPE.into(),
        ..Default::default()
    });
    let st = ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
    assert!(st.connected);
    assert_eq!(st.plan_usage, Some(false));
    let model = AiModelRef {
        provider: AiProviderId::Chatgpt,
        model: "gpt-5.5".into(),
    };
    let t = r.ai.test(&model).unwrap();
    assert!(
        matches!(
            t,
            AiTestResult::Failed {
                failure: AiFailure::PlanUsageDisabled,
                ..
            }
        ),
        "{t:?}"
    );
    assert!(
        r.fake
            .requests()
            .iter()
            .all(|q| q.path() != "/v1/responses")
    );

    r.auth.scenario.lock().unwrap().scope = PLAN_SCOPE_GRANTED.into();
    let st = ok_status(r.ai.signin(AiProviderId::Chatgpt, 2).unwrap());
    assert_eq!(st.plan_usage, Some(true));
    let second = r.auth.authorize.lock().unwrap()[1].clone();
    assert_eq!(q(&second, "prompt"), "consent");
    assert_eq!(q(&second, "client_id"), ISSUED);
    assert!(second.iter().all(|(k, _)| k != "agent_name_hint"));
    assert!(matches!(
        r.ai.test(&model).unwrap(),
        AiTestResult::Ok { .. }
    ));
}

#[test]
fn scope_from_callback() {
    for (scope, plan) in [(PLAN_SCOPE_GRANTED, true), (NO_PLAN_SCOPE, false)] {
        let r = rig(Scenario {
            scope: scope.into(),
            scope_in_token: false,
            ..Default::default()
        });
        let st = ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
        assert_eq!(st.plan_usage, Some(plan));
    }
}

#[test]
fn reauthorize_with_issued_client() {
    let r = rig(Scenario::default());
    ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
    let host = r.ai.settings().unwrap().host_id;
    r.ai.signout(AiProviderId::Chatgpt).unwrap();
    assert_eq!(r.ai.settings().unwrap().chatgpt.unwrap().client_id, ISSUED);
    ok_status(r.ai.signin(AiProviderId::Chatgpt, 2).unwrap());
    let second = r.auth.authorize.lock().unwrap()[1].clone();
    assert_eq!(q(&second, "client_id"), ISSUED);
    assert!(
        second
            .iter()
            .all(|(k, _)| k != "agent_name_hint" && k != "prompt")
    );
    assert_eq!(q(&second, "ext_agent_host_id"), host);
    assert_eq!(r.ai.settings().unwrap().host_id, host);
}

#[test]
fn callback_cases() {
    let r = rig(Scenario {
        callback: Callback::WrongStateFirst,
        ..Default::default()
    });
    ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());

    let r = rig(Scenario {
        callback: Callback::Denied,
        ..Default::default()
    });
    assert_eq!(
        failure(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap()),
        AiFailure::Denied
    );
    assert!(
        r.fake
            .requests()
            .iter()
            .all(|q| q.path() != "/api/accounts/oauth/token")
    );
    nothing_saved(&r);

    let r = rig(Scenario {
        callback: Callback::NoClientId,
        ..Default::default()
    });
    assert_eq!(
        failure(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap()),
        AiFailure::BadResponse
    );
    nothing_saved(&r);

    let r = rig(Scenario::default());
    ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
    r.auth.scenario.lock().unwrap().callback = Callback::OtherClientId;
    assert_eq!(
        failure(r.ai.signin(AiProviderId::Chatgpt, 2).unwrap()),
        AiFailure::BadResponse
    );
    assert_eq!(r.ai.settings().unwrap().chatgpt.unwrap().client_id, ISSUED);
}

#[test]
fn timeout_and_cancel() {
    let r = rig_with(
        Scenario {
            callback: Callback::Never,
            ..Default::default()
        },
        FakeBrowser::following(),
        Timeouts {
            signin: Duration::from_millis(600),
            ..test_timeouts()
        },
    );
    assert_eq!(
        failure(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap()),
        AiFailure::Timeout
    );

    let r = Arc::new(rig(Scenario {
        callback: Callback::Never,
        ..Default::default()
    }));
    let r2 = r.clone();
    let start = Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        r2.ai.signins.cancel(9);
        r2.ai.signins.cancel(12345);
    });
    assert_eq!(
        failure(r.ai.signin(AiProviderId::Chatgpt, 9).unwrap()),
        AiFailure::Cancelled
    );
    assert!(start.elapsed() < Duration::from_secs(3));
    nothing_saved(&r);
}

#[test]
fn other_paths_404() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let browser = FakeBrowser::new(move |url| {
        let query = url.split_once('?').unwrap().1.to_string();
        let redirect = q(&parse_query(&query), "redirect_uri");
        let base = redirect.trim_end_matches("/auth/callback").to_string();
        let addr = base.trim_start_matches("http://").to_string();
        assert!(std::net::TcpStream::connect(&addr).is_ok());
        let s2 = s2.clone();
        std::thread::spawn(move || {
            s2.lock().unwrap().push(raw_get(&format!("{base}/other")));
            s2.lock()
                .unwrap()
                .push(raw_get(&format!("{base}/auth/callbackx")));
            let c = reqwest::blocking::Client::builder()
                .no_proxy()
                .build()
                .unwrap();
            let page = c.get(url).send().unwrap().text().unwrap();
            assert!(page.contains("You can close this tab and return to Kalem."));
            assert!(page.contains("Kamu bisa menutup tab ini"));
        });
    });
    let r = rig_with(Scenario::default(), browser, test_timeouts());
    ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
    assert_eq!(*seen.lock().unwrap(), [404, 404]);
}

fn signed_in(sc: Scenario) -> Rig {
    let r = rig(sc);
    ok_status(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
    r
}

fn expire_soon(r: &Rig) {
    let mut a = lock(&r.ai.access);
    a.as_mut().unwrap().1 = Instant::now() + Duration::from_secs(60);
}

#[test]
fn refresh_before_use() {
    let r = signed_in(Scenario::default());
    let model = AiModelRef {
        provider: AiProviderId::Chatgpt,
        model: "gpt-5.5".into(),
    };
    r.ai.test(&model).unwrap();
    assert_eq!(r.auth.refreshes.load(Ordering::SeqCst), 0);
    expire_soon(&r);
    assert!(matches!(
        r.ai.test(&model).unwrap(),
        AiTestResult::Ok { .. }
    ));
    assert_eq!(r.auth.refreshes.load(Ordering::SeqCst), 1);
    let form = r
        .fake
        .requests()
        .into_iter()
        .filter(|q| q.path() == "/api/accounts/oauth/token")
        .map(|q| q.form())
        .nth(1)
        .unwrap();
    let keys: Vec<&str> = form.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["grant_type", "client_id", "refresh_token"]);
    assert_eq!(q(&form, "refresh_token"), "rt-CANARY-1");
    let last = r
        .fake
        .requests()
        .into_iter()
        .rfind(|q| q.path() == "/v1/responses")
        .unwrap();
    assert_eq!(last.header("authorization"), Some("Bearer at-CANARY-2"));
    assert_eq!(
        r.auth.held_at_inference.lock().unwrap().last().unwrap(),
        "rt-CANARY-2"
    );
    assert_eq!(
        r.secrets
            .get(&format!("chatgpt:{ISSUED}"))
            .unwrap()
            .unwrap(),
        "rt-CANARY-2"
    );
}

#[test]
fn concurrent_refresh_once() {
    let r = Arc::new(signed_in(Scenario::default()));
    expire_soon(&r);
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let r = r.clone();
            std::thread::spawn(move || r.ai.chatgpt_token(true).unwrap())
        })
        .collect();
    let tokens: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(tokens[0], tokens[1]);
    assert_eq!(r.auth.refreshes.load(Ordering::SeqCst), 1);
}

#[test]
fn refresh_errors() {
    for code in REFRESH_DEAD {
        let r = signed_in(Scenario::default());
        let host = r.ai.settings().unwrap().host_id;
        r.auth.scenario.lock().unwrap().refresh = Refresh::Error(code.to_string());
        expire_soon(&r);
        let f = r.ai.chatgpt_token(true).unwrap_err();
        assert_eq!(f.failure, AiFailure::SigninExpired, "{code}");
        assert!(r.secrets.all().is_empty(), "{code}");
        assert!(lock(&r.ai.access).is_none());
        let file = r.ai.settings().unwrap();
        let saved = file.chatgpt.unwrap();
        assert_eq!(saved.client_id, ISSUED);
        assert!(saved.sub.is_none());
        assert_eq!(file.host_id, host);
        assert!(!r.ai.status(AiProviderId::Chatgpt).unwrap().connected);
    }
    let r = signed_in(Scenario::default());
    r.auth.scenario.lock().unwrap().refresh = Refresh::Unavailable;
    expire_soon(&r);
    assert_eq!(
        r.ai.chatgpt_token(true).unwrap_err().failure,
        AiFailure::Unavailable
    );
    assert_eq!(r.secrets.all().len(), 1);
    assert!(r.ai.status(AiProviderId::Chatgpt).unwrap().connected);
}

#[test]
fn signout_revokes() {
    for (status, revoked) in [(200, true), (500, false)] {
        let r = signed_in(Scenario {
            revoke_status: status,
            ..Default::default()
        });
        let out = r.ai.signout(AiProviderId::Chatgpt).unwrap();
        assert_eq!(out.revoked, Some(revoked));
        assert!(!out.status.connected);
        let rv = r
            .fake
            .requests()
            .into_iter()
            .find(|q| q.path() == "/api/accounts/oauth/revoke")
            .unwrap();
        let form = rv.form();
        let keys: Vec<&str> = form.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["token", "token_type_hint", "client_id"]);
        assert_eq!(q(&form, "token"), "rt-CANARY-1");
        assert_eq!(q(&form, "token_type_hint"), "refresh_token");
        assert_eq!(q(&form, "client_id"), ISSUED);
        assert!(r.secrets.all().is_empty());
        assert!(lock(&r.ai.access).is_none());
    }
}

#[test]
fn not_available_yet() {
    let mut r = rig(Scenario::default());
    r.ai.chatgpt_available = false;
    assert!(!r.ai.status(AiProviderId::Chatgpt).unwrap().available);
    assert_eq!(
        failure(r.ai.signin(AiProviderId::Chatgpt, 1).unwrap()),
        AiFailure::NotAvailableYet
    );
    let t =
        r.ai.test(&AiModelRef {
            provider: AiProviderId::Chatgpt,
            model: "gpt-5.5".into(),
        })
        .unwrap();
    assert!(matches!(
        t,
        AiTestResult::Failed {
            failure: AiFailure::NotAvailableYet,
            ..
        }
    ));
    assert_eq!(r.fake.count(), 0);
    assert!(r.browser.urls().is_empty());
}

#[test]
fn chatgpt_is_hidden_in_the_shipped_app() {
    let dir = tempfile::tempdir().unwrap();
    let ai = Ai::new(
        dir.path().join("app"),
        Arc::new(StdFs),
        Arc::new(MemorySecrets::new("kalem-ai-dev")),
        Net::new(Endpoints::at("http://127.0.0.1:1"), test_timeouts(), false),
        FakeBrowser::idle(),
    );
    assert!(!ai.status(AiProviderId::Chatgpt).unwrap().available);
}

#[test]
fn signin_other_provider_invalid() {
    let r = rig(Scenario::default());
    let e = r.ai.signin(AiProviderId::Anthropic, 1).unwrap_err();
    assert_eq!(
        crate::core::IpcError::from(e).kind,
        crate::core::error::ErrorKind::Invalid
    );
}
