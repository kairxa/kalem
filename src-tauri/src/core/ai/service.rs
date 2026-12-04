use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use super::book::Book;
use super::endpoint;
use super::engine::{CredFn, Engine, HttpEngine, Memo, OLLAMA_MAX_CTX, Request};
use super::failures::Fail;
use super::http::Net;
use super::log::log;
use super::memory;
use super::model::*;
use super::models;
use super::oauth::Browser;
use super::reasoning::{Facts, Think};
use super::secrets::SecretStore;
use super::settings::{self, AiFile};
use crate::core::fs::ProjectFs;
use crate::core::{Error, Result};

pub const CHATGPT_AVAILABLE: bool = false;

pub fn pid(p: AiProviderId) -> &'static str {
    match p {
        AiProviderId::Anthropic => "anthropic",
        AiProviderId::Openai => "openai",
        AiProviderId::Gemini => "gemini",
        AiProviderId::Openrouter => "openrouter",
        AiProviderId::Chatgpt => "chatgpt",
        AiProviderId::Ollama => "ollama",
        AiProviderId::Custom => "custom",
    }
}

pub const ALL_PROVIDERS: [AiProviderId; 7] = [
    AiProviderId::Anthropic,
    AiProviderId::Openai,
    AiProviderId::Gemini,
    AiProviderId::Openrouter,
    AiProviderId::Chatgpt,
    AiProviderId::Ollama,
    AiProviderId::Custom,
];

pub fn key_user(p: AiProviderId, file: &AiFile) -> Option<String> {
    match p {
        AiProviderId::Custom => file.endpoint().map(|e| endpoint::key_user(&e.id)),
        _ => Some(pid(p).to_string()),
    }
}

pub const CONTEXT_RANGE: std::ops::RangeInclusive<u32> = 1_024..=10_000_000;

fn revoke_everywhere(f: &mut AiFile, p: AiProviderId) {
    for list in f.consents.values_mut() {
        list.retain(|x| *x != p);
    }
    f.consents.retain(|_, l| !l.is_empty());
    for m in f.consent_sends.values_mut() {
        m.remove(&p);
    }
    f.consent_sends.retain(|_, m| !m.is_empty());
}

pub fn takes_key(p: AiProviderId) -> bool {
    !matches!(p, AiProviderId::Chatgpt | AiProviderId::Ollama)
}

#[derive(Default)]
pub struct Jobs {
    running: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    early: Mutex<HashMap<u32, Instant>>,
}

pub const EARLY_CANCEL: std::time::Duration = std::time::Duration::from_secs(60);

impl Jobs {
    pub fn start(&self, job: u32) -> Arc<AtomicBool> {
        let early = lock(&self.early)
            .remove(&job)
            .is_some_and(|at| at.elapsed() < EARLY_CANCEL);
        let flag = Arc::new(AtomicBool::new(early));
        lock(&self.running).insert(job, flag.clone());
        flag
    }
    pub fn cancel(&self, job: u32) {
        if let Some(f) = lock(&self.running).get(&job) {
            f.store(true, Ordering::SeqCst);
            return;
        }
        let mut early = lock(&self.early);
        early.retain(|_, at| at.elapsed() < EARLY_CANCEL);
        early.insert(job, Instant::now());
    }
    pub fn end(&self, job: u32) {
        lock(&self.running).remove(&job);
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub struct Ai {
    pub dir: PathBuf,
    pub fs: Arc<dyn ProjectFs>,
    pub secrets: Arc<dyn SecretStore>,
    pub net: Net,
    pub browser: Arc<dyn Browser>,
    pub chatgpt_available: bool,
    settings_lock: Mutex<()>,
    models: Mutex<HashMap<AiProviderId, Vec<AiModel>>>,
    facts: Mutex<HashMap<(AiProviderId, String), Facts>>,
    facts_tried: Mutex<std::collections::HashSet<AiProviderId>>,
    pub(crate) memo: Memo,
    pub(crate) access: Mutex<Option<(String, Instant)>>,
    pub(crate) refresh_lock: Mutex<()>,
    pub signins: Jobs,
    pub builds: Jobs,
    building: AtomicBool,
    pub tasks: Jobs,
    pub(crate) tasks_running: Mutex<std::collections::HashSet<PathBuf>>,
}

impl Ai {
    pub fn new(
        dir: PathBuf,
        fs: Arc<dyn ProjectFs>,
        secrets: Arc<dyn SecretStore>,
        net: Net,
        browser: Arc<dyn Browser>,
    ) -> Ai {
        Ai {
            dir,
            fs,
            secrets,
            net,
            browser,
            chatgpt_available: CHATGPT_AVAILABLE,
            settings_lock: Mutex::new(()),
            models: Mutex::new(HashMap::new()),
            facts: Mutex::new(HashMap::new()),
            facts_tried: Mutex::new(std::collections::HashSet::new()),
            memo: Mutex::new(HashMap::new()),
            access: Mutex::new(None),
            refresh_lock: Mutex::new(()),
            signins: Jobs::default(),
            builds: Jobs::default(),
            building: AtomicBool::new(false),
            tasks: Jobs::default(),
            tasks_running: Mutex::new(std::collections::HashSet::new()),
        }
    }

    pub fn settings(&self) -> Result<AiFile> {
        let _g = lock(&self.settings_lock);
        settings::load(&*self.fs, &self.dir)
    }

    pub fn edit_settings<T>(&self, f: impl FnOnce(&mut AiFile) -> Result<T>) -> Result<T> {
        let _g = lock(&self.settings_lock);
        let mut file = settings::load(&*self.fs, &self.dir)?;
        let out = f(&mut file)?;
        settings::save(&*self.fs, &self.dir, &file)?;
        Ok(out)
    }

    pub(crate) fn forget_models(&self, p: AiProviderId) {
        lock(&self.models).remove(&p);
        lock(&self.facts).retain(|(q, _), _| *q != p);
        lock(&self.facts_tried).remove(&p);
        lock(&self.memo).retain(|(q, _), _| *q != p);
    }

    fn has_key(&self, p: AiProviderId, file: &AiFile) -> bool {
        let Some(user) = key_user(p, file) else {
            return false;
        };
        match self.secrets.get(&user) {
            Ok(k) => k.is_some(),
            Err(e) => {
                log(&format!(
                    "keychain read failed for {}: {}",
                    pid(p),
                    kind_of(&e)
                ));
                false
            }
        }
    }

    pub fn status_of(&self, p: AiProviderId, file: &AiFile) -> AiProviderStatus {
        let cloud = settings::is_cloud(p, file);
        let base = AiProviderStatus {
            id: p,
            cloud,
            connected: false,
            account: None,
            plan_usage: None,
            available: true,
            endpoint: None,
            name: None,
            format: None,
            key_saved: None,
            request_url: None,
        };
        match p {
            AiProviderId::Custom => match file.endpoint() {
                None => base,
                Some(e) => {
                    let format = endpoint::format_of(&e.format);
                    AiProviderStatus {
                        connected: true,
                        available: format.is_some(),
                        endpoint: Some(e.base_url.clone()),
                        name: Some(e.name.clone()),
                        format,
                        key_saved: Some(self.has_key(p, file)),
                        request_url: format
                            .map(|f| endpoint::request_url(f, &endpoint::api_base(f, &e.base_url))),
                        ..base
                    }
                }
            },
            AiProviderId::Ollama => AiProviderStatus {
                connected: true,
                endpoint: Some(file.ollama_endpoint.clone()),
                ..base
            },
            AiProviderId::Chatgpt => {
                let saved = file.chatgpt.as_ref().filter(|c| c.sub.is_some());
                AiProviderStatus {
                    connected: saved.is_some(),
                    account: saved.and_then(|c| c.account.clone()),
                    plan_usage: saved.and_then(|c| c.plan_usage),
                    available: self.chatgpt_available,
                    ..base
                }
            }
            _ => AiProviderStatus {
                connected: self.has_key(p, file),
                ..base
            },
        }
    }

    pub fn status(&self, p: AiProviderId) -> Result<AiProviderStatus> {
        let file = self.settings()?;
        Ok(self.status_of(p, &file))
    }

    pub fn overview(&self) -> Result<AiOverview> {
        let file = self.settings()?;
        Ok(AiOverview {
            providers: ALL_PROVIDERS
                .iter()
                .map(|p| self.status_of(*p, &file))
                .collect(),
            model: file.model.clone(),
            keep_fresh: file.keep_fresh,
            custom: file.custom.clone(),
            openrouter: file.openrouter.clone().unwrap_or_default(),
        })
    }

    pub fn settings_set(&self, patch: &AiSettingsPatch) -> Result<AiOverview> {
        let endpoint = patch
            .ollama_endpoint
            .as_deref()
            .map(settings::parse_endpoint)
            .transpose()?;
        if let Some(c) = &patch.add_custom
            && c.id.trim().is_empty()
        {
            return Err(Error::Invalid("the custom model id is blank".into()));
        }
        if let Some(c) = &patch.add_custom
            && c.context.is_some_and(|n| !CONTEXT_RANGE.contains(&n))
        {
            return Err(Error::Invalid(
                "a custom model's context is 1,024–10,000,000 tokens".into(),
            ));
        }
        let remove = patch.remove_endpoint == Some(true);
        if remove && patch.set_endpoint.is_some() {
            return Err(Error::Invalid(
                "set_endpoint and remove_endpoint can't go together".into(),
            ));
        }
        let set = match &patch.set_endpoint {
            Some(e) => Some((
                endpoint::parse_name(&e.name)?,
                endpoint::parse_base_url(&e.base_url)?,
                endpoint::format_name(e.format).to_string(),
            )),
            None => None,
        };
        let mut old_key: Option<String> = None;
        let mut endpoint_changed = false;
        self.edit_settings(|f| {
            if let Some((name, url, format)) = &set {
                match f.endpoints.first() {
                    Some(e) => {
                        let other_server = endpoint::origin(&e.base_url) != endpoint::origin(url);
                        let moved = e.base_url != *url || e.format != *format;
                        let old_id = e.id.clone();
                        if moved {
                            revoke_everywhere(f, AiProviderId::Custom);
                            endpoint_changed = true;
                        }
                        let e = &mut f.endpoints[0];
                        if other_server {
                            old_key = Some(endpoint::key_user(&old_id));
                            e.id = settings::random_hex(4);
                        }
                        e.name = name.clone();
                        e.base_url = url.clone();
                        e.format = format.clone();
                    }
                    None => {
                        revoke_everywhere(f, AiProviderId::Custom);
                        f.endpoints.push(settings::EndpointSaved {
                            id: settings::random_hex(4),
                            name: name.clone(),
                            base_url: url.clone(),
                            format: format.clone(),
                            extra: Default::default(),
                        });
                        endpoint_changed = true;
                    }
                }
            }
            if remove {
                if let Some(e) = f.endpoints.first() {
                    old_key = Some(endpoint::key_user(&e.id));
                    f.endpoints.remove(0);
                }
                if f.model
                    .as_ref()
                    .is_some_and(|m| m.provider == AiProviderId::Custom)
                {
                    f.model = None;
                }
                f.custom.retain(|c| c.provider != AiProviderId::Custom);
                revoke_everywhere(f, AiProviderId::Custom);
                endpoint_changed = true;
            }
            if let Some(user) = &old_key {
                self.secrets.delete(user)?;
            }
            if let Some(m) = &patch.model {
                f.model = Some(m.clone());
            }
            if let Some(e) = &endpoint {
                if f.ollama_endpoint != *e {
                    revoke_everywhere(f, AiProviderId::Ollama);
                }
                f.ollama_endpoint = e.clone();
            }
            if let Some(k) = patch.keep_fresh {
                f.keep_fresh = k;
            }
            if let Some(c) = &patch.add_custom {
                let c = AiCustomModel {
                    id: c.id.trim().to_string(),
                    ..c.clone()
                };
                f.custom
                    .retain(|x| !(x.provider == c.provider && x.id == c.id));
                f.custom.push(c);
            }
            if let Some(r) = &patch.remove_custom {
                f.custom
                    .retain(|x| !(x.provider == r.provider && x.id == r.model));
            }
            if let Some(r) = &patch.openrouter {
                f.openrouter = Some(r.clone());
            }
            Ok(())
        })?;
        if patch.openrouter.is_some() {
            lock(&self.memo).retain(|(q, _), _| *q != AiProviderId::Openrouter);
        }
        if endpoint.is_some() {
            self.forget_models(AiProviderId::Ollama);
        }
        if endpoint_changed {
            self.forget_models(AiProviderId::Custom);
            log(if remove {
                "custom endpoint removed"
            } else {
                "custom endpoint set"
            });
        }
        self.overview()
    }

    pub fn key_set(&self, p: AiProviderId, key: &str) -> Result<AiProviderStatus> {
        if !takes_key(p) {
            return Err(Error::Invalid(format!("{} takes no key", pid(p))));
        }
        let key = key.trim();
        let max = if p == AiProviderId::Custom {
            endpoint::MAX_KEY
        } else {
            512
        };
        if key.is_empty()
            || key.chars().count() > max
            || key.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(Error::Invalid(format!(
                "a key is one word of at most {max} characters"
            )));
        }
        if p == AiProviderId::Custom {
            let _g = lock(&self.settings_lock);
            let file = settings::load(&*self.fs, &self.dir)?;
            let Some(user) = key_user(p, &file) else {
                return Err(Error::Invalid("save the endpoint before its key".into()));
            };
            self.secrets.set(&user, key)?;
        } else {
            self.secrets.set(pid(p), key)?;
        }
        self.forget_models(p);
        log(&format!("key saved for {}", pid(p)));
        self.status(p)
    }

    pub fn key_clear(&self, p: AiProviderId) -> Result<AiProviderStatus> {
        if takes_key(p) {
            let user = {
                let _g = lock(&self.settings_lock);
                key_user(p, &settings::load(&*self.fs, &self.dir)?)
            };
            if let Some(user) = user {
                self.secrets.delete(&user)?;
            }
            self.forget_models(p);
        }
        self.status(p)
    }

    pub fn signout(&self, p: AiProviderId) -> Result<AiSignedOut> {
        if p == AiProviderId::Chatgpt {
            return self.chatgpt_signout();
        }
        Ok(AiSignedOut {
            status: self.key_clear(p)?,
            revoked: None,
        })
    }

    pub fn signin(&self, p: AiProviderId, job: u32) -> Result<AiSigninResult> {
        let cancel = self.signins.start(job);
        let out = {
            let _job = JobGuard(&self.signins, job);
            match p {
                AiProviderId::Chatgpt => Ok(self.chatgpt_signin(&cancel)),
                AiProviderId::Openrouter => Ok(self.openrouter_signin(&cancel)),
                _ => Err(Error::Invalid(format!("{} has no browser sign-in", pid(p)))),
            }
        };
        let out = out?;
        Ok(match out {
            Ok(status) => AiSigninResult::Ok { status },
            Err(f) => {
                log(&format!("sign-in to {} failed: {:?}", pid(p), f.failure));
                AiSigninResult::Failed {
                    failure: f.failure,
                    detail: f.detail,
                }
            }
        })
    }

    pub(crate) fn secret(
        &self,
        p: AiProviderId,
        inference: bool,
    ) -> std::result::Result<String, Fail> {
        match p {
            AiProviderId::Ollama => Ok(String::new()),
            AiProviderId::Chatgpt => self.chatgpt_token(inference),
            AiProviderId::Custom => {
                let file = self
                    .settings()
                    .map_err(|e| Fail::with(AiFailure::NoCredentials, kind_of(&e)))?;
                self.custom_secret(&file)
            }
            _ => match self.secrets.get(pid(p)) {
                Ok(Some(k)) => Ok(k),
                Ok(None) => Err(Fail::new(AiFailure::NoCredentials)),
                Err(e) => Err(Fail::with(AiFailure::NoCredentials, kind_of(&e))),
            },
        }
    }

    fn custom_secret(&self, file: &AiFile) -> std::result::Result<String, Fail> {
        let Some(e) = file.endpoint() else {
            return Err(Fail::new(AiFailure::NoCredentials));
        };
        if endpoint::format_of(&e.format).is_none() {
            return Err(Fail::new(AiFailure::NotAvailableYet));
        }
        match self.secrets.get(&endpoint::key_user(&e.id)) {
            Ok(k) => Ok(k.unwrap_or_default()),
            Err(e) => Err(Fail::with(AiFailure::NoCredentials, kind_of(&e))),
        }
    }

    pub fn context(&self, model: &AiModelRef, file: &AiFile) -> u32 {
        let listed = lock(&self.models)
            .get(&model.provider)
            .and_then(|l| l.iter().find(|m| m.id == model.model))
            .and_then(|m| m.context);
        let default = if model.provider == AiProviderId::Custom
            && endpoint::spec(file).is_some_and(|s| s.local)
        {
            models::LOCAL_CONTEXT
        } else {
            models::DEFAULT_CONTEXT
        };
        models::context_or(model.provider, &model.model, listed, &file.custom, default)
    }

    pub fn facts(&self, model: &AiModelRef) -> Facts {
        let p = model.provider;
        let lists_facts = matches!(
            p,
            AiProviderId::Openrouter | AiProviderId::Anthropic | AiProviderId::Gemini
        );
        if lists_facts && !lock(&self.models).contains_key(&p) && lock(&self.facts_tried).insert(p)
        {
            let _ = self.models(p, false);
        }
        if p == AiProviderId::Ollama && !lock(&self.facts).contains_key(&(p, model.model.clone())) {
            let f = self.ollama_facts(&model.model);
            lock(&self.facts).insert((p, model.model.clone()), f);
        }
        lock(&self.facts)
            .get(&(p, model.model.clone()))
            .cloned()
            .unwrap_or_else(|| models::catalogue_facts(p, &model.model))
    }

    fn ollama_facts(&self, model: &str) -> Facts {
        let Ok(file) = self.settings() else {
            return Facts::default();
        };
        let req = super::http::HttpReq::post(
            format!("{}/api/show", file.ollama_endpoint),
            super::http::Body::Json(serde_json::json!({ "model": model })),
        );
        match self.fetch_json_from(AiProviderId::Ollama, req, 4 * 1024 * 1024) {
            Ok(v) => Facts {
                caps: models::ollama_caps(&v),
                ..Facts::default()
            },
            Err(f) => {
                log(&format!(
                    "model details of an Ollama model failed: {:?}",
                    f.failure
                ));
                Facts::default()
            }
        }
    }

    pub fn known_facts(&self, model: &AiModelRef) -> Facts {
        lock(&self.facts)
            .get(&(model.provider, model.model.clone()))
            .cloned()
            .unwrap_or_else(|| models::catalogue_facts(model.provider, &model.model))
    }

    pub fn price(&self, model: &AiModelRef) -> Option<(f64, f64)> {
        self.known_facts(model)
            .price
            .or_else(|| models::price(model.provider, &model.model))
    }

    pub fn expected_reasoning(&self, model: &AiModelRef, want: Think) -> u32 {
        super::reasoning::expected_for(model.provider, &model.model, &self.known_facts(model), want)
    }

    pub fn route(model: &AiModelRef, file: &AiFile) -> Option<serde_json::Value> {
        if model.provider != AiProviderId::Openrouter {
            return None;
        }
        let r = file.openrouter.clone().unwrap_or_default();
        let mut v = serde_json::json!({});
        if r.private {
            v["zdr"] = true.into();
        }
        if let Some(pin) = r.pin.filter(|p| p.model == model.model) {
            v["order"] = serde_json::json!([pin.host]);
            v["allow_fallbacks"] = false.into();
        }
        v.as_object().is_some_and(|o| !o.is_empty()).then_some(v)
    }

    pub fn engine(&self, model: &AiModelRef) -> Result<HttpEngine<'_>> {
        let file = self.settings()?;
        Ok(self.engine_with(model, &file))
    }

    pub fn engine_with(&self, model: &AiModelRef, file: &AiFile) -> HttpEngine<'_> {
        let p = model.provider;
        let custom = (p == AiProviderId::Custom)
            .then(|| endpoint::spec(file))
            .flatten();
        let cred: CredFn<'_> = if p == AiProviderId::Custom {
            let made_for = custom.clone();
            Box::new(move || {
                let now = self
                    .settings()
                    .map_err(|e| Fail::with(AiFailure::NoCredentials, kind_of(&e)))?;
                if endpoint::spec(&now) != made_for {
                    return Err(Fail::new(AiFailure::NoCredentials));
                }
                self.custom_secret(&now)
            })
        } else {
            Box::new(move || self.secret(p, true))
        };
        let context = self.context(model, file);
        HttpEngine {
            net: &self.net,
            provider: p,
            cred,
            endpoint: custom
                .as_ref()
                .map_or_else(|| file.ollama_endpoint.clone(), |c| c.api.clone()),
            num_ctx: context.min(OLLAMA_MAX_CTX),
            facts: self.facts(model),
            context,
            memo: Some(&self.memo),
            route: Self::route(model, file),
            custom,
        }
    }

    pub fn openrouter_hosts(&self, model: &str) -> AiOpenrouterHosts {
        if model
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return AiOpenrouterHosts {
                hosts: Vec::new(),
                zdr_known: false,
                failure: Some(AiFailure::ModelNotFound),
            };
        }
        let zdr = match self.fetch_json(models::zdr_request(&self.net), 32 * 1024 * 1024) {
            Ok(v) => models::parse_zdr(&v, model),
            Err(f) => {
                log(&format!("ZDR list of OpenRouter failed: {:?}", f.failure));
                None
            }
        };
        match self
            .fetch_json(models::hosts_request(&self.net, model), 4 * 1024 * 1024)
            .and_then(|v| models::parse_hosts(&v, zdr.as_ref()))
        {
            Ok(hosts) => AiOpenrouterHosts {
                hosts,
                zdr_known: zdr.is_some(),
                failure: None,
            },
            Err(f) => {
                log(&format!(
                    "host list of an OpenRouter model failed: {:?}",
                    f.failure
                ));
                AiOpenrouterHosts {
                    hosts: Vec::new(),
                    zdr_known: false,
                    failure: Some(f.failure),
                }
            }
        }
    }

    fn fetch_json(
        &self,
        req: super::http::HttpReq,
        cap: usize,
    ) -> std::result::Result<serde_json::Value, Fail> {
        self.fetch_json_from(AiProviderId::Openrouter, req, cap)
    }

    fn fetch_json_from(
        &self,
        p: AiProviderId,
        req: super::http::HttpReq,
        cap: usize,
    ) -> std::result::Result<serde_json::Value, Fail> {
        let never = AtomicBool::new(false);
        let mut stream = self.net.start(req, self.net.timeouts.first_byte);
        stream.head(&never)?;
        let body = stream.body(&never, cap)?;
        if !(200..300).contains(&stream.status) {
            return Err(super::failures::from_http(p, stream.status, &body));
        }
        serde_json::from_slice(&body).map_err(|_| Fail::with(AiFailure::BadResponse, "not JSON"))
    }

    pub fn models(&self, p: AiProviderId, refresh: bool) -> Result<AiModelList> {
        let file = self.settings()?;
        if !refresh && let Some(list) = lock(&self.models).get(&p).cloned() {
            return Ok(models::assemble(p, Ok(list), &file.custom));
        }
        let fetched = self.fetch_models(p, &file);
        match &fetched {
            Ok(list) if p != AiProviderId::Custom => {
                lock(&self.models).insert(p, list.clone());
            }
            Ok(list) => {
                let _g = lock(&self.settings_lock);
                if settings::load(&*self.fs, &self.dir)
                    .is_ok_and(|now| endpoint::spec(&now) == endpoint::spec(&file))
                {
                    lock(&self.models).insert(p, list.clone());
                }
            }
            Err(f) => log(&format!("model list of {} failed: {:?}", pid(p), f.failure)),
        }
        Ok(models::assemble(p, fetched, &file.custom))
    }

    fn fetch_models(
        &self,
        p: AiProviderId,
        file: &AiFile,
    ) -> std::result::Result<Vec<AiModel>, Fail> {
        let spec = if p == AiProviderId::Custom {
            Some(endpoint::spec(file).ok_or_else(|| {
                Fail::new(if file.endpoint().is_some() {
                    AiFailure::NotAvailableYet
                } else {
                    AiFailure::NoCredentials
                })
            })?)
        } else {
            None
        };
        let secret = if p == AiProviderId::Custom {
            self.custom_secret(file)?
        } else {
            self.secret(p, false)?
        };
        let req = models::list_request(&self.net, p, &secret, &file.ollama_endpoint, spec.as_ref());
        let never = AtomicBool::new(false);
        let mut stream = self.net.start(req, self.net.timeouts.first_byte);
        stream.head(&never)?;
        let body = stream.body(&never, 32 * 1024 * 1024)?;
        if p == AiProviderId::Custom && matches!(stream.status, 404 | 405 | 501) {
            return Ok(Vec::new());
        }
        if !(200..300).contains(&stream.status) {
            return Err(super::failures::from_http(p, stream.status, &body));
        }
        let v: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|_| Fail::with(AiFailure::BadResponse, "not JSON"))?;
        let list = models::parse_list(p, &v)?;
        let facts = models::parse_facts(p, &v);
        let mut known = lock(&self.facts);
        known.retain(|(q, _), _| *q != p);
        known.extend(facts.into_iter().map(|(id, f)| ((p, id), f)));
        Ok(list)
    }

    pub fn test(&self, model: &AiModelRef) -> Result<AiTestResult> {
        let engine = self.engine(model)?;
        let req = Request {
            model: model.model.clone(),
            instructions: "Reply with the single word OK.".into(),
            shared: None,
            input: "Are you there?".into(),
            max_output: 16,
            think: Think::Least,
        };
        let start = Instant::now();
        let never = AtomicBool::new(false);
        let out = engine.complete(&req, &never).and_then(|r| {
            if r.text.trim().is_empty() {
                Err(Fail::with(AiFailure::BadResponse, "an empty answer"))
            } else {
                Ok(r)
            }
        });
        Ok(match out {
            Ok(_) => AiTestResult::Ok {
                model: model.model.clone(),
                ms: start.elapsed().as_millis().min(u32::MAX as u128) as u32,
            },
            Err(f) => {
                log(&format!(
                    "test of {} failed: {:?}",
                    pid(model.provider),
                    f.failure
                ));
                AiTestResult::Failed {
                    failure: f.failure,
                    detail: f.detail,
                }
            }
        })
    }

    fn consent_of(&self, project: &str, p: AiProviderId, file: &AiFile) -> AiConsent {
        let granted = file.consents.get(project).cloned().unwrap_or_default();
        AiConsent {
            provider: p,
            needed: settings::is_cloud(p, file) && !granted.contains(&p),
            granted,
        }
    }

    pub fn consent(&self, project: &str, p: AiProviderId) -> Result<AiConsent> {
        let file = self.settings()?;
        Ok(self.consent_of(project, p, &file))
    }

    pub fn covered(project: &str, p: AiProviderId, file: &AiFile, has_lore: bool) -> Vec<AiSend> {
        let granted = file.consents.get(project).is_some_and(|l| l.contains(&p));
        if !granted {
            return Vec::new();
        }
        if let Some(kinds) = file.consent_sends.get(project).and_then(|m| m.get(&p)) {
            return kinds.clone();
        }
        let mut v = vec![AiSend::SceneTitles, AiSend::SceneText, AiSend::CodexEntries];
        if has_lore {
            v.push(AiSend::LoreEntries);
        }
        v
    }

    pub fn missing(
        project: &str,
        p: AiProviderId,
        file: &AiFile,
        has_lore: bool,
        sends: &[AiSend],
    ) -> Vec<AiSend> {
        if !settings::is_cloud(p, file) {
            return Vec::new();
        }
        let have = Self::covered(project, p, file, has_lore);
        let mut out: Vec<AiSend> = sends
            .iter()
            .filter(|k| !have.contains(k))
            .copied()
            .collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn consent_grant(
        &self,
        project: &str,
        p: AiProviderId,
        sends: &[AiSend],
        has_lore: bool,
    ) -> Result<AiConsent> {
        self.edit_settings(|f| {
            if settings::is_cloud(p, f) {
                let had = Self::covered(project, p, f, has_lore);
                let list = f.consents.entry(project.to_string()).or_default();
                if !list.contains(&p) {
                    list.push(p);
                    list.sort();
                }
                let mut kinds = had;
                kinds.extend_from_slice(sends);
                kinds.sort();
                kinds.dedup();
                f.consent_sends
                    .entry(project.to_string())
                    .or_default()
                    .insert(p, kinds);
            }
            Ok(())
        })?;
        self.consent(project, p)
    }

    pub fn consent_revoke(&self, project: &str, p: AiProviderId) -> Result<AiConsent> {
        self.edit_settings(|f| {
            if let Some(list) = f.consents.get_mut(project) {
                list.retain(|x| *x != p);
                if list.is_empty() {
                    f.consents.remove(project);
                }
            }
            if let Some(m) = f.consent_sends.get_mut(project) {
                m.remove(&p);
                if m.is_empty() {
                    f.consent_sends.remove(project);
                }
            }
            Ok(())
        })?;
        self.consent(project, p)
    }

    pub fn memory_status(&self, book: &Book, root: &Path) -> Result<AiMemoryStatus> {
        memory::status(&*self.fs, root, book)
    }

    pub fn memory_estimate(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        scope: AiMemoryScope,
    ) -> Result<AiMemoryEstimate> {
        let file = self.settings()?;
        let facts = memory::EstimateFacts {
            context: self.context(model, &file),
            price: self.price(model),
            reasoning: self.expected_reasoning(model, Think::Least),
            cloud: settings::is_cloud(model.provider, &file),
            consent_needed: !self.memory_missing(book, model, &file).is_empty(),
        };
        memory::estimate(&*self.fs, root, book, model, scope, &facts)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn memory_build(
        &self,
        book: &Book,
        root: &Path,
        model: &AiModelRef,
        scope: AiMemoryScope,
        job: u32,
        known_now: memory::KnownNow<'_>,
        progress: &mut dyn FnMut(AiMemoryProgress),
    ) -> Result<AiMemoryBuilt> {
        let _busy = self.claim(root)?;
        let cancel = self.builds.start(job);
        let _job = JobGuard(&self.builds, job);
        let file = self.settings()?;
        if !self.memory_missing(book, model, &file).is_empty() {
            log("memory build stopped: consent required");
            return memory::stopped(&*self.fs, root, book, AiFailure::ConsentRequired);
        }
        let engine = self.engine_with(model, &file);
        memory::build(
            &*self.fs,
            root,
            book,
            &engine,
            model,
            scope,
            &memory::BuildCx {
                job,
                cancel: &cancel,
                now: &memory::now_rfc3339,
                known_now,
            },
            progress,
        )
    }

    fn memory_missing(&self, book: &Book, model: &AiModelRef, file: &AiFile) -> Vec<AiSend> {
        let lore = book.has_lore();
        let sends = memory::sends(lore);
        Self::missing(&book.project_id, model.provider, file, lore, &sends)
    }

    pub fn memory_cancel(&self, job: u32) {
        self.builds.cancel(job);
    }

    pub fn memory_clear(&self, book: &Book, root: &Path) -> Result<AiMemoryStatus> {
        let _busy = self.claim(root)?;
        memory::clear(&*self.fs, root)?;
        memory::status(&*self.fs, root, book)
    }

    fn claim(&self, root: &Path) -> Result<FlagGuard<'_>> {
        if self.building.swap(true, Ordering::SeqCst) {
            return Err(Error::Busy(root.join(".kalem/ai")));
        }
        Ok(FlagGuard(&self.building))
    }
}

struct FlagGuard<'a>(&'a AtomicBool);

impl Drop for FlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) struct JobGuard<'a>(pub(crate) &'a Jobs, pub(crate) u32);

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        self.0.end(self.1);
    }
}

pub fn kind_of(e: &Error) -> &'static str {
    match e {
        Error::Io { .. } => "io",
        Error::Invalid(_) => "invalid",
        Error::Busy(_) => "busy",
        _ => "error",
    }
}
