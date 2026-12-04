use super::*;

#[must_use]
pub fn devices_request() -> Request {
    Request::new(Method::Get, "/v1/devices".to_owned())
}

#[must_use]
pub fn device_patch_request(id: &str, label: &[u8]) -> Request {
    let mut map = serde_json::Map::new();
    map.insert(
        "label".to_owned(),
        serde_json::Value::from(to_b64url(label)),
    );
    Request::new(Method::Patch, format!("/v1/devices/{id}")).json(json_body(map))
}

#[must_use]
pub fn device_delete_request(id: &str) -> Request {
    Request::new(Method::Delete, format!("/v1/devices/{id}"))
}

pub struct Device {
    pub id: String,
    pub platform: Platform,
    pub label: Option<Zeroizing<Vec<u8>>>,
    pub created_day: String,
    pub seen_day: String,
    pub current: bool,
}

fn parse_platform(text: &str) -> Option<Platform> {
    match text {
        "windows" => Some(Platform::Windows),
        "macos" => Some(Platform::MacOs),
        "linux" => Some(Platform::Linux),
        "android" => Some(Platform::Android),
        "ios" => Some(Platform::Ios),
        "web" => Some(Platform::Web),
        _ => None,
    }
}

fn device_row(map: &BTreeMap<String, Box<RawValue>>) -> Option<Device> {
    let id = parse_id(&strict::string(map, "id")?)?;
    let platform = parse_platform(&strict::string(map, "platform")?)?;
    let label = match strict::raw(map, "label") {
        None => return None,
        Some("null") => None,
        Some(_) => Some(parse_label(&strict::string(map, "label")?)?),
    };
    let created_day = parse_day(&strict::string(map, "createdDay")?)?;
    let seen_day = parse_day(&strict::string(map, "seenDay")?)?;
    let current = strict::boolean(map, "current")?;
    Some(Device {
        id,
        platform,
        label,
        created_day,
        seen_day,
        current,
    })
}

fn devices_field(map: &BTreeMap<String, Box<RawValue>>) -> Option<Vec<Device>> {
    let raw = strict::array(map, "devices")?;
    let mut devices = Vec::with_capacity(raw.len());
    for item in &raw {
        devices.push(device_row(&strict::object_raw(item.get())?)?);
    }
    Some(devices)
}

pub fn parse_devices(res: &Response) -> Result<Vec<Device>, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    devices_field(&map).ok_or(HostedError::Refused(status))
}

#[must_use]
pub fn parse_flow_devices(body: &[u8]) -> Option<Vec<Device>> {
    let map = strict::object(body)?;
    if strict::string(&map, "error").as_deref() != Some("device_limit") {
        return None;
    }
    devices_field(&map)
}

#[must_use]
pub fn redeem_request(code: &str) -> Request {
    let mut map = serde_json::Map::new();
    map.insert("code".to_owned(), serde_json::Value::from(code));
    Request::new(Method::Post, "/v1/redeem".to_owned()).json(json_body(map))
}

pub fn parse_redeem(res: &Response) -> Result<AccountView, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let text = strict::raw(&map, "account").ok_or(HostedError::Refused(status))?;
    account_from_text(text).ok_or(HostedError::Refused(status))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub status: String,
    pub until: Millis,
    pub ended_at: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillingView {
    pub subscriptions: Vec<Subscription>,
}

#[must_use]
pub fn billing_request() -> Request {
    Request::new(Method::Get, "/v1/billing".to_owned())
}

pub fn parse_billing(res: &Response) -> Result<BillingView, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let raw = strict::array(&map, "subscriptions").ok_or(HostedError::Refused(status))?;
    let mut subscriptions = Vec::with_capacity(raw.len());
    for item in &raw {
        let row = strict::object_raw(item.get()).ok_or(HostedError::Refused(status))?;
        let status_text = strict::string(&row, "status").ok_or(HostedError::Refused(status))?;
        let until = strict::integer(&row, "until").ok_or(HostedError::Refused(status))?;
        let ended_at = match strict::raw(&row, "endedAt") {
            None => return Err(HostedError::Refused(status)),
            Some("null") => None,
            Some(_) => Some(Millis::from_u64(
                strict::integer(&row, "endedAt").ok_or(HostedError::Refused(status))?,
            )),
        };
        subscriptions.push(Subscription {
            status: status_text,
            until: Millis::from_u64(until),
            ended_at,
        });
    }
    Ok(BillingView { subscriptions })
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct PortalView {
    pub url: String,
}

#[must_use]
pub fn portal_request() -> Request {
    Request::new(Method::Post, "/v1/billing/portal".to_owned())
}

pub fn parse_portal(res: &Response) -> Result<PortalView, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let url = strict::string(&map, "url").ok_or(HostedError::Refused(status))?;
    if url.is_empty() {
        return Err(HostedError::Refused(status));
    }
    Ok(PortalView { url })
}

#[must_use]
pub fn signout_request() -> Request {
    Request::new(Method::Post, "/v1/auth/sign-out".to_owned())
}

#[must_use]
pub fn account_delete_request(auth_key: &AuthKey) -> Request {
    let mut map = serde_json::Map::new();
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(auth_key.expose())),
    );
    Request::new(Method::Post, "/v1/account/delete".to_owned()).json(json_body(map))
}

#[must_use]
pub fn vault_delete_request(vault: &str, auth_key: &AuthKey) -> Request {
    let mut map = serde_json::Map::new();
    map.insert(
        "authKey".to_owned(),
        serde_json::Value::from(to_b64url(auth_key.expose())),
    );
    Request::new(Method::Post, format!("/v1/vaults/{vault}/delete")).json(json_body(map))
}
