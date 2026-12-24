mod errors;
pub use errors::{
    BudgetScope, HistoryReserveResource, HostedError, QuotaKind, StopKind, is_success, map_error,
};
use errors::{map_error_with_current, parse_current};

pub mod account;
pub mod auth;
pub mod objects;
pub use objects::parse_stored;

use std::collections::BTreeMap;
use std::fmt;

use serde_json::value::RawValue;

use crate::crypto::encoding::from_b32;
use crate::crypto::multipart::{multipart_hash, part_hash};
use crate::hosted::objects::PART_SIZE;
use crate::model::{Cursor, Key, Millis, Version};
use crate::remote::{Body, Change, Current, Listed, Reply, WriteReceipt};
use crate::strict;

pub use crate::crypto::Platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
    Patch,
}

impl Method {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Patch => "PATCH",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum RequestBody {
    None,
    Json(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Request {
    method: Method,
    path: String,
    headers: Vec<(String, String)>,
    body: RequestBody,
}

impl Request {
    #[must_use]
    pub fn new(method: Method, path: String) -> Self {
        Self {
            method,
            path,
            headers: Vec::new(),
            body: RequestBody::None,
        }
    }

    #[must_use]
    pub fn header(mut self, name: &str, value: String) -> Self {
        self.headers.push((name.to_owned(), value));
        self
    }

    #[must_use]
    pub fn json(mut self, body: String) -> Self {
        self.body = RequestBody::Json(body);
        self
    }

    #[must_use]
    pub fn bytes(mut self, body: Vec<u8>) -> Self {
        self.body = RequestBody::Bytes(body);
        self
    }

    #[must_use]
    pub fn method(&self) -> Method {
        self.method
    }

    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    #[must_use]
    pub fn body(&self) -> &RequestBody {
        &self.body
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    #[must_use]
    pub fn new(status: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> Self {
        Self {
            status,
            headers,
            body,
        }
    }

    #[must_use]
    pub fn status(&self) -> u16 {
        self.status
    }

    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    pub fn zeroize_body(&mut self) {
        use zeroize::Zeroize as _;
        self.body.zeroize();
    }
}

pub(crate) fn json_body(map: serde_json::Map<String, serde_json::Value>) -> String {
    serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_default()
}

#[must_use]
pub fn kalem_client(version: &str, platform: Platform) -> String {
    format!("kalem/{version} ({})", platform.as_str())
}

#[must_use]
pub fn quote_etag(version: &Version) -> String {
    format!("\"{}\"", version.as_str())
}

#[must_use]
pub fn unquote_etag(value: &str) -> Option<Version> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    Version::from_wire(inner)
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

pub(crate) fn parse_hex256(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        out[i] = (hex_val(pair[0])? << 4) | hex_val(pair[1])?;
    }
    Some(out)
}

pub(crate) fn parse_id(text: &str) -> Option<String> {
    let bytes = from_b32(text)?;
    (bytes.len() == 16).then(|| text.to_owned())
}

pub(crate) fn parse_day(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    for &i in &[0, 1, 2, 3, 5, 6, 8, 9] {
        if !bytes[i].is_ascii_digit() {
            return None;
        }
    }
    Some(text.to_owned())
}

#[must_use]
pub fn retry_after(res: &Response) -> Option<u64> {
    let text = res.header("Retry-After")?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

pub(crate) fn object_info(map: &BTreeMap<String, Box<RawValue>>) -> Option<Listed> {
    decode_object_info(map, Key::parse)
}

fn inventory_object_info(map: &BTreeMap<String, Box<RawValue>>) -> Option<Listed> {
    decode_object_info(map, Key::parse_remote)
}

fn decode_object_info(
    map: &BTreeMap<String, Box<RawValue>>,
    parse_key: fn(&str) -> Option<Key>,
) -> Option<Listed> {
    let key = parse_key(&strict::string(map, "key")?)?;
    let version = Version::from_wire(&strict::string(map, "version")?)?;
    let size = strict::integer(map, "size")?;
    let hash_text = strict::string(map, "hash")?;
    let hash = parse_hex256(&hash_text)?;
    let parts = strict::integer(map, "parts")?;
    if parts == 0 || parts > u64::from(u32::MAX) {
        return None;
    }
    strict::integer(map, "modified")?;
    Some(Listed {
        key,
        version,
        size,
        hash: Some(hash),
        parts: parts as u32,
    })
}

pub fn parse_page(res: &Response) -> Result<Reply, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let raw_items = strict::array(&map, "items").ok_or(HostedError::Refused(status))?;
    let mut items = Vec::with_capacity(raw_items.len());
    for raw in &raw_items {
        let item = strict::object_raw(raw.get()).ok_or(HostedError::Refused(status))?;
        items.push(inventory_object_info(&item).ok_or(HostedError::Refused(status))?);
    }
    let next = match strict::raw(&map, "next") {
        None => return Err(HostedError::Refused(status)),
        Some("null") => None,
        Some(_) => {
            let text = strict::string(&map, "next").ok_or(HostedError::Refused(status))?;
            Some(Key::parse_remote(&text).ok_or(HostedError::Refused(status))?)
        }
    };
    let cursor = match strict::raw(&map, "cursor") {
        None => return Err(HostedError::Refused(status)),
        Some("null") => None,
        Some(_) => {
            let text = strict::string(&map, "cursor").ok_or(HostedError::Refused(status))?;
            Some(Cursor::new(text))
        }
    };
    Ok(Reply::Listed {
        items,
        next,
        cursor,
    })
}

fn parse_change(item: &BTreeMap<String, Box<RawValue>>) -> Option<Change> {
    if strict::raw(item, "gone") == Some("true") {
        let key = Key::parse_remote(&strict::string(item, "key")?)?;
        Version::from_wire(&strict::string(item, "version")?)?;
        return Some(Change::Gone(key));
    }
    inventory_object_info(item).map(Change::Now)
}

pub fn parse_changes(res: &Response) -> Result<Reply, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let raw_changes = strict::array(&map, "changes").ok_or(HostedError::Refused(status))?;
    let mut items = Vec::with_capacity(raw_changes.len());
    for raw in &raw_changes {
        let entry = strict::object_raw(raw.get()).ok_or(HostedError::Refused(status))?;
        items.push(parse_change(&entry).ok_or(HostedError::Refused(status))?);
    }
    let cursor_text = strict::string(&map, "cursor").ok_or(HostedError::Refused(status))?;
    let more = strict::boolean(&map, "more").ok_or(HostedError::Refused(status))?;
    Ok(Reply::Changes {
        items,
        cursor: Cursor::new(cursor_text),
        more,
    })
}

pub fn parse_completed(res: &Response) -> Result<Reply, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Unusable(status))?;
    let object = strict::object_field(&map, "object").ok_or(HostedError::Unusable(status))?;
    let listed = object_info(&object).ok_or(HostedError::Unusable(status))?;
    Ok(Reply::Stored {
        receipt: WriteReceipt::of(&listed),
        version: Some(listed.version),
    })
}

pub fn parse_object(res: &Response) -> Result<Reply, HostedError> {
    let status = res.status();
    let version = res
        .header("ETag")
        .and_then(unquote_etag)
        .ok_or(HostedError::Refused(status))?;
    let parts_text = res
        .header("Kalem-Parts")
        .ok_or(HostedError::Refused(status))?;
    let parts: u32 = parts_text
        .parse()
        .ok()
        .filter(|parts| *parts >= 1)
        .ok_or(HostedError::Refused(status))?;
    let hash_text = res
        .header("Kalem-Hash")
        .ok_or(HostedError::Refused(status))?;
    let want = parse_hex256(hash_text).ok_or(HostedError::Refused(status))?;
    if parts == 1 {
        if part_hash(res.body()) != want {
            return Err(HostedError::Refused(status));
        }
    } else {
        let slices: Vec<&[u8]> = res.body().chunks(PART_SIZE as usize).collect();
        if slices.len() != parts as usize {
            return Err(HostedError::Refused(status));
        }
        let digests: Vec<[u8; 32]> = slices.iter().map(|slice| part_hash(slice)).collect();
        if multipart_hash(&digests) != Some(want) {
            return Err(HostedError::Refused(status));
        }
    }
    Ok(Reply::Object {
        version,
        parts,
        body: Body::inline(res.body().to_vec()),
    })
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct RangePart {
    pub version: Version,
    pub total: u64,
    pub parts: u32,
    pub hash: [u8; 32],
    pub start: u64,
    pub end: u64,
    pub body: Body,
}

fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let range = value.strip_prefix("bytes ")?;
    let (span, total_text) = range.split_once('/')?;
    let (start_text, end_text) = span.split_once('-')?;
    let digits_only = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits_only(start_text) || !digits_only(end_text) || !digits_only(total_text) {
        return None;
    }
    let start: u64 = start_text.parse().ok()?;
    let end: u64 = end_text.parse().ok()?;
    let total: u64 = total_text.parse().ok()?;
    (start <= end && end < total).then_some((start, end, total))
}

pub fn parse_range(res: &Response) -> Result<RangePart, HostedError> {
    let status = res.status();
    let version = res
        .header("ETag")
        .and_then(unquote_etag)
        .ok_or(HostedError::Refused(status))?;
    let range_text = res
        .header("Content-Range")
        .ok_or(HostedError::Refused(status))?;
    let (start, end, total) =
        parse_content_range(range_text).ok_or(HostedError::Refused(status))?;
    let parts_text = res
        .header("Kalem-Parts")
        .ok_or(HostedError::Refused(status))?;
    let parts_digits = !parts_text.is_empty() && parts_text.bytes().all(|b| b.is_ascii_digit());
    if !parts_digits {
        return Err(HostedError::Refused(status));
    }
    let parts: u32 = parts_text
        .parse()
        .ok()
        .filter(|p| *p > 0)
        .ok_or(HostedError::Refused(status))?;
    let hash_text = res
        .header("Kalem-Hash")
        .ok_or(HostedError::Refused(status))?;
    let hash = parse_hex256(hash_text).ok_or(HostedError::Refused(status))?;
    if u64::try_from(res.body().len()).unwrap_or(u64::MAX) != end - start + 1 {
        return Err(HostedError::Refused(status));
    }
    Ok(RangePart {
        version,
        total,
        parts,
        hash,
        start,
        end,
        body: Body::inline(res.body().to_vec()),
    })
}

pub fn parse_empty(res: &Response) -> Result<(), HostedError> {
    if res.body().is_empty() {
        Ok(())
    } else {
        Err(HostedError::Refused(res.status()))
    }
}

pub fn parse_purge_on(res: &Response) -> Result<Millis, HostedError> {
    let status = res.status();
    let map = strict::object(res.body()).ok_or(HostedError::Refused(status))?;
    let purge_on = strict::integer(&map, "purgeOn").ok_or(HostedError::Refused(status))?;
    Ok(Millis::from_u64(purge_on))
}

#[cfg(test)]
mod tests;
