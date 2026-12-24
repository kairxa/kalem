use std::collections::BTreeMap;

use serde_json::value::RawValue;
use zeroize::Zeroizing;

use super::{HostedError, Response, parse_day, parse_id};
use crate::crypto::kdf::KdfParams;
use crate::crypto::unicode::LoginKind;
use crate::model::Millis;
use crate::strict;

pub struct Ticket(Zeroizing<String>);

impl Ticket {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

pub struct PublishAssertion(Zeroizing<String>);

impl PublishAssertion {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn into_zeroizing(self) -> Zeroizing<String> {
        self.0
    }
}

pub(crate) fn parse_ticket_text(text: Zeroizing<String>) -> Option<Ticket> {
    (!text.is_empty()).then_some(Ticket(text))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountState {
    Trial,
    Active,
    ReadOnly,
    None,
}

fn parse_state(text: &str) -> Option<AccountState> {
    match text {
        "trial" => Some(AccountState::Trial),
        "active" => Some(AccountState::Active),
        "read_only" => Some(AccountState::ReadOnly),
        "none" => Some(AccountState::None),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseScope {
    Writes,
    Reads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pause {
    pub scope: PauseScope,
    pub until: Millis,
}

fn parse_pause(map: &BTreeMap<String, Box<RawValue>>) -> Option<Pause> {
    let scope = match strict::string(map, "scope").as_deref() {
        Some("writes") => PauseScope::Writes,
        Some("reads") => PauseScope::Reads,
        _ => return None,
    };
    let until = Millis::from_u64(strict::integer(map, "until")?);
    Some(Pause { scope, until })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeCode {
    BreachWarning,
    HeavyUse,
    Held,
    RenewalRefund,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountNotice {
    pub code: NoticeCode,
    pub day: String,
    pub act_by: Option<String>,
}

fn parse_notice(map: &BTreeMap<String, Box<RawValue>>) -> Option<AccountNotice> {
    let code_text = strict::string(map, "code")?;
    if code_text.is_empty() {
        return None;
    }
    let code = match code_text.as_str() {
        "breach_warning" => NoticeCode::BreachWarning,
        "heavy_use" => NoticeCode::HeavyUse,
        "held" => NoticeCode::Held,
        "renewal_refund" => NoticeCode::RenewalRefund,
        _ => NoticeCode::Other(code_text),
    };
    let day = parse_day(&strict::string(map, "day")?)?;
    let act_by = match strict::raw(map, "actBy") {
        None => return None,
        Some("null") => None,
        Some(_) => Some(parse_day(&strict::string(map, "actBy")?)?),
    };
    Some(AccountNotice { code, day, act_by })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub days: Option<u64>,
    pub storage: u64,
    pub devices: u64,
    pub file_max: u64,
    pub object_max: u64,
    pub objects: u64,
    pub vaults: u64,
    pub download_floor: u64,
    pub download_per_stored: f64,
}

fn parse_per_stored(map: &BTreeMap<String, Box<RawValue>>) -> Option<f64> {
    let text = strict::raw(map, "downloadPerStored")?;
    let value: f64 = serde_json::from_str(text).ok()?;
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn parse_limits(map: &BTreeMap<String, Box<RawValue>>) -> Option<Limits> {
    let days = match strict::raw(map, "days") {
        None => return None,
        Some("null") => None,
        Some(_) => Some(strict::integer(map, "days")?),
    };
    Some(Limits {
        days,
        storage: strict::integer(map, "storage")?,
        devices: strict::integer(map, "devices")?,
        file_max: strict::integer(map, "fileMax")?,
        object_max: strict::integer(map, "objectMax")?,
        objects: strict::integer(map, "objects")?,
        vaults: strict::integer(map, "vaults")?,
        download_floor: strict::integer(map, "downloadFloor")?,
        download_per_stored: parse_per_stored(map)?,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub bytes: u64,
    pub held: u64,
    pub objects: u64,
    pub vaults: u64,
    pub devices: u64,
    pub downloaded_today: u64,
    pub download_budget: u64,
}

fn parse_usage(map: &BTreeMap<String, Box<RawValue>>) -> Option<Usage> {
    Some(Usage {
        bytes: strict::integer(map, "bytes")?,
        held: strict::integer(map, "held")?,
        objects: strict::integer(map, "objects")?,
        vaults: strict::integer(map, "vaults")?,
        devices: strict::integer(map, "devices")?,
        downloaded_today: strict::integer(map, "downloadedToday")?,
        download_budget: strict::integer(map, "downloadBudget")?,
    })
}

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub struct AccountView {
    pub id: String,
    pub login_kind: LoginKind,
    pub state: AccountState,
    pub trial_until: Millis,
    pub paid_until: Option<Millis>,
    pub code_until: Option<Millis>,
    pub delete_on: Millis,
    pub notice: Option<AccountNotice>,
    pub paused: Vec<Pause>,
    pub limits: Limits,
    pub usage: Usage,
}

fn parse_millis_or_null(
    map: &BTreeMap<String, Box<RawValue>>,
    field: &str,
) -> Option<Option<Millis>> {
    match strict::raw(map, field) {
        None => None,
        Some("null") => Some(None),
        Some(_) => Some(Some(Millis::from_u64(strict::integer(map, field)?))),
    }
}

fn account_view(map: &BTreeMap<String, Box<RawValue>>) -> Option<AccountView> {
    let id = parse_id(&strict::string(map, "id")?)?;
    let login_kind = match strict::string(map, "loginKind").as_deref() {
        Some("username") => LoginKind::Username,
        Some("number") => LoginKind::Number,
        _ => return None,
    };
    let state = parse_state(&strict::string(map, "state")?)?;
    let trial_until = Millis::from_u64(strict::integer(map, "trialUntil")?);
    let paid_until = parse_millis_or_null(map, "paidUntil")?;
    let code_until = parse_millis_or_null(map, "codeUntil")?;
    let delete_on = Millis::from_u64(strict::integer(map, "deleteOn")?);
    let notice = match strict::raw(map, "notice") {
        None => return None,
        Some("null") => None,
        Some(_) => Some(parse_notice(&strict::object_field(map, "notice")?)?),
    };
    let raw_paused = strict::array(map, "paused")?;
    let mut paused = Vec::with_capacity(raw_paused.len());
    for item in &raw_paused {
        paused.push(parse_pause(&strict::object_raw(item.get())?)?);
    }
    let limits = parse_limits(&strict::object_field(map, "limits")?)?;
    let usage = parse_usage(&strict::object_field(map, "usage")?)?;
    Some(AccountView {
        id,
        login_kind,
        state,
        trial_until,
        paid_until,
        code_until,
        delete_on,
        notice,
        paused,
        limits,
        usage,
    })
}

#[must_use]
pub fn account_from_text(text: &str) -> Option<AccountView> {
    account_view(&strict::object(text.as_bytes())?)
}

pub fn parse_account(res: &Response) -> Result<AccountView, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    account_view(&map).ok_or(HostedError::Refused(status))
}

#[derive(Clone, Debug, PartialEq)]
pub struct MetaLimits {
    pub trial: Limits,
    pub paid: Limits,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MetaView {
    pub contract: String,
    pub min_client: String,
    pub blocked_clients: Vec<String>,
    pub kdf_floor: KdfParams,
    pub limits: MetaLimits,
    pub single_put_max: u64,
    pub part_size: u64,
    pub notices_rev: String,
    pub checkout: bool,
    pub checkout_url: Option<String>,
    pub api: u64,
}

pub fn parse_meta(res: &Response) -> Result<MetaView, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let contract = strict::string(&map, "contract").ok_or(HostedError::Refused(status))?;
    let min_client = strict::string(&map, "minClient").ok_or(HostedError::Refused(status))?;
    let raw_blocked = strict::array(&map, "blockedClients").ok_or(HostedError::Refused(status))?;
    let mut blocked_clients = Vec::with_capacity(raw_blocked.len());
    for item in &raw_blocked {
        blocked_clients.push(strict::string_raw(item.get()).ok_or(HostedError::Refused(status))?);
    }
    let floor_map = strict::object_field(&map, "kdfFloor").ok_or(HostedError::Refused(status))?;
    let m = strict::integer(&floor_map, "m").ok_or(HostedError::Refused(status))?;
    let t = strict::integer(&floor_map, "t").ok_or(HostedError::Refused(status))?;
    let p = strict::integer(&floor_map, "p").ok_or(HostedError::Refused(status))?;
    let (Some(m), Some(t), Some(p)) = (
        u32::try_from(m).ok(),
        u32::try_from(t).ok(),
        u32::try_from(p).ok(),
    ) else {
        return Err(HostedError::Refused(status));
    };
    let limits_map = strict::object_field(&map, "limits").ok_or(HostedError::Refused(status))?;
    let trial = parse_limits(
        &strict::object_field(&limits_map, "trial").ok_or(HostedError::Refused(status))?,
    )
    .ok_or(HostedError::Refused(status))?;
    let paid = parse_limits(
        &strict::object_field(&limits_map, "paid").ok_or(HostedError::Refused(status))?,
    )
    .ok_or(HostedError::Refused(status))?;
    let single_put_max =
        strict::integer(&map, "singlePutMax").ok_or(HostedError::Refused(status))?;
    let part_size = strict::integer(&map, "partSize").ok_or(HostedError::Refused(status))?;
    let notices_rev = strict::string(&map, "notices").ok_or(HostedError::Refused(status))?;
    let checkout = strict::boolean(&map, "checkout").ok_or(HostedError::Refused(status))?;
    let checkout_url = match strict::raw(&map, "checkoutUrl") {
        None => return Err(HostedError::Refused(status)),
        Some("null") => None,
        Some(_) => {
            let text = strict::string(&map, "checkoutUrl").ok_or(HostedError::Refused(status))?;
            parse_checkout_url(&text)
        }
    };
    let checkout_url = checkout.then_some(checkout_url).flatten();
    let api = strict::integer(&map, "api").ok_or(HostedError::Refused(status))?;
    Ok(MetaView {
        contract,
        min_client,
        blocked_clients,
        kdf_floor: KdfParams { m, t, p },
        limits: MetaLimits { trial, paid },
        single_put_max,
        part_size,
        notices_rev,
        checkout,
        checkout_url,
        api,
    })
}

fn parse_checkout_url(text: &str) -> Option<String> {
    if text.len() > 2048 {
        return None;
    }
    let rest = text.strip_prefix("https://")?;
    if rest.is_empty() {
        return None;
    }
    let host = rest.split('/').next()?;
    if host.is_empty() || host.contains('@') {
        return None;
    }
    if text
        .chars()
        .any(|c| c == '?' || c == '#' || c.is_whitespace())
    {
        return None;
    }
    Some(text.to_owned())
}

#[must_use]
pub fn checkout_open_url(checkout_url: &str, account_id: &str, code_until_day: &str) -> String {
    format!("{checkout_url}#account={account_id}&codeUntil={code_until_day}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Limits,
    Price,
    Terms,
    Collection,
    Feature,
    Shutdown,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Change,
    Urgent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: String,
    pub kind: NoticeKind,
    pub severity: Severity,
    pub published_on: String,
    pub effective_on: String,
    pub title_en: String,
    pub title_id: String,
    pub body_en: String,
    pub body_id: String,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticesFile {
    pub rev: String,
    pub notices: Vec<Notice>,
}

fn parse_notice_row(map: &BTreeMap<String, Box<RawValue>>) -> Option<Notice> {
    let id = strict::string(map, "id")?;
    if id.is_empty() {
        return None;
    }
    let kind = match strict::string(map, "kind").as_deref() {
        Some("limits") => NoticeKind::Limits,
        Some("price") => NoticeKind::Price,
        Some("terms") => NoticeKind::Terms,
        Some("collection") => NoticeKind::Collection,
        Some("feature") => NoticeKind::Feature,
        Some("shutdown") => NoticeKind::Shutdown,
        Some(_) => NoticeKind::Other,
        None => return None,
    };
    let severity = match strict::string(map, "severity").as_deref() {
        Some("info") => Severity::Info,
        Some("change") => Severity::Change,
        Some("urgent") => Severity::Urgent,
        Some(_) => Severity::Change,
        None => return None,
    };
    let published_on = parse_day(&strict::string(map, "publishedOn")?)?;
    let effective_on = parse_day(&strict::string(map, "effectiveOn")?)?;
    let title_map = strict::object_field(map, "title")?;
    let title_en = strict::string(&title_map, "en")?;
    let title_id = strict::string(&title_map, "id")?;
    let body_map = strict::object_field(map, "body")?;
    let body_en = strict::string(&body_map, "en")?;
    let body_id = strict::string(&body_map, "id")?;
    let link = match strict::raw(map, "link") {
        None => return None,
        Some("null") => None,
        Some(_) => {
            let link = strict::string(map, "link")?;
            if !link.starts_with("https://kalem.ink/") {
                return None;
            }
            Some(link)
        }
    };
    Some(Notice {
        id,
        kind,
        severity,
        published_on,
        effective_on,
        title_en,
        title_id,
        body_en,
        body_id,
        link,
    })
}

pub fn parse_notices(res: &Response) -> Result<NoticesFile, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    if strict::integer(&map, "v") != Some(1) {
        return Err(HostedError::Refused(status));
    }
    let rev = strict::string(&map, "rev").ok_or(HostedError::Refused(status))?;
    if rev.is_empty() {
        return Err(HostedError::Refused(status));
    }
    let raw = strict::array(&map, "notices").ok_or(HostedError::Refused(status))?;
    let mut notices = Vec::with_capacity(raw.len());
    for item in &raw {
        notices.push(
            parse_notice_row(&strict::object_raw(item.get()).ok_or(HostedError::Refused(status))?)
                .ok_or(HostedError::Refused(status))?,
        );
    }
    Ok(NoticesFile { rev, notices })
}

pub fn parse_ticket(res: &Response) -> Result<Ticket, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let text = Zeroizing::new(strict::string(&map, "ticket").ok_or(HostedError::Refused(status))?);
    parse_ticket_text(text).ok_or(HostedError::Refused(status))
}

struct ZeroizingString(Zeroizing<String>);

impl<'de> serde::Deserialize<'de> for ZeroizingString {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrVisitor;

        impl serde::de::Visitor<'_> for StrVisitor {
            type Value = ZeroizingString;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON string")
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(ZeroizingString(Zeroizing::new(v.to_owned())))
            }

            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(ZeroizingString(Zeroizing::new(v)))
            }
        }

        deserializer.deserialize_string(StrVisitor)
    }
}

struct PublishAssertionPayload {
    assertion: Zeroizing<String>,
}

impl<'de> serde::Deserialize<'de> for PublishAssertionPayload {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MapVisitor;

        impl<'de> serde::de::Visitor<'de> for MapVisitor {
            type Value = PublishAssertionPayload;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a publish assertion object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut assertion: Option<Zeroizing<String>> = None;
                let mut expires_at: Option<u64> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "assertion" => {
                            if assertion.is_some() {
                                return Err(serde::de::Error::duplicate_field("assertion"));
                            }
                            let val = map.next_value::<ZeroizingString>()?.0;
                            if val.is_empty() {
                                return Err(serde::de::Error::custom("empty assertion"));
                            }
                            assertion = Some(val);
                        }
                        "expiresAt" => {
                            if expires_at.is_some() {
                                return Err(serde::de::Error::duplicate_field("expiresAt"));
                            }
                            let raw = map.next_value::<Box<RawValue>>()?;
                            let parsed = strict::integer_raw(raw.get())
                                .ok_or_else(|| serde::de::Error::custom("invalid expiresAt"))?;
                            expires_at = Some(parsed);
                        }
                        _ => {
                            let _ = map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                let assertion =
                    assertion.ok_or_else(|| serde::de::Error::missing_field("assertion"))?;
                let _ = expires_at.ok_or_else(|| serde::de::Error::missing_field("expiresAt"))?;
                Ok(PublishAssertionPayload { assertion })
            }
        }

        deserializer.deserialize_map(MapVisitor)
    }
}

pub fn parse_publish_assertion(res: &Response) -> Result<PublishAssertion, HostedError> {
    let status = res.status();
    let payload: PublishAssertionPayload =
        serde_json::from_slice(res.body()).map_err(|_| HostedError::Refused(status))?;
    Ok(PublishAssertion(payload.assertion))
}

#[cfg(test)]
mod tests;
