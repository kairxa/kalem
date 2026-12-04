use std::collections::BTreeMap;

use serde_json::value::RawValue;

use super::{
    HostedError, Method, RangePart, Request, Response, inventory_object_info, json_body, map_error,
    map_error_with_current, object_info, parse_changes, parse_completed, parse_current,
    parse_empty, parse_object, parse_page, parse_range, quote_etag,
};
use crate::crypto::Sealed;
use crate::crypto::multipart::{multipart_hash, part_hash};
use crate::model::{Cursor, Key, ProofEpoch};
use crate::remote::{Cond, Listed, Prefix, Reply, WriteReceipt};
use crate::strict;

pub const SINGLE_PUT_MAX: u64 = 67_108_864;

pub const PART_SIZE: u64 = 16_777_216;

pub const PAGE_LIMIT: u32 = 1_000;

pub const VAULT_EPOCH_HEADER: &str = "Kalem-Vault-Epoch";

#[must_use]
pub fn response_epoch(res: &Response) -> Option<ProofEpoch> {
    res.header(VAULT_EPOCH_HEADER).and_then(ProofEpoch::parse)
}

#[must_use]
pub fn with_write_epoch(req: Request, epoch: Option<&ProofEpoch>) -> Request {
    match epoch {
        Some(epoch) => req.header(VAULT_EPOCH_HEADER, epoch.as_str().to_owned()),
        None => req,
    }
}

fn encode_query(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

fn clamp_limit(limit: u32) -> u32 {
    limit.clamp(1, PAGE_LIMIT)
}

fn hex256(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

#[must_use]
pub fn list_request(vault: &str, prefix: Prefix, after: Option<&Key>, limit: u32) -> Request {
    let after = after.map_or_else(String::new, |key| {
        format!("after={}&", encode_query(key.as_str()))
    });
    let prefix = prefix_query(prefix);
    Request::new(
        Method::Get,
        format!(
            "/v1/vaults/{vault}/objects?{prefix}{after}limit={}",
            clamp_limit(limit)
        ),
    )
}

#[must_use]
pub fn changes_request(vault: &str, since: Option<&Cursor>, prefix: Prefix, limit: u32) -> Request {
    let since = since.map_or_else(String::new, |cursor| {
        format!("since={}&", encode_query(cursor.as_str()))
    });
    let prefix = prefix_query(prefix);
    Request::new(
        Method::Get,
        format!(
            "/v1/vaults/{vault}/changes?{since}{prefix}limit={}",
            clamp_limit(limit)
        ),
    )
}

fn prefix_query(prefix: Prefix) -> String {
    match prefix {
        Prefix::All => String::new(),
        prefix => format!("prefix={}&", encode_query(prefix.as_str())),
    }
}

#[must_use]
pub fn get_request(vault: &str, key: &Key) -> Request {
    Request::new(
        Method::Get,
        format!("/v1/vaults/{vault}/o/{}", key.as_str()),
    )
}

#[must_use]
pub fn put_request(vault: &str, key: &Key, cond: &Cond, body: &Sealed) -> Request {
    let req = Request::new(
        Method::Put,
        format!("/v1/vaults/{vault}/o/{}", key.as_str()),
    );
    let req = match cond {
        Cond::IfMatch(version) => req.header("If-Match", quote_etag(version)),
        Cond::IfNoneMatchAny => req.header("If-None-Match", "*".to_owned()),
    };
    req.header("Content-Length", body.bytes().len().to_string())
        .header("Kalem-Hash", hex256(body.sha256()))
        .bytes(body.bytes().to_vec())
}

#[must_use]
pub fn range_request(vault: &str, key: &Key, start: u64, end: u64) -> Request {
    get_request(vault, key).header("Range", format!("bytes={start}-{end}"))
}

#[must_use]
pub fn resume_request(vault: &str, key: &Key, from: u64) -> Request {
    get_request(vault, key).header("Range", format!("bytes={from}-"))
}

#[must_use]
pub fn upload_create_request(
    vault: &str,
    key: &Key,
    cond: &Cond,
    size: u64,
    parts: u32,
    hash: &[u8; 32],
) -> Request {
    let mut map = serde_json::Map::new();
    map.insert("key".to_owned(), serde_json::Value::from(key.as_str()));
    match cond {
        Cond::IfMatch(version) => {
            map.insert(
                "ifMatch".to_owned(),
                serde_json::Value::from(version.as_str()),
            );
        }
        Cond::IfNoneMatchAny => {
            map.insert("ifNoneMatch".to_owned(), serde_json::Value::from("*"));
        }
    }
    map.insert("size".to_owned(), serde_json::Value::from(size));
    map.insert(
        "parts".to_owned(),
        serde_json::Value::from(u64::from(parts)),
    );
    map.insert("hash".to_owned(), serde_json::Value::from(hex256(hash)));
    Request::new(Method::Post, format!("/v1/vaults/{vault}/uploads")).json(json_body(map))
}

#[must_use]
pub fn upload_part_request(
    vault: &str,
    upload: &str,
    n: u32,
    part: &[u8],
    hash: &[u8; 32],
) -> Request {
    Request::new(
        Method::Put,
        format!("/v1/vaults/{vault}/uploads/{upload}/{n}"),
    )
    .header("Content-Length", part.len().to_string())
    .header("Kalem-Hash", hex256(hash))
    .bytes(part.to_vec())
}

#[must_use]
pub fn upload_complete_request(vault: &str, upload: &str) -> Request {
    Request::new(
        Method::Post,
        format!("/v1/vaults/{vault}/uploads/{upload}/complete"),
    )
}

#[must_use]
pub fn upload_abort_request(vault: &str, upload: &str) -> Request {
    Request::new(
        Method::Delete,
        format!("/v1/vaults/{vault}/uploads/{upload}"),
    )
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct UploadCreated {
    pub upload: String,
    pub part_size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct PartStored {
    pub n: u32,
}

pub fn list_response(res: &Response) -> Result<Reply, HostedError> {
    if res.status() == 200 {
        parse_page(res)
    } else {
        Err(map_error(res).for_objects())
    }
}

pub fn changes_response(res: &Response) -> Result<Reply, HostedError> {
    if res.status() == 200 {
        parse_changes(res)
    } else {
        Err(map_error(res).for_objects())
    }
}

pub fn get_response(res: &Response) -> Result<Reply, HostedError> {
    match res.status() {
        200 => parse_object(res),
        304 => Err(HostedError::Unusable(304)),
        _ => Err(map_error(res).for_objects()),
    }
}

pub fn parse_stored(res: &Response) -> Result<Reply, HostedError> {
    parse_stored_with(res, object_info)
}

fn parse_stored_with(
    res: &Response,
    decode: impl FnOnce(&BTreeMap<String, Box<RawValue>>) -> Option<Listed>,
) -> Result<Reply, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Unusable(status))?;
    let object = strict::object_field(&map, "object").ok_or(HostedError::Unusable(status))?;
    let listed = decode(&object).ok_or(HostedError::Unusable(status))?;
    if listed.parts != 1 {
        return Err(HostedError::Unusable(status));
    }
    Ok(Reply::Stored {
        receipt: WriteReceipt::of(&listed),
        version: Some(listed.version),
    })
}

pub fn put_response(res: &Response) -> Result<Reply, HostedError> {
    if matches!(res.status(), 200 | 201) {
        return parse_stored(res);
    }
    put_refusal(map_error(res))
}

pub fn history_append_response(res: &Response, key: &Key) -> Result<Reply, HostedError> {
    let decode = |row: &_| inventory_object_info(row).filter(|row| &row.key == key);
    match res.status() {
        201 => parse_stored_with(res, decode),
        200 => Err(HostedError::Refused(200)),
        _ => put_refusal(map_error_with_current(res, |map| {
            parse_current(map, decode)
        })),
    }
}

fn put_refusal(error: HostedError) -> Result<Reply, HostedError> {
    match error.for_objects() {
        HostedError::Precondition { current } => Ok(Reply::Precondition { current }),
        other => Err(other),
    }
}

pub fn range_response(res: &Response) -> Result<RangePart, HostedError> {
    if res.status() == 206 {
        parse_range(res)
    } else {
        Err(map_error(res).for_objects())
    }
}

pub fn upload_create_response(res: &Response) -> Result<UploadCreated, HostedError> {
    if res.status() != 201 {
        return Err(map_error(res).for_objects());
    }
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let upload = strict::string(&map, "upload").ok_or(HostedError::Refused(status))?;
    if upload.is_empty() {
        return Err(HostedError::Refused(status));
    }
    let part_size = strict::integer(&map, "partSize").ok_or(HostedError::Refused(status))?;
    if part_size == 0 {
        return Err(HostedError::Refused(status));
    }
    Ok(UploadCreated { upload, part_size })
}

pub fn upload_part_response(res: &Response, want_n: u32) -> Result<PartStored, HostedError> {
    if res.status() != 200 {
        return Err(map_error(res).for_objects());
    }
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let n = strict::integer(&map, "n").ok_or(HostedError::Refused(status))?;
    if n == 0 || n > u64::from(u32::MAX) || n != u64::from(want_n) {
        return Err(HostedError::Refused(status));
    }
    Ok(PartStored { n: want_n })
}

pub fn upload_complete_response(res: &Response) -> Result<Reply, HostedError> {
    if matches!(res.status(), 200 | 201) {
        return parse_completed(res);
    }
    match map_error(res).for_objects() {
        HostedError::Precondition { current } => Ok(Reply::Precondition { current }),
        other => Err(other),
    }
}

pub fn upload_abort_response(res: &Response) -> Result<(), HostedError> {
    if res.status() == 204 {
        parse_empty(res)
    } else {
        Err(map_error(res).for_objects())
    }
}

#[must_use]
pub fn part_count(size: u64, part_size: u64) -> Option<u32> {
    if size == 0 || part_size == 0 {
        return None;
    }
    u32::try_from(size.div_ceil(part_size)).ok()
}

#[must_use]
pub fn slice_parts(bytes: &[u8], part_size: usize) -> Option<Vec<&[u8]>> {
    if bytes.is_empty() || part_size == 0 {
        return None;
    }
    Some(bytes.chunks(part_size).collect())
}

#[must_use]
pub fn parts_hash(parts: &[&[u8]]) -> Option<[u8; 32]> {
    let digests: Vec<[u8; 32]> = parts.iter().map(|part| part_hash(part)).collect();
    multipart_hash(&digests)
}

#[cfg(test)]
mod tests;
