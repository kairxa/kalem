use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::failures::Fail;
use super::http::{Body, HttpReq};
use super::log::log;
use super::model::{AiFailure, AiProviderId, AiProviderStatus, AiSignedOut};
use super::oauth::{self, Loopback, Verdict, b64url_decode, param};
use super::service::{Ai, lock};
use super::settings::ChatgptSaved;

pub const SCOPE: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
pub const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
pub const RESOURCE: &str = "https://api.openai.com/v1";
pub const FIRST_CLIENT: &str = "dynamic_agent_client";
pub const REFRESH_DEAD: &[&str] = &[
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];
const REFRESH_MARGIN: Duration = Duration::from_secs(5 * 60);

fn refresh_user(client_id: &str) -> String {
    format!("chatgpt:{client_id}")
}

fn fail_io(e: &crate::core::Error) -> Fail {
    Fail::with(AiFailure::Unavailable, super::service::kind_of(e))
}

fn oauth_error(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    match v.get("error") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(e) => super::failures::code_of(e).or_else(|| super::failures::code_of(&v)),
        None => None,
    }
}

fn grants_plan(scope: &str) -> bool {
    scope.split([' ', '+']).any(|s| s == PLAN_SCOPE)
}

impl Ai {
    fn chatgpt_saved(&self) -> Option<ChatgptSaved> {
        self.settings().ok().and_then(|f| f.chatgpt)
    }

    fn auth_post(
        &self,
        path: &str,
        pairs: Vec<(String, String)>,
        cancel: &AtomicBool,
    ) -> Result<(u16, Vec<u8>), Fail> {
        let url = format!("{}{path}", self.net.endpoints.openai_auth);
        let mut s = self.net.start(
            HttpReq::post(url, Body::Form(pairs)),
            self.net.timeouts.total,
        );
        s.head(cancel)?;
        let body = s.body(cancel, 1024 * 1024)?;
        Ok((s.status, body))
    }

    pub(crate) fn chatgpt_signin(&self, cancel: &AtomicBool) -> Result<AiProviderStatus, Fail> {
        if !self.chatgpt_available {
            return Err(Fail::new(AiFailure::NotAvailableYet));
        }
        let file = self.settings().map_err(|e| fail_io(&e))?;
        let saved = file.chatgpt.clone().filter(|c| !c.client_id.is_empty());
        let signed_in = saved.as_ref().is_some_and(|c| c.sub.is_some());
        let enable = signed_in && saved.as_ref().and_then(|c| c.plan_usage) == Some(false);
        let listener = Loopback::bind(false)
            .map_err(|_| Fail::with(AiFailure::Network, "no loopback port"))?;
        let redirect = format!("http://127.0.0.1:{}/auth/callback", listener.port);
        let (state, nonce) = (oauth::random_token(), oauth::random_token());
        let (verifier, challenge) = oauth::pkce();
        let client = saved
            .as_ref()
            .map_or(FIRST_CLIENT, |c| c.client_id.as_str())
            .to_string();
        let mut q: Vec<(&str, &str)> = vec![("response_type", "code"), ("client_id", &client)];
        if saved.is_none() {
            q.push(("agent_name_hint", "Kalem"));
        }
        q.extend([
            ("ext_agent_host_id", file.host_id.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("scope", SCOPE),
            ("resource", RESOURCE),
            ("state", state.as_str()),
            ("nonce", nonce.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ]);
        if enable {
            q.push(("prompt", "consent"));
        }
        let url = format!(
            "{}/api/accounts/authorize?{}",
            self.net.endpoints.openai_auth,
            oauth::query(&q)
        );
        self.browser
            .open(&url)
            .map_err(|_| Fail::with(AiFailure::Unavailable, "no browser"))?;
        let deadline = Instant::now() + self.net.timeouts.signin;
        let params = listener.wait(deadline, cancel, self.net.timeouts.poll, |p| {
            match param(p, "state") == Some(state.as_str()) {
                true => Verdict::Done,
                false => Verdict::Ignore,
            }
        })?;
        if let Some(err) = param(&params, "error") {
            return Err(match err {
                "access_denied" => Fail::new(AiFailure::Denied),
                other => Fail::with(AiFailure::BadResponse, other.to_string()),
            });
        }
        let issued = match (param(&params, "client_id"), &saved) {
            (None, None) => {
                return Err(Fail::with(
                    AiFailure::BadResponse,
                    "registration incomplete",
                ));
            }
            (Some(c), Some(s)) if c != s.client_id => {
                return Err(Fail::with(AiFailure::BadResponse, "another client id"));
            }
            (Some(c), _) => c.to_string(),
            (None, Some(s)) => s.client_id.clone(),
        };
        let code = param(&params, "code")
            .ok_or_else(|| Fail::with(AiFailure::BadResponse, "no code"))?
            .to_string();
        let (status, body) = self.auth_post(
            "/api/accounts/oauth/token",
            vec![
                ("grant_type".into(), "authorization_code".into()),
                ("client_id".into(), issued.clone()),
                ("code".into(), code),
                ("code_verifier".into(), verifier),
                ("redirect_uri".into(), redirect),
                ("resource".into(), RESOURCE.into()),
            ],
            cancel,
        )?;
        if !(200..300).contains(&status) {
            let code = oauth_error(&body).unwrap_or_default();
            log(&format!("chatgpt code exchange answered {status} {code}"));
            return Err(Fail::with(
                AiFailure::AuthFailed,
                format!("HTTP {status} {code}"),
            ));
        }
        let tokens: Value = serde_json::from_slice(&body)
            .map_err(|_| Fail::with(AiFailure::BadResponse, "token answer"))?;
        let get = |k: &str| {
            tokens
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let (access, refresh, id_token) =
            (get("access_token"), get("refresh_token"), get("id_token"));
        if access.is_empty() || refresh.is_empty() || id_token.is_empty() {
            return Err(Fail::with(AiFailure::BadResponse, "tokens missing"));
        }
        let claims = self.verify_id_token(&id_token, &issued, &nonce, cancel)?;
        let sub = claims
            .get("sub")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Fail::with(AiFailure::BadResponse, "no sub"))?
            .to_string();
        let account = claims
            .get("email")
            .and_then(Value::as_str)
            .map_or_else(|| sub.clone(), str::to_string);
        let granted = match tokens.get("scope").and_then(Value::as_str) {
            Some(s) => s.to_string(),
            None => param(&params, "scope").unwrap_or("").to_string(),
        };
        let plan = grants_plan(&granted);
        if let Some(old) = &saved
            && old.client_id != issued
        {
            let _ = self.secrets.delete(&refresh_user(&old.client_id));
        }
        self.secrets
            .set(&refresh_user(&issued), &refresh)
            .map_err(|e| fail_io(&e))?;
        let expires = tokens
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(3600);
        *lock(&self.access) = Some((access, Instant::now() + Duration::from_secs(expires)));
        self.edit_settings(|f| {
            f.chatgpt = Some(ChatgptSaved {
                client_id: issued.clone(),
                sub: Some(sub.clone()),
                account: Some(account.clone()),
                plan_usage: Some(plan),
            });
            Ok(())
        })
        .map_err(|e| fail_io(&e))?;
        self.forget_models(AiProviderId::Chatgpt);
        log(&format!("chatgpt signed in, plan usage {plan}"));
        self.status(AiProviderId::Chatgpt).map_err(|e| fail_io(&e))
    }

    fn verify_id_token(
        &self,
        token: &str,
        client_id: &str,
        nonce: &str,
        cancel: &AtomicBool,
    ) -> Result<Value, Fail> {
        let bad = |why: &str| Fail::with(AiFailure::BadResponse, format!("id token: {why}"));
        let parts: Vec<&str> = token.split('.').collect();
        let [h, p, sig] = parts[..] else {
            return Err(bad("shape"));
        };
        let json = |s: &str| -> Option<Value> { serde_json::from_slice(&b64url_decode(s)?).ok() };
        let header = json(h).ok_or_else(|| bad("header"))?;
        let claims = json(p).ok_or_else(|| bad("claims"))?;
        let sig = b64url_decode(sig).ok_or_else(|| bad("signature"))?;
        if header.get("alg").and_then(Value::as_str) != Some("RS256") {
            return Err(bad("alg"));
        }
        let url = format!("{}/.well-known/jwks.json", self.net.endpoints.openai_auth);
        let mut s = self.net.start(HttpReq::get(url), self.net.timeouts.total);
        s.head(cancel)?;
        let body = s.body(cancel, 1024 * 1024)?;
        if !(200..300).contains(&s.status) {
            return Err(bad("jwks"));
        }
        let jwks: Value = serde_json::from_slice(&body).map_err(|_| bad("jwks"))?;
        let kid = header.get("kid").and_then(Value::as_str);
        let key = jwks["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|k| k.get("kty").and_then(Value::as_str) == Some("RSA"))
            .find(|k| kid.is_none() || k.get("kid").and_then(Value::as_str) == kid)
            .ok_or_else(|| bad("no key"))?;
        let n = key
            .get("n")
            .and_then(Value::as_str)
            .and_then(b64url_decode)
            .ok_or_else(|| bad("key"))?;
        let e = key
            .get("e")
            .and_then(Value::as_str)
            .and_then(b64url_decode)
            .ok_or_else(|| bad("key"))?;
        let message = format!("{h}.{p}");
        ring::signature::RsaPublicKeyComponents { n: &n, e: &e }
            .verify(
                &ring::signature::RSA_PKCS1_2048_8192_SHA256,
                message.as_bytes(),
                &sig,
            )
            .map_err(|_| bad("signature"))?;
        if claims.get("iss").and_then(Value::as_str)
            != Some(self.net.endpoints.openai_issuer.as_str())
        {
            return Err(bad("iss"));
        }
        let aud_ok = match claims.get("aud") {
            Some(Value::String(a)) => a == client_id,
            Some(Value::Array(a)) => a.iter().any(|x| x == client_id),
            _ => false,
        };
        if !aud_ok {
            return Err(bad("aud"));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if claims
            .get("exp")
            .and_then(Value::as_u64)
            .is_none_or(|exp| exp <= now)
        {
            return Err(bad("expired"));
        }
        if claims.get("nonce").and_then(Value::as_str) != Some(nonce) {
            return Err(bad("nonce"));
        }
        Ok(claims)
    }

    fn chatgpt_forget(&self) {
        *lock(&self.access) = None;
        if let Some(saved) = self.chatgpt_saved() {
            let _ = self.secrets.delete(&refresh_user(&saved.client_id));
        }
        let _ = self.edit_settings(|f| {
            if let Some(c) = f.chatgpt.as_mut() {
                c.sub = None;
                c.account = None;
                c.plan_usage = None;
            }
            Ok(())
        });
        self.forget_models(AiProviderId::Chatgpt);
    }

    pub(crate) fn chatgpt_token(&self, inference: bool) -> Result<String, Fail> {
        if !self.chatgpt_available {
            return Err(Fail::new(AiFailure::NotAvailableYet));
        }
        let saved = self
            .chatgpt_saved()
            .filter(|c| c.sub.is_some())
            .ok_or_else(|| Fail::new(AiFailure::NoCredentials))?;
        if inference && saved.plan_usage != Some(true) {
            return Err(Fail::new(AiFailure::PlanUsageDisabled));
        }
        let fresh = |a: &Option<(String, Instant)>| {
            a.as_ref()
                .filter(|(_, exp)| *exp > Instant::now() + REFRESH_MARGIN)
                .map(|(t, _)| t.clone())
        };
        if let Some(t) = fresh(&lock(&self.access)) {
            return Ok(t);
        }
        let _one = lock(&self.refresh_lock);
        if let Some(t) = fresh(&lock(&self.access)) {
            return Ok(t);
        }
        let user = refresh_user(&saved.client_id);
        let refresh = self
            .secrets
            .get(&user)
            .map_err(|e| fail_io(&e))?
            .ok_or_else(|| Fail::new(AiFailure::NoCredentials))?;
        let never = AtomicBool::new(false);
        let (status, body) = self.auth_post(
            "/api/accounts/oauth/token",
            vec![
                ("grant_type".into(), "refresh_token".into()),
                ("client_id".into(), saved.client_id.clone()),
                ("refresh_token".into(), refresh),
            ],
            &never,
        )?;
        if !(200..300).contains(&status) {
            let code = oauth_error(&body).unwrap_or_default();
            log(&format!("chatgpt refresh answered {status} {code}"));
            if REFRESH_DEAD.contains(&code.as_str()) {
                self.chatgpt_forget();
                return Err(Fail::with(AiFailure::SigninExpired, code));
            }
            return Err(match status {
                500..=599 => Fail::with(AiFailure::Unavailable, format!("HTTP {status}")),
                _ => Fail::with(AiFailure::AuthFailed, format!("HTTP {status} {code}")),
            });
        }
        let v: Value = serde_json::from_slice(&body)
            .map_err(|_| Fail::with(AiFailure::BadResponse, "token answer"))?;
        let access = v
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Fail::with(AiFailure::BadResponse, "no access token"))?
            .to_string();
        if let Some(rotated) = v.get("refresh_token").and_then(Value::as_str)
            && !rotated.is_empty()
        {
            self.secrets.set(&user, rotated).map_err(|e| fail_io(&e))?;
        }
        if let Some(scope) = v.get("scope").and_then(Value::as_str) {
            let plan = grants_plan(scope);
            let _ = self.edit_settings(|f| {
                if let Some(c) = f.chatgpt.as_mut() {
                    c.plan_usage = Some(plan);
                }
                Ok(())
            });
            if inference && !plan {
                return Err(Fail::new(AiFailure::PlanUsageDisabled));
            }
        }
        let expires = v.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
        *lock(&self.access) = Some((
            access.clone(),
            Instant::now() + Duration::from_secs(expires),
        ));
        log("chatgpt token refreshed");
        Ok(access)
    }

    pub(crate) fn chatgpt_signout(&self) -> crate::core::Result<AiSignedOut> {
        let saved = self.chatgpt_saved();
        let mut revoked = false;
        if let Some(saved) = &saved
            && let Ok(Some(refresh)) = self.secrets.get(&refresh_user(&saved.client_id))
        {
            let never = AtomicBool::new(false);
            let answer = self.auth_post(
                "/api/accounts/oauth/revoke",
                vec![
                    ("token".into(), refresh),
                    ("token_type_hint".into(), "refresh_token".into()),
                    ("client_id".into(), saved.client_id.clone()),
                ],
                &never,
            );
            revoked = matches!(&answer, Ok((200, body))
                if matches!(String::from_utf8_lossy(body).trim(), "" | "{}"));
            log(&format!("chatgpt revoke confirmed: {revoked}"));
        }
        self.chatgpt_forget();
        Ok(AiSignedOut {
            status: self.status(AiProviderId::Chatgpt)?,
            revoked: Some(revoked),
        })
    }
}
