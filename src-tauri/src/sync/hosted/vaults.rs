use serde::Deserializer;
use serde::de::{self, MapAccess, Visitor};
use serde_json::value::RawValue;

use super::*;

const VAULTS_LIMIT: usize = 1_000;

#[must_use]
pub fn vault_create_request(rpid: &str, project_claim: Option<&str>) -> Request {
    let req = Request::new(Method::Put, format!("/v1/vaults/{rpid}"))
        .header("If-None-Match", "*".to_owned());
    match project_claim {
        Some(claim) => req.header("Kalem-Project-Claim", claim.to_owned()),
        None => req,
    }
}

fn vaults_request(etag: Option<&str>) -> Request {
    let req = Request::new(Method::Get, format!("/v1/vaults?limit={VAULTS_LIMIT}"));
    if let Some(etag) = etag {
        req.header("If-None-Match", etag.to_owned())
    } else {
        req
    }
}

#[must_use]
pub fn kproject_put_request(vault: &str, cond: &Cond, body: &Sealed) -> Request {
    project_seal_request(vault, cond, body.bytes(), body.sha256())
}

pub(in crate::sync) fn project_seal_request(
    vault: &str,
    cond: &Cond,
    bytes: &[u8],
    hash: &[u8; 32],
) -> Request {
    let req = Request::new(Method::Put, format!("/v1/vaults/{vault}/o/k/project"));
    let req = match cond {
        Cond::IfMatch(version) => req.header("If-Match", quote_etag(version)),
        Cond::IfNoneMatchAny => req.header("If-None-Match", "*".to_owned()),
    };
    req.header("Content-Length", bytes.len().to_string())
        .header("Kalem-Hash", hex256(hash))
        .bytes(bytes.to_vec())
}

#[must_use]
pub fn kproject_get_request(vault: &str) -> Request {
    Request::new(Method::Get, format!("/v1/vaults/{vault}/o/k/project"))
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct VaultRow {
    pub id: String,
    pub bytes: u64,
    pub objects: u64,
    pub created_day: String,
    pub cursor: String,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct VaultsPage {
    pub vaults: Vec<VaultRow>,
    pub etag: Option<String>,
}

struct VaultObject(std::collections::BTreeMap<String, Box<RawValue>>);

impl<'de> serde::Deserialize<'de> for VaultObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Members;

        impl<'de> Visitor<'de> for Members {
            type Value = VaultObject;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a vault inventory object with unique members")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<VaultObject, A::Error> {
                let mut fields = std::collections::BTreeMap::new();
                while let Some((name, value)) = map.next_entry()? {
                    if fields.insert(name, value).is_some() {
                        return Err(de::Error::custom("repeated vault inventory member"));
                    }
                }
                Ok(VaultObject(fields))
            }
        }

        deserializer.deserialize_map(Members)
    }
}

fn read_vault_row(VaultObject(row): VaultObject) -> Option<VaultRow> {
    use kalem_sync_engine::crypto::strict::{raw, string};
    Some(VaultRow {
        id: check_id(&string(&row, "id")?)?,
        bytes: serde_json::from_str(raw(&row, "bytes")?).ok()?,
        objects: serde_json::from_str(raw(&row, "objects")?).ok()?,
        created_day: check_day(&string(&row, "createdDay")?)?,
        cursor: check_cursor(&string(&row, "cursor")?)?,
    })
}

fn parse_vaults(res: &Response) -> Result<VaultsPage, HostedError> {
    let status = res.status();
    let refused = || HostedError::Refused(status);
    use kalem_sync_engine::crypto::strict::raw;
    let VaultObject(map) = serde_json::from_slice(res.body()).map_err(|_| refused())?;
    if raw(&map, "next") != Some("null") {
        return Err(refused());
    }
    let rows: Vec<VaultObject> =
        serde_json::from_str(raw(&map, "vaults").ok_or_else(refused)?).map_err(|_| refused())?;
    if rows.len() > VAULTS_LIMIT {
        return Err(refused());
    }
    let vaults: Vec<_> = rows
        .into_iter()
        .map(read_vault_row)
        .collect::<Option<_>>()
        .ok_or_else(refused)?;
    if vaults.windows(2).any(|pair| pair[0].id >= pair[1].id) {
        return Err(refused());
    }
    let etag = res.header("ETag").map(str::to_owned);
    Ok(VaultsPage { vaults, etag })
}

pub enum VaultDeleteOut {
    PurgeOn(Millis),
    Gone,
    BadCredentials,
}

pub enum KProjectWrite {
    Created,
    Clash(Current),
}

pub enum VaultsOut {
    Page(VaultsPage),
    NotModified,
}

#[cfg(test)]
pub fn vault_create(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    rpid: &str,
    regen: &dyn Fn() -> String,
) -> Result<String, FlowError> {
    vault_create_proven(http, gov, now, token, rpid, regen).map(|(id, _)| id)
}

pub(in crate::sync) enum VaultCreateOut {
    Created(ProofEpoch),
    IdClash,
    ProjectClaimed(String),
}

fn parse_claimed_vault(body: &[u8]) -> Option<String> {
    use kalem_sync_engine::crypto::strict::string;
    let VaultObject(map) = serde_json::from_slice(body).ok()?;
    check_id(&string(&map, "vault")?)
}

#[cfg(test)]
pub(in crate::sync) fn vault_create_proven(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    rpid: &str,
    regen: &dyn Fn() -> String,
) -> Result<(String, ProofEpoch), FlowError> {
    match vault_create_once(http, gov, now, token, rpid, None)? {
        VaultCreateOut::Created(epoch) => return Ok((rpid.to_owned(), epoch)),
        VaultCreateOut::IdClash => {}
        VaultCreateOut::ProjectClaimed(_) => {
            return Err(log_failure(
                "vault-create",
                FlowError::Failed { status: Some(409) },
            ));
        }
    }
    let fresh = regen();
    match vault_create_once(http, gov, now, token, &fresh, None)? {
        VaultCreateOut::Created(epoch) => Ok((fresh, epoch)),
        VaultCreateOut::IdClash => Err(log_failure("vault-create", FlowError::Clash)),
        VaultCreateOut::ProjectClaimed(_) => Err(log_failure(
            "vault-create",
            FlowError::Failed { status: Some(409) },
        )),
    }
}

pub(in crate::sync) fn vault_create_once(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    rpid: &str,
    project_claim: Option<&str>,
) -> Result<VaultCreateOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::VaultCreate,
            &vault_create_request(rpid, project_claim),
            Some(token),
        )
        .map_err(|error| log_failure("vault-create", error.into()))?;
    if res.status() == 201 {
        return response_epoch(&res)
            .map(VaultCreateOut::Created)
            .ok_or_else(|| log_failure("vault-create", FlowError::Failed { status: Some(201) }));
    }
    match map_error(&res) {
        HostedError::Precondition { .. } => Ok(VaultCreateOut::IdClash),
        HostedError::Flow {
            status: 409,
            code,
            body,
        } if code == "project_claimed" => parse_claimed_vault(&body)
            .map(VaultCreateOut::ProjectClaimed)
            .ok_or_else(|| log_failure("vault-create", FlowError::Failed { status: Some(409) })),
        HostedError::Quota(QuotaKind::Vaults) => {
            Err(log_failure("vault-create", FlowError::QuotaVaults))
        }
        other => Err(log_failure(
            "vault-create",
            flow_error_of(other, res.status()),
        )),
    }
}

pub(in crate::sync) fn prove_empty_vault(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    rpid: &str,
) -> Result<bool, FlowError> {
    use kalem_sync_engine::remote::Prefix;

    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &list_request(rpid, Prefix::All, None, 1),
            Some(token),
        )
        .map_err(|error| log_failure("vault-proof", error.into()))?;
    match list_response(&res) {
        Ok(Reply::Listed {
            items,
            next,
            cursor: Some(_),
        }) if response_epoch(&res).is_some() => Ok(items.is_empty() && next.is_none()),
        Ok(_) => Err(log_failure(
            "vault-proof",
            FlowError::Failed {
                status: Some(res.status()),
            },
        )),
        Err(error) => Err(log_failure(
            "vault-proof",
            flow_error_of(error, res.status()),
        )),
    }
}

pub fn vault_delete(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    vault: &str,
    auth_key: &AuthKey,
) -> Result<VaultDeleteOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &vault_delete_request(vault, auth_key),
            Some(token),
        )
        .map_err(|error| log_failure("vault-delete", error.into()))?;
    if res.status() == 404 {
        return Ok(VaultDeleteOut::Gone);
    }
    if res.status() == 202 {
        let purge_on = parse_purge_on(&res)
            .map_err(|_| log_failure("vault-delete", FlowError::Failed { status: Some(202) }))?;
        return Ok(VaultDeleteOut::PurgeOn(purge_on));
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "bad_credentials" => Ok(VaultDeleteOut::BadCredentials),
        other => Err(log_failure(
            "vault-delete",
            flow_error_of(other, res.status()),
        )),
    }
}

pub fn vaults_list(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<Vec<VaultRow>, FlowError> {
    let res = http
        .call(
            gov,
            http.completion(now),
            AccountCall::Token,
            &vaults_request(None),
            Some(token),
        )
        .map_err(|error| log_failure("vaults", error.into()))?;
    if res.status() == 200 {
        return parse_vaults(&res)
            .map(|page| page.vaults)
            .map_err(|_| log_failure("vaults", FlowError::Failed { status: Some(200) }));
    }
    Err(log_failure(
        "vaults",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn vaults_poll(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    etag: Option<&str>,
) -> Result<VaultsOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Poll,
            &vaults_request(etag),
            Some(token),
        )
        .map_err(|error| log_failure("vaults-poll", error.into()))?;
    if res.status() == 304 && etag.is_some() {
        return Ok(VaultsOut::NotModified);
    }
    if res.status() == 200 {
        let page = parse_vaults(&res)
            .map_err(|_| log_failure("vaults-poll", FlowError::Failed { status: Some(200) }))?;
        return Ok(VaultsOut::Page(page));
    }
    Err(log_failure(
        "vaults-poll",
        flow_error_of(map_error(&res), res.status()),
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn write_kproject(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    vault: &str,
    token: &str,
    account: &AccountKey,
    meta: &ProjectMeta,
    cond: &Cond,
) -> Result<KProjectWrite, FlowError> {
    let sealed = seal_project(account, vault, meta)
        .map_err(|_| log_failure("kproject-write", FlowError::Failed { status: None }))?;
    put_kproject(
        http,
        gov,
        now,
        token,
        &kproject_put_request(vault, cond, &sealed),
    )
}

pub(in crate::sync) fn put_kproject(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    request: &Request,
) -> Result<KProjectWrite, FlowError> {
    let res = http
        .call(gov, now, AccountCall::Token, request, Some(token))
        .map_err(|error| log_failure("kproject-write", error.into()))?;
    if matches!(res.status(), 200 | 201) {
        return if kproject_stored(&res) {
            Ok(KProjectWrite::Created)
        } else {
            Err(log_failure(
                "kproject-write",
                FlowError::Failed {
                    status: Some(res.status()),
                },
            ))
        };
    }
    if res.status() == 412 {
        return match map_error(&res) {
            HostedError::Precondition { current } => Ok(KProjectWrite::Clash(current)),
            other => Err(log_failure(
                "kproject-write",
                flow_error_of(other, res.status()),
            )),
        };
    }
    Err(log_failure(
        "kproject-write",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn read_kproject(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    vault: &str,
    token: &str,
    account: &AccountKey,
) -> Result<Option<ProjectMeta>, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &kproject_get_request(vault),
            Some(token),
        )
        .map_err(|error| log_failure("kproject-read", error.into()))?;
    if res.status() == 404 {
        return Ok(None);
    }
    if res.status() == 200 {
        let object = parse_object(&res)
            .map_err(|_| log_failure("kproject-read", FlowError::Failed { status: Some(200) }))?;
        let Reply::Object { body, .. } = object else {
            return Err(log_failure(
                "kproject-read",
                FlowError::Failed { status: Some(200) },
            ));
        };
        return match open_project(account, vault, body.bytes()) {
            Ok(meta) => Ok(Some(meta)),
            Err(Refusal::Newer) => Err(log_failure("kproject-read", FlowError::UpdateKalem)),
            Err(Refusal::Invalid) => Err(log_failure(
                "kproject-read",
                FlowError::Failed { status: Some(200) },
            )),
        };
    }
    Err(log_failure(
        "kproject-read",
        flow_error_of(map_error(&res), res.status()),
    ))
}

#[cfg(test)]
pub fn discover_vault(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    account: &AccountKey,
    project_id: &str,
) -> Result<Option<String>, FlowError> {
    let reader = ProjectReader {
        http,
        gov,
        now,
        token,
        key: account,
        cache: None,
    };
    Ok(KProjectScan::default()
        .find(&reader, project_id, None)?
        .map(|(rpid, _)| rpid))
}
