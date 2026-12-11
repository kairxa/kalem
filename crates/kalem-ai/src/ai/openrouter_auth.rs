use std::sync::atomic::AtomicBool;
use std::time::Instant;

use serde_json::{Value, json};

use super::failures::{self, Fail};
use super::http::{Body, HttpReq};
use super::model::{AiFailure, AiProviderId, AiProviderStatus};
use super::oauth::{self, Loopback, Verdict, param};
use super::service::Ai;

impl Ai {
    pub(crate) fn openrouter_signin(&self, cancel: &AtomicBool) -> Result<AiProviderStatus, Fail> {
        let listener =
            Loopback::bind(true).map_err(|_| Fail::with(AiFailure::Network, "no loopback port"))?;
        let callback = format!("http://localhost:{}/auth/callback", listener.port);
        let state = oauth::random_token();
        let (verifier, challenge) = oauth::pkce();
        let url = format!(
            "{}/auth?{}",
            self.net.endpoints.openrouter,
            oauth::query(&[
                ("callback_url", callback.as_str()),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
                ("state", state.as_str()),
            ])
        );
        self.browser
            .open(&url)
            .map_err(|_| Fail::with(AiFailure::Unavailable, "no browser"))?;
        let deadline = Instant::now() + self.net.timeouts.signin;
        let params = listener.wait(deadline, cancel, self.net.timeouts.poll, |p| {
            match param(p, "state") {
                Some(s) if s != state => Verdict::Ignore,
                _ => Verdict::Done,
            }
        })?;
        let Some(code) = param(&params, "code").filter(|c| !c.is_empty()) else {
            return Err(Fail::new(AiFailure::Denied));
        };
        let body = json!({
            "code": code,
            "code_verifier": verifier,
            "code_challenge_method": "S256",
        });
        let req = HttpReq::post(
            format!("{}/api/v1/auth/keys", self.net.endpoints.openrouter),
            Body::Json(body),
        );
        let mut s = self.net.start(req, self.net.timeouts.total);
        s.head(cancel)?;
        let answer = s.body(cancel, 64 * 1024)?;
        if !(200..300).contains(&s.status) {
            let mut f = failures::from_http(AiProviderId::Openrouter, s.status, &answer);
            if s.status == 403 {
                f.failure = AiFailure::AuthFailed;
            }
            return Err(f);
        }
        let key = serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|v| v.get("key").and_then(Value::as_str).map(str::to_string))
            .ok_or_else(|| Fail::with(AiFailure::BadResponse, "no key"))?;
        self.key_set(AiProviderId::Openrouter, &key)
            .map_err(|_| Fail::with(AiFailure::BadResponse, "unusable key"))
    }
}
