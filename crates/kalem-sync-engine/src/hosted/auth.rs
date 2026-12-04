mod account_calls;
pub use account_calls::{
    BillingView, Device, PortalView, Subscription, account_delete_request, billing_request,
    device_delete_request, device_patch_request, devices_request, parse_billing, parse_devices,
    parse_flow_devices, parse_portal, parse_redeem, portal_request, redeem_request,
    signout_request, vault_delete_request,
};

use std::collections::BTreeMap;
use std::fmt;

use serde_json::value::RawValue;
use zeroize::Zeroizing;

use super::account::{AccountView, Ticket, account_from_text, parse_ticket_text};
use super::{HostedError, Method, Platform, Request, Response, json_body, parse_day, parse_id};
use crate::crypto::derive;
use crate::crypto::encoding::{from_b64url, to_b64url};
use crate::crypto::kdf::{KdfError, KdfParams, SALT_LEN, check_pinned, salt_from_slice};
use crate::crypto::recovery::encode_recovery;
use crate::crypto::secret::{AuthKey, RecoveryAuth, RecoveryR};
use crate::crypto::unicode::{LoginKind, fold};
use crate::model::Millis;
use crate::strict;

fn split_login(login: &str) -> (LoginKind, String, Option<String>) {
    match fold(login) {
        Some(folded) => {
            let stripped: String = folded.chars().filter(|&c| c != ' ' && c != '-').collect();
            if stripped.len() == 16 && stripped.bytes().all(|b| b.is_ascii_digit()) {
                (LoginKind::Number, stripped.clone(), Some(stripped))
            } else {
                (LoginKind::Username, login.to_owned(), Some(folded))
            }
        }
        None => (LoginKind::Username, login.to_owned(), None),
    }
}

#[must_use]
pub fn classify_login(login: &str) -> LoginKind {
    split_login(login).0
}

#[must_use]
pub fn login_text(login: &str) -> String {
    split_login(login).1
}

#[must_use]
pub fn display_login(login: &str) -> String {
    let (kind, text, _) = split_login(login);
    if kind != LoginKind::Number {
        return text;
    }
    let mut out = String::with_capacity(19);
    for (i, ch) in text.chars().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn kdf_json(kdf: &KdfParams) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("alg".to_owned(), serde_json::Value::from("argon2id"));
    map.insert("v".to_owned(), serde_json::Value::from(19u64));
    map.insert("m".to_owned(), serde_json::Value::from(u64::from(kdf.m)));
    map.insert("t".to_owned(), serde_json::Value::from(u64::from(kdf.t)));
    map.insert("p".to_owned(), serde_json::Value::from(u64::from(kdf.p)));
    serde_json::Value::Object(map)
}

fn device_json(platform: Platform) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        "platform".to_owned(),
        serde_json::Value::from(platform.as_str()),
    );
    serde_json::Value::Object(map)
}

#[must_use]
pub fn challenge_request() -> Request {
    Request::new(Method::Post, "/v1/challenge".to_owned())
}

#[must_use]
pub fn challenge_poll_request(id: &str) -> Request {
    Request::new(Method::Get, format!("/v1/challenge/{id}"))
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Challenge {
    pub id: String,
    pub url: String,
}

pub fn parse_challenge(res: &Response) -> Result<Challenge, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let id = strict::string(&map, "id").ok_or(HostedError::Refused(status))?;
    if id.is_empty() {
        return Err(HostedError::Refused(status));
    }
    let url = strict::string(&map, "url").ok_or(HostedError::Refused(status))?;
    if url.is_empty() {
        return Err(HostedError::Refused(status));
    }
    Ok(Challenge { id, url })
}

pub fn parse_challenge_state(res: &Response) -> Result<bool, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    strict::boolean(&map, "passed").ok_or(HostedError::Refused(status))
}

pub struct DeviceToken(Zeroizing<String>);

impl DeviceToken {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn into_zeroizing(self) -> Zeroizing<String> {
        self.0
    }
}

fn parse_token(text: Zeroizing<String>) -> Option<DeviceToken> {
    let rest = text.strip_prefix("ks1_")?;
    if rest.len() != 64
        || !rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(DeviceToken(text))
}

fn parse_wrap(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let bytes = from_b64url(text)?;
    (!bytes.is_empty() && bytes.len() <= 4096).then(|| Zeroizing::new(bytes))
}

fn parse_label(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let bytes = from_b64url(text)?;
    (!bytes.is_empty() && bytes.len() <= 1024).then(|| Zeroizing::new(bytes))
}

#[must_use]
pub fn params_request(login: &str) -> Request {
    let mut map = serde_json::Map::new();
    map.insert(
        "login".to_owned(),
        serde_json::Value::from(login_text(login)),
    );
    Request::new(Method::Post, "/v1/auth/params".to_owned()).json(json_body(map))
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ServerParams {
    pub salt: [u8; SALT_LEN],
    pub kdf: KdfParams,
}

#[derive(Debug)]
pub enum ParamsError {
    Malformed,
    Kdf(KdfError),
}

impl fmt::Display for ParamsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => write!(f, "the params answer would not parse"),
            Self::Kdf(cause) => write!(f, "{cause}"),
        }
    }
}

impl std::error::Error for ParamsError {}

fn kdf_number(
    map: &BTreeMap<String, Box<RawValue>>,
    field: &str,
    over: KdfError,
) -> Result<u32, ParamsError> {
    let value = strict::integer(map, field).ok_or(ParamsError::Malformed)?;
    u32::try_from(value).map_err(|_| ParamsError::Kdf(over))
}

fn params_shape(map: &BTreeMap<String, Box<RawValue>>) -> Result<ServerParams, ParamsError> {
    let salt_text = strict::string(map, "salt").ok_or(ParamsError::Malformed)?;
    let salt_bytes = from_b64url(&salt_text).ok_or(ParamsError::Malformed)?;
    let salt = salt_from_slice(&salt_bytes).map_err(ParamsError::Kdf)?;
    let kdf_map = strict::object_field(map, "kdf").ok_or(ParamsError::Malformed)?;
    let alg = strict::string(&kdf_map, "alg").ok_or(ParamsError::Malformed)?;
    let v = kdf_number(&kdf_map, "v", KdfError::Invalid)?;
    let m = kdf_number(&kdf_map, "m", KdfError::Invalid)?;
    let t = kdf_number(&kdf_map, "t", KdfError::Invalid)?;
    let p = kdf_number(&kdf_map, "p", KdfError::TooWeak)?;
    let kdf = KdfParams::new(&alg, v, m, t, p).map_err(ParamsError::Kdf)?;
    Ok(ServerParams { salt, kdf })
}

pub fn checked_params(
    res: &Response,
    pinned: Option<&KdfParams>,
) -> Result<ServerParams, ParamsError> {
    let map = strict::object(res.body()).ok_or(ParamsError::Malformed)?;
    let params = params_shape(&map)?;
    check_pinned(&params.kdf, pinned).map_err(ParamsError::Kdf)?;
    Ok(params)
}

#[must_use]
pub fn pin_key(login: &str) -> Option<[u8; 32]> {
    split_login(login)
        .2
        .map(|canonical| derive::derive("kalem-sync/v1 pin", canonical.as_bytes()))
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Pins {
    entries: BTreeMap<String, KdfParams>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinsError {
    Malformed,
    Version,
}

impl fmt::Display for PinsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => write!(f, "the pins file would not parse"),
            Self::Version => write!(f, "the pins file is a newer version"),
        }
    }
}

impl std::error::Error for PinsError {}

impl Pins {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }
}

// adr:sync-runtime-quirks
pub fn parse_pins(text: &str) -> Result<Pins, PinsError> {
    let map = strict::object(text.as_bytes()).ok_or(PinsError::Malformed)?;
    match strict::integer(&map, "v") {
        Some(1) => {}
        Some(_) => return Err(PinsError::Version),
        None => return Err(PinsError::Malformed),
    }
    let pins_map = strict::object_field(&map, "pins").ok_or(PinsError::Malformed)?;
    let mut entries = BTreeMap::new();
    for (key, raw) in &pins_map {
        let decoded = from_b64url(key).ok_or(PinsError::Malformed)?;
        if decoded.len() != 32 {
            return Err(PinsError::Malformed);
        }
        let entry = strict::object_raw(raw.get()).ok_or(PinsError::Malformed)?;
        let m = strict::integer(&entry, "m").ok_or(PinsError::Malformed)?;
        let t = strict::integer(&entry, "t").ok_or(PinsError::Malformed)?;
        let p = strict::integer(&entry, "p").ok_or(PinsError::Malformed)?;
        let (m, t, p) = (
            u32::try_from(m).ok(),
            u32::try_from(t).ok(),
            u32::try_from(p).ok(),
        );
        match (m, t, p) {
            (Some(m), Some(t), Some(p)) if m > 0 && t > 0 && p > 0 => {
                entries.insert(key.clone(), KdfParams { m, t, p });
            }
            _ => return Err(PinsError::Malformed),
        }
    }
    Ok(Pins { entries })
}

#[must_use]
pub fn pins_json(pins: &Pins) -> String {
    let mut pins_map = serde_json::Map::new();
    for (key, params) in &pins.entries {
        let mut entry = serde_json::Map::new();
        entry.insert("m".to_owned(), serde_json::Value::from(u64::from(params.m)));
        entry.insert("t".to_owned(), serde_json::Value::from(u64::from(params.t)));
        entry.insert("p".to_owned(), serde_json::Value::from(u64::from(params.p)));
        pins_map.insert(key.clone(), serde_json::Value::Object(entry));
    }
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("pins".to_owned(), serde_json::Value::Object(pins_map));
    json_body(map)
}

#[must_use]
pub fn pinned(pins: &Pins, login: &str) -> Option<KdfParams> {
    let key = pin_key(login)?;
    pins.entries.get(&to_b64url(&key)).copied()
}

pub fn pin_accepted(pins: &Pins, login: &str, params: &KdfParams) -> Result<Pins, KdfError> {
    let key = pin_key(login).ok_or(KdfError::Invalid)?;
    let encoded = to_b64url(&key);
    check_pinned(params, pins.entries.get(&encoded))?;
    let mut next = pins.clone();
    next.entries.insert(encoded, *params);
    Ok(next)
}

// adr:e4-2c-2-auth-flows
#[must_use]
pub fn unpin(pins: &Pins, login: &str) -> Pins {
    let mut next = pins.clone();
    if let Some(key) = pin_key(login) {
        next.entries.remove(&to_b64url(&key));
    }
    next
}

pub struct Signup<'a> {
    pub challenge: &'a str,
    pub login: &'a str,
    pub salt: &'a [u8; SALT_LEN],
    pub kdf: &'a KdfParams,
    pub auth_key: &'a AuthKey,
    pub recovery_auth: &'a RecoveryAuth,
    pub wrap_pw: &'a [u8],
    pub wrap_rec: &'a [u8],
    pub platform: Platform,
}

#[must_use]
pub fn signup_request(args: &Signup) -> Request {
    let (kind, value, _) = split_login(args.login);
    let mut login = serde_json::Map::new();
    login.insert(
        "kind".to_owned(),
        serde_json::Value::from(match kind {
            LoginKind::Username => "username",
            LoginKind::Number => "number",
        }),
    );
    login.insert("value".to_owned(), serde_json::Value::from(value));
    let mut wrap = serde_json::Map::new();
    wrap.insert(
        "pw".to_owned(),
        serde_json::Value::from(to_b64url(args.wrap_pw)),
    );
    wrap.insert(
        "rec".to_owned(),
        serde_json::Value::from(to_b64url(args.wrap_rec)),
    );
    let mut map = serde_json::Map::new();
    map.insert(
        "challenge".to_owned(),
        serde_json::Value::from(args.challenge),
    );
    map.insert("login".to_owned(), serde_json::Value::Object(login));
    map.insert(
        "salt".to_owned(),
        serde_json::Value::from(to_b64url(args.salt)),
    );
    map.insert("kdf".to_owned(), kdf_json(args.kdf));
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(args.auth_key.expose())),
    );
    map.insert(
        "recoveryAuth".to_owned(),
        serde_json::Value::from(to_b64url(args.recovery_auth.expose())),
    );
    map.insert("wrap".to_owned(), serde_json::Value::Object(wrap));
    map.insert("device".to_owned(), device_json(args.platform));
    Request::new(Method::Post, "/v1/auth/sign-up".to_owned()).json(json_body(map))
}

pub struct SignedUp {
    pub account_id: String,
    pub device_id: String,
    pub token: DeviceToken,
    pub account: AccountView,
}

pub fn parse_signup(res: &Response) -> Result<SignedUp, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let account_id = strict::string(&map, "accountId").ok_or(HostedError::Refused(status))?;
    let account_id = parse_id(&account_id).ok_or(HostedError::Refused(status))?;
    let device_id = strict::string(&map, "deviceId").ok_or(HostedError::Refused(status))?;
    let device_id = parse_id(&device_id).ok_or(HostedError::Refused(status))?;
    let token_text =
        Zeroizing::new(strict::string(&map, "token").ok_or(HostedError::Refused(status))?);
    let token = parse_token(token_text).ok_or(HostedError::Refused(status))?;
    let account_text = strict::raw(&map, "account").ok_or(HostedError::Refused(status))?;
    let account = account_from_text(account_text).ok_or(HostedError::Refused(status))?;
    Ok(SignedUp {
        account_id,
        device_id,
        token,
        account,
    })
}

#[must_use]
pub fn signin_request(
    login: &str,
    auth_key: &AuthKey,
    platform: Platform,
    replace_device: Option<&str>,
) -> Request {
    let mut map = serde_json::Map::new();
    map.insert(
        "login".to_owned(),
        serde_json::Value::from(login_text(login)),
    );
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(auth_key.expose())),
    );
    map.insert("device".to_owned(), device_json(platform));
    if let Some(id) = replace_device {
        map.insert("replaceDevice".to_owned(), serde_json::Value::from(id));
    }
    Request::new(Method::Post, "/v1/auth/sign-in".to_owned()).json(json_body(map))
}

pub struct SignedIn {
    pub account_id: String,
    pub device_id: String,
    pub token: DeviceToken,
    pub wrap_pw: Zeroizing<Vec<u8>>,
    pub account: AccountView,
}

pub fn parse_signin(res: &Response) -> Result<SignedIn, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let account_id = strict::string(&map, "accountId").ok_or(HostedError::Refused(status))?;
    let account_id = parse_id(&account_id).ok_or(HostedError::Refused(status))?;
    let device_id = strict::string(&map, "deviceId").ok_or(HostedError::Refused(status))?;
    let device_id = parse_id(&device_id).ok_or(HostedError::Refused(status))?;
    let token_text =
        Zeroizing::new(strict::string(&map, "token").ok_or(HostedError::Refused(status))?);
    let token = parse_token(token_text).ok_or(HostedError::Refused(status))?;
    let wrap_map = strict::object_field(&map, "wrap").ok_or(HostedError::Refused(status))?;
    let wrap_text = strict::string(&wrap_map, "pw").ok_or(HostedError::Refused(status))?;
    let wrap_pw = parse_wrap(&wrap_text).ok_or(HostedError::Refused(status))?;
    let account_text = strict::raw(&map, "account").ok_or(HostedError::Refused(status))?;
    let account = account_from_text(account_text).ok_or(HostedError::Refused(status))?;
    Ok(SignedIn {
        account_id,
        device_id,
        token,
        wrap_pw,
        account,
    })
}

#[must_use]
pub fn recover_begin_request(login: &str, recovery_auth: &RecoveryAuth) -> Request {
    let mut map = serde_json::Map::new();
    map.insert(
        "login".to_owned(),
        serde_json::Value::from(login_text(login)),
    );
    map.insert(
        "recoveryAuth".to_owned(),
        serde_json::Value::from(to_b64url(recovery_auth.expose())),
    );
    Request::new(Method::Post, "/v1/auth/recover/begin".to_owned()).json(json_body(map))
}

pub struct RecoverBegun {
    pub account_id: String,
    pub ticket: Ticket,
    pub wrap_rec: Zeroizing<Vec<u8>>,
}

pub fn parse_recover_begin(res: &Response) -> Result<RecoverBegun, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let account_id = strict::string(&map, "accountId").ok_or(HostedError::Refused(status))?;
    let account_id = parse_id(&account_id).ok_or(HostedError::Refused(status))?;
    let ticket_text =
        Zeroizing::new(strict::string(&map, "ticket").ok_or(HostedError::Refused(status))?);
    let ticket = parse_ticket_text(ticket_text).ok_or(HostedError::Refused(status))?;
    let wrap_map = strict::object_field(&map, "wrap").ok_or(HostedError::Refused(status))?;
    let wrap_text = strict::string(&wrap_map, "rec").ok_or(HostedError::Refused(status))?;
    let wrap_rec = parse_wrap(&wrap_text).ok_or(HostedError::Refused(status))?;
    Ok(RecoverBegun {
        account_id,
        ticket,
        wrap_rec,
    })
}

pub struct RecoveryPair<'a> {
    pub recovery_auth: &'a RecoveryAuth,
    pub wrap_rec: &'a [u8],
}

pub struct RecoverFinish<'a> {
    pub ticket: &'a Ticket,
    pub salt: &'a [u8; SALT_LEN],
    pub kdf: &'a KdfParams,
    pub auth_key: &'a AuthKey,
    pub wrap_pw: &'a [u8],
    pub recovery: Option<RecoveryPair<'a>>,
    pub platform: Platform,
}

#[must_use]
pub fn recover_finish_request(args: &RecoverFinish) -> Request {
    let mut wrap = serde_json::Map::new();
    wrap.insert(
        "pw".to_owned(),
        serde_json::Value::from(to_b64url(args.wrap_pw)),
    );
    let mut map = serde_json::Map::new();
    map.insert(
        "ticket".to_owned(),
        serde_json::Value::from(args.ticket.expose()),
    );
    map.insert(
        "salt".to_owned(),
        serde_json::Value::from(to_b64url(args.salt)),
    );
    map.insert("kdf".to_owned(), kdf_json(args.kdf));
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(args.auth_key.expose())),
    );
    map.insert("wrap".to_owned(), serde_json::Value::Object(wrap));
    if let Some(pair) = &args.recovery {
        let mut rec = serde_json::Map::new();
        rec.insert(
            "rec".to_owned(),
            serde_json::Value::from(to_b64url(pair.wrap_rec)),
        );
        let mut recovery = serde_json::Map::new();
        recovery.insert(
            "recoveryAuth".to_owned(),
            serde_json::Value::from(to_b64url(pair.recovery_auth.expose())),
        );
        recovery.insert("wrap".to_owned(), serde_json::Value::Object(rec));
        map.insert("recovery".to_owned(), serde_json::Value::Object(recovery));
    }
    map.insert("device".to_owned(), device_json(args.platform));
    Request::new(Method::Post, "/v1/auth/recover/finish".to_owned()).json(json_body(map))
}

pub struct RecoverFinished {
    pub device_id: String,
    pub token: DeviceToken,
    pub account: AccountView,
}

pub fn parse_recover_finish(res: &Response) -> Result<RecoverFinished, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let device_id = strict::string(&map, "deviceId").ok_or(HostedError::Refused(status))?;
    let device_id = parse_id(&device_id).ok_or(HostedError::Refused(status))?;
    let token_text =
        Zeroizing::new(strict::string(&map, "token").ok_or(HostedError::Refused(status))?);
    let token = parse_token(token_text).ok_or(HostedError::Refused(status))?;
    let account_text = strict::raw(&map, "account").ok_or(HostedError::Refused(status))?;
    let account = account_from_text(account_text).ok_or(HostedError::Refused(status))?;
    Ok(RecoverFinished {
        device_id,
        token,
        account,
    })
}

#[must_use]
pub fn password_request(
    auth_key: &AuthKey,
    salt: &[u8; SALT_LEN],
    kdf: &KdfParams,
    new_auth_key: &AuthKey,
    wrap_pw: &[u8],
    sign_out_others: bool,
) -> Request {
    let mut wrap = serde_json::Map::new();
    wrap.insert("pw".to_owned(), serde_json::Value::from(to_b64url(wrap_pw)));
    let mut map = serde_json::Map::new();
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(auth_key.expose())),
    );
    map.insert("salt".to_owned(), serde_json::Value::from(to_b64url(salt)));
    map.insert("kdf".to_owned(), kdf_json(kdf));
    map.insert(
        "newAuthKey".to_owned(),
        serde_json::Value::from(to_b64url(new_auth_key.expose())),
    );
    map.insert("wrap".to_owned(), serde_json::Value::Object(wrap));
    map.insert(
        "signOutOthers".to_owned(),
        serde_json::Value::from(sign_out_others),
    );
    Request::new(Method::Post, "/v1/auth/password".to_owned()).json(json_body(map))
}

#[must_use]
pub fn recovery_request(
    auth_key: &AuthKey,
    recovery_auth: &RecoveryAuth,
    wrap_rec: &[u8],
) -> Request {
    let mut wrap = serde_json::Map::new();
    wrap.insert(
        "rec".to_owned(),
        serde_json::Value::from(to_b64url(wrap_rec)),
    );
    let mut map = serde_json::Map::new();
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(auth_key.expose())),
    );
    map.insert(
        "recoveryAuth".to_owned(),
        serde_json::Value::from(to_b64url(recovery_auth.expose())),
    );
    map.insert("wrap".to_owned(), serde_json::Value::Object(wrap));
    Request::new(Method::Post, "/v1/auth/recovery".to_owned()).json(json_body(map))
}

pub struct RecoveryKit {
    pub login_display: String,
    pub recovery_key: RecoveryR,
}

impl RecoveryKit {
    #[must_use]
    pub fn new(login: &str, recovery_key: RecoveryR) -> Self {
        Self {
            login_display: display_login(login),
            recovery_key,
        }
    }

    #[must_use]
    pub fn key_text(&self) -> Zeroizing<String> {
        encode_recovery(&self.recovery_key)
    }
}

#[cfg(test)]
mod tests;
