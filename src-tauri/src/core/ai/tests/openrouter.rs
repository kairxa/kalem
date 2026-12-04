use std::sync::{Arc, Mutex};

use serde_json::json;

use super::fake::{Fake, Reply};
use super::{FakeBrowser, test_ai};
use crate::core::ai::http::parse_query;
use crate::core::ai::model::{AiFailure, AiProviderId, AiSigninResult};
use crate::core::ai::oauth::challenge;
use crate::core::ai::secrets::SecretStore;

fn q(pairs: &[(String, String)], k: &str) -> String {
    pairs
        .iter()
        .find(|(a, _)| a == k)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

fn browser(extra: &'static str, auth: Arc<Mutex<Vec<(String, String)>>>) -> Arc<FakeBrowser> {
    FakeBrowser::new(move |url| {
        let query = parse_query(url.split_once('?').unwrap().1);
        *auth.lock().unwrap() = query.clone();
        let cb = format!(
            "{}?{extra}state={}",
            q(&query, "callback_url"),
            crate::core::ai::http::enc(&q(&query, "state"))
        );
        std::thread::spawn(move || {
            let c = reqwest::blocking::Client::builder()
                .no_proxy()
                .build()
                .unwrap();
            let _ = c.get(cb).send();
        });
    })
}

#[test]
fn signin_saves_the_key() {
    let fake = Fake::start(|r| {
        if r.path() == "/api/v1/auth/keys" {
            Reply::json(200, json!({"key": "sk-or-v1-CANARY-0077", "user_id": "u1"}))
        } else {
            Reply::text(404, "")
        }
    });
    let auth = Arc::new(Mutex::new(Vec::new()));
    let t = test_ai(fake.net(), browser("code=or-code-1&", auth.clone()));
    let out = t.ai.signin(AiProviderId::Openrouter, 3).unwrap();
    let AiSigninResult::Ok { status } = out else {
        panic!("{out:?}");
    };
    assert!(status.connected && status.cloud);

    let a = auth.lock().unwrap().clone();
    let keys: Vec<&str> = a.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "callback_url",
            "code_challenge",
            "code_challenge_method",
            "state"
        ]
    );
    let cb = q(&a, "callback_url");
    let port = cb
        .strip_prefix("http://localhost:")
        .and_then(|r| r.strip_suffix("/auth/callback"))
        .unwrap_or_else(|| panic!("{cb}"));
    assert!(port.parse::<u16>().is_ok());
    assert_eq!(q(&a, "code_challenge_method"), "S256");

    let ex = fake
        .requests()
        .into_iter()
        .find(|r| r.path() == "/api/v1/auth/keys")
        .unwrap();
    assert_eq!(ex.method, "POST");
    let body = ex.json();
    let mut bkeys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
    bkeys.sort();
    assert_eq!(bkeys, ["code", "code_challenge_method", "code_verifier"]);
    assert_eq!(body["code"], "or-code-1");
    assert_eq!(body["code_challenge_method"], "S256");
    assert_eq!(
        challenge(body["code_verifier"].as_str().unwrap()),
        q(&a, "code_challenge")
    );
    assert_eq!(
        t.secrets.get("openrouter").unwrap().as_deref(),
        Some("sk-or-v1-CANARY-0077")
    );
    let out = t.ai.signout(AiProviderId::Openrouter).unwrap();
    assert!(!out.status.connected && out.revoked.is_none());
    assert!(t.secrets.all().is_empty());
}

#[test]
fn refused_and_declined() {
    let fake =
        Fake::start(|_| Reply::json(403, json!({"error": {"code": 403, "message": "Forbidden"}})));
    let auth = Arc::new(Mutex::new(Vec::new()));
    let t = test_ai(fake.net(), browser("code=or-code-1&", auth.clone()));
    let out = t.ai.signin(AiProviderId::Openrouter, 1).unwrap();
    assert!(
        matches!(
            out,
            AiSigninResult::Failed {
                failure: AiFailure::AuthFailed,
                ..
            }
        ),
        "{out:?}"
    );
    assert!(t.secrets.all().is_empty());

    let fake = Fake::start(|_| Reply::json(200, json!({"key": "x"})));
    let t = test_ai(fake.net(), browser("error=access_denied&", auth));
    let out = t.ai.signin(AiProviderId::Openrouter, 1).unwrap();
    assert!(
        matches!(
            out,
            AiSigninResult::Failed {
                failure: AiFailure::Denied,
                ..
            }
        ),
        "{out:?}"
    );
    assert_eq!(fake.count(), 0);
}
