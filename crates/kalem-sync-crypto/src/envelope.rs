use std::fmt;

use std::collections::BTreeSet;

use chacha20poly1305::aead::{Aead, AeadInOut, KeyInit, Payload, Tag};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use serde::de::{
    Deserialize, DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor,
};
use serde_json::value::RawValue;
use zeroize::Zeroizing;

use super::secret::random_array;

pub const MAGIC: &[u8; 4] = b"KSY1";
pub const VERSION: u8 = 1;
pub const CHUNK_LOG2: u8 = 16;
pub const CHUNK: usize = 1 << 16;
pub const TAG_LEN: usize = 16;
pub const HEADER_LEN: usize = 25;
pub const SEALED_CHUNK: usize = CHUNK + TAG_LEN;
pub const META_MAX: usize = 65_536;
pub const DOMAIN: &str = "kalem-sync/v1";
pub const PREFIX_LEN: usize = 19;
const MAX_CHUNKS: u64 = 1 << 32;

#[derive(Clone, PartialEq, Eq)]
pub struct Context {
    pub purpose: String,
    pub scope: String,
    pub key_string: String,
}

impl Context {
    fn meta_version(&self) -> u64 {
        if self.purpose == "hist" { 2 } else { 1 }
    }

    #[must_use]
    pub fn new(purpose: &str, scope: &str, key_string: &str) -> Self {
        Self {
            purpose: purpose.to_owned(),
            scope: scope.to_owned(),
            key_string: key_string.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealError {
    PurposeTooLong,
    ScopeTooLong,
    KeyTooLong,
    MetaTooLong,
    MetaJson,
    MetaV,
    TooManyChunks,
    Random,
    EmptyP,
    Cipher,
}

impl fmt::Display for SealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PurposeTooLong => write!(f, "purpose over 255 bytes"),
            Self::ScopeTooLong => write!(f, "scope over 65535 bytes"),
            Self::KeyTooLong => write!(f, "key string over 65535 bytes"),
            Self::MetaTooLong => write!(f, "meta over 65536 bytes"),
            Self::MetaJson => write!(f, "meta is not a JSON object"),
            Self::MetaV => write!(f, "meta.v is unsupported"),
            Self::TooManyChunks => write!(f, "too many chunks"),
            Self::Random => write!(f, "the OS gave no randomness"),
            Self::EmptyP => write!(f, "P is empty"),
            Self::Cipher => write!(f, "the cipher refused a chunk"),
        }
    }
}

impl std::error::Error for SealError {}

#[must_use]
pub fn header(prefix: &[u8; PREFIX_LEN]) -> [u8; HEADER_LEN] {
    let mut out = [0u8; HEADER_LEN];
    out[..4].copy_from_slice(MAGIC);
    out[4] = VERSION;
    out[5] = CHUNK_LOG2;
    out[6..].copy_from_slice(prefix);
    out
}

pub fn aad(header: &[u8; HEADER_LEN], ctx: &Context) -> Result<Vec<u8>, SealError> {
    if ctx.purpose.len() > 0xff {
        return Err(SealError::PurposeTooLong);
    }
    if ctx.scope.len() > 0xffff {
        return Err(SealError::ScopeTooLong);
    }
    if ctx.key_string.len() > 0xffff {
        return Err(SealError::KeyTooLong);
    }
    let mut out = Vec::with_capacity(
        HEADER_LEN
            + DOMAIN.len()
            + 1
            + ctx.purpose.len()
            + 2
            + ctx.scope.len()
            + 2
            + ctx.key_string.len(),
    );
    out.extend_from_slice(header);
    out.extend_from_slice(DOMAIN.as_bytes());
    out.push(ctx.purpose.len() as u8);
    out.extend_from_slice(ctx.purpose.as_bytes());
    out.extend_from_slice(&(ctx.scope.len() as u16).to_be_bytes());
    out.extend_from_slice(ctx.scope.as_bytes());
    out.extend_from_slice(&(ctx.key_string.len() as u16).to_be_bytes());
    out.extend_from_slice(ctx.key_string.as_bytes());
    Ok(out)
}

fn nonce(prefix: &[u8; PREFIX_LEN], i: u32, last: bool) -> [u8; 24] {
    let mut out = [0u8; 24];
    out[..PREFIX_LEN].copy_from_slice(prefix);
    out[PREFIX_LEN..PREFIX_LEN + 4].copy_from_slice(&i.to_be_bytes());
    out[PREFIX_LEN + 4] = u8::from(last);
    out
}

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    let array: Key = (*key).into();
    XChaCha20Poly1305::new(&array)
}

#[must_use]
pub fn sealed_len(meta_len: usize, payload_len: usize) -> Option<usize> {
    if meta_len > META_MAX {
        return None;
    }
    sealed_p_len(4usize.checked_add(meta_len)?.checked_add(payload_len)?)
}

fn sealed_p_len(plaintext_len: usize) -> Option<usize> {
    let chunks = plaintext_len.div_ceil(CHUNK);
    if u64::try_from(chunks).ok()? > MAX_CHUNKS {
        return None;
    }
    HEADER_LEN
        .checked_add(plaintext_len)?
        .checked_add(chunks.checked_mul(TAG_LEN)?)
}

fn seal_p_inner(
    key: &[u8; 32],
    prefix: &[u8; PREFIX_LEN],
    ctx: &Context,
    p: &[u8],
) -> Result<Vec<u8>, SealError> {
    if p.is_empty() {
        return Err(SealError::EmptyP);
    }
    let chunks = p.len().div_ceil(CHUNK);
    let len = sealed_p_len(p.len()).ok_or(SealError::TooManyChunks)?;
    let hdr = header(prefix);
    let ad = aad(&hdr, ctx)?;
    let cipher = cipher(key);
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&hdr);
    for (i, chunk) in p.chunks(CHUNK).enumerate() {
        let last = i + 1 == chunks;
        let array: XNonce = nonce(prefix, i as u32, last).into();
        let sealed = cipher
            .encrypt(
                &array,
                Payload {
                    msg: chunk,
                    aad: &ad,
                },
            )
            .map_err(|_| SealError::Cipher)?;
        out.extend_from_slice(&sealed);
    }
    Ok(out)
}

#[cfg(any(test, feature = "vectors", feature = "sim"))]
pub fn seal_p(
    key: &[u8; 32],
    prefix: &[u8; PREFIX_LEN],
    ctx: &Context,
    p: &[u8],
) -> Result<Vec<u8>, SealError> {
    seal_p_inner(key, prefix, ctx, p)
}

fn seal_inner(
    key: &[u8; 32],
    prefix: &[u8; PREFIX_LEN],
    ctx: &Context,
    meta: &[u8],
    payload: &[u8],
) -> Result<Vec<u8>, SealError> {
    if meta.len() > META_MAX {
        return Err(SealError::MetaTooLong);
    }
    check_meta(meta, ctx.meta_version()).map_err(|invalid| match invalid {
        MetaInvalid::Json => SealError::MetaJson,
        MetaInvalid::V | MetaInvalid::Newer => SealError::MetaV,
    })?;
    let mut p: Zeroizing<Vec<u8>> =
        Zeroizing::new(Vec::with_capacity(4 + meta.len() + payload.len()));
    p.extend_from_slice(&(meta.len() as u32).to_be_bytes());
    p.extend_from_slice(meta);
    p.extend_from_slice(payload);
    seal_p_inner(key, prefix, ctx, &p)
}

#[cfg(feature = "vectors")]
pub fn seal_with_prefix(
    key: &[u8; 32],
    prefix: &[u8; PREFIX_LEN],
    ctx: &Context,
    meta: &[u8],
    payload: &[u8],
) -> Result<Vec<u8>, SealError> {
    seal_inner(key, prefix, ctx, meta, payload)
}

pub fn seal(
    key: &[u8; 32],
    ctx: &Context,
    meta: &[u8],
    payload: &[u8],
) -> Result<Vec<u8>, SealError> {
    let prefix = random_array().map_err(|_| SealError::Random)?;
    seal_inner(key, &prefix, ctx, meta, payload)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenReason {
    Truncated,
    Magic,
    Version,
    ChunkLog2,
    TooManyChunks,
    Tag,
    MetaLength,
    MetaJson,
    MetaV,
}

impl fmt::Display for OpenReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated"),
            Self::Magic => write!(f, "bad magic"),
            Self::Version => write!(f, "unknown version"),
            Self::ChunkLog2 => write!(f, "bad chunk_log2"),
            Self::TooManyChunks => write!(f, "too many chunks"),
            Self::Tag => write!(f, "tag failure"),
            Self::MetaLength => write!(f, "bad meta length"),
            Self::MetaJson => write!(f, "meta is not a JSON object"),
            Self::MetaV => write!(f, "meta.v is unsupported"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenError {
    pub reason: OpenReason,
    pub chunk: Option<u32>,
    pub newer: bool,
}

impl OpenError {
    fn reason(reason: OpenReason) -> Self {
        Self {
            reason,
            chunk: None,
            newer: false,
        }
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.chunk {
            Some(i) => write!(f, "{} at chunk {i}", self.reason),
            None => write!(f, "{}", self.reason),
        }
    }
}

impl std::error::Error for OpenError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MetaInvalid {
    Json,
    V,
    Newer,
}

const META_DEPTH_MAX: u32 = 32;

fn key_hash(key: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[derive(Clone, Copy)]
struct KeySeed(JsonMode);

struct KeyValue(u128, bool, bool);

impl<'de> DeserializeSeed<'de> for KeySeed {
    type Value = KeyValue;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<KeyValue, D::Error> {
        d.deserialize_str(KeyVisitor(self.0))
    }
}

struct KeyVisitor(JsonMode);

impl Visitor<'_> for KeyVisitor {
    type Value = KeyValue;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object key")
    }

    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<KeyValue, E> {
        let hash = if self.0 == JsonMode::Meta {
            u128::from(key_hash(v))
        } else {
            let bytes = blake3::hash(v.as_bytes());
            u128::from_le_bytes(bytes.as_bytes()[..16].try_into().expect("16 bytes"))
        };
        Ok(KeyValue(hash, v == "v", v == "files"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JsonMode {
    Meta,
    History,
    HistoryFiles(usize),
}

#[derive(Clone, Copy)]
struct ValueSeed {
    depth: u32,
    mode: JsonMode,
}

impl<'de> DeserializeSeed<'de> for ValueSeed {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(ValueVisitor(self))
    }
}

struct ValueVisitor(ValueSeed);

fn visit_validated_seq<'de, A: SeqAccess<'de>>(
    seq: &mut A,
    child: ValueSeed,
) -> Result<(), A::Error> {
    while seq.next_element_seed(child)?.is_some() {}
    Ok(())
}

fn visit_validated_map<'de, A: MapAccess<'de>>(
    map: &mut A,
    seed: ValueSeed,
) -> Result<(), A::Error> {
    let mut seen = BTreeSet::new();
    let child = ValueSeed {
        depth: seed.depth,
        mode: match seed.mode {
            JsonMode::HistoryFiles(_) => JsonMode::History,
            mode => mode,
        },
    };
    while let Some(KeyValue(hash, _, _)) = map.next_key_seed(KeySeed(child.mode))? {
        if matches!(seed.mode, JsonMode::HistoryFiles(limit) if seen.len() >= limit) {
            return Err(A::Error::custom("too many archive rows"));
        }
        if !seen.insert(hash) {
            return Err(A::Error::custom("duplicate key"));
        }
        map.next_value_seed(child)?;
    }
    Ok(())
}

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_u64<E: serde::de::Error>(self, _v: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E: serde::de::Error>(self, _v: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E: serde::de::Error>(self, _v: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_bool<E: serde::de::Error>(self, _v: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E: serde::de::Error>(self, _v: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_none<E: serde::de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        if self.0.depth > META_DEPTH_MAX {
            return Err(A::Error::custom("nesting deeper than 32"));
        }
        visit_validated_seq(
            &mut seq,
            ValueSeed {
                depth: self.0.depth + 1,
                mode: self.0.mode,
            },
        )
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        if self.0.depth > META_DEPTH_MAX {
            return Err(A::Error::custom("nesting deeper than 32"));
        }
        visit_validated_map(
            &mut map,
            ValueSeed {
                depth: self.0.depth + 1,
                mode: self.0.mode,
            },
        )
    }
}

#[derive(Clone, Copy)]
struct VSeed {
    depth: u32,
}

impl<'de> DeserializeSeed<'de> for VSeed {
    type Value = Option<u64>;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Option<u64>, D::Error> {
        let raw = Box::<RawValue>::deserialize(d)?;
        let mut inner = serde_json::Deserializer::from_str(raw.get());
        ValueSeed {
            depth: self.depth,
            mode: JsonMode::Meta,
        }
        .deserialize(&mut inner)
        .map_err(|_| D::Error::custom("v is not I-JSON"))?;
        inner
            .end()
            .map_err(|_| D::Error::custom("v is not I-JSON"))?;
        let token = raw.get();
        Ok(crate::strict::integer_raw(token).filter(|&value| value != 0))
    }
}

struct MetaVersion(Option<u64>);

struct TopSeed(Option<usize>);

impl<'de> DeserializeSeed<'de> for TopSeed {
    type Value = MetaVersion;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<MetaVersion, D::Error> {
        d.deserialize_map(TopVisitor(self.0))
    }
}

struct TopVisitor(Option<usize>);

impl<'de> Visitor<'de> for TopVisitor {
    type Value = MetaVersion;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<MetaVersion, A::Error> {
        let mut seen = BTreeSet::new();
        let mut v = None;
        let mode = if self.0.is_some() {
            JsonMode::History
        } else {
            JsonMode::Meta
        };
        while let Some(KeyValue(hash, is_v, files)) = map.next_key_seed(KeySeed(mode))? {
            if !seen.insert(hash) {
                return Err(A::Error::custom("duplicate key"));
            }
            if is_v && self.0.is_none() {
                v = map.next_value_seed(VSeed { depth: 2 })?;
            } else {
                let mode = self
                    .0
                    .filter(|_| files)
                    .map_or(mode, JsonMode::HistoryFiles);
                map.next_value_seed(ValueSeed { depth: 2, mode })?;
            }
        }
        Ok(MetaVersion(v))
    }
}

fn check_meta(meta: &[u8], supported: u64) -> Result<(), MetaInvalid> {
    match ijson_object_version(meta, None)?.0 {
        Some(found) if found == supported => Ok(()),
        Some(found) if found > supported => Err(MetaInvalid::Newer),
        _ => Err(MetaInvalid::V),
    }
}

fn ijson_object_version(
    bytes: &[u8],
    archive_limit: Option<usize>,
) -> Result<MetaVersion, MetaInvalid> {
    if bytes.starts_with(b"\xef\xbb\xbf") {
        return Err(MetaInvalid::Json);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MetaInvalid::Json)?;
    let mut de = serde_json::Deserializer::from_str(text);
    let version: MetaVersion = TopSeed(archive_limit)
        .deserialize(&mut de)
        .map_err(|_| MetaInvalid::Json)?;
    de.end().map_err(|_| MetaInvalid::Json)?;
    Ok(version)
}

#[doc(hidden)]
pub fn is_history_ijson(bytes: &[u8], archive_limit: usize) -> bool {
    ijson_object_version(bytes, Some(archive_limit)).is_ok()
}

#[doc = "```compile_fail\n# use kalem_sync_crypto::envelope::Opened;\n# use zeroize::Zeroizing;\nfn needs_clone<T: Clone>(_: T) {}\nlet opened = Opened {\n    meta: Zeroizing::new(vec![1]),\n    payload: Zeroizing::new(vec![2]),\n};\nneeds_clone(opened);\n```"]
#[derive(PartialEq, Eq)]
pub struct Opened {
    pub meta: Zeroizing<Vec<u8>>,
    pub payload: Zeroizing<Vec<u8>>,
}

pub fn open(object: &[u8], key: &[u8; 32], ctx: &Context) -> Result<Opened, OpenError> {
    if object.len() < HEADER_LEN {
        return Err(OpenError::reason(OpenReason::Truncated));
    }
    if object[..4] != *MAGIC {
        return Err(OpenError::reason(OpenReason::Magic));
    }
    if object[4] != VERSION {
        return Err(OpenError::reason(OpenReason::Version));
    }
    if object[5] != CHUNK_LOG2 {
        return Err(OpenError::reason(OpenReason::ChunkLog2));
    }
    let mut hdr = [0u8; HEADER_LEN];
    hdr.copy_from_slice(&object[..HEADER_LEN]);
    let mut prefix = [0u8; PREFIX_LEN];
    prefix.copy_from_slice(&object[6..HEADER_LEN]);
    let body = &object[HEADER_LEN..];
    let chunks = body.len().div_ceil(SEALED_CHUNK);
    if chunks == 0 || body.len() - (chunks - 1) * SEALED_CHUNK < TAG_LEN + 1 {
        return Err(OpenError::reason(OpenReason::Truncated));
    }
    if u64::try_from(chunks).is_ok_and(|n| n > MAX_CHUNKS) {
        return Err(OpenError::reason(OpenReason::TooManyChunks));
    }
    let ad = aad(&hdr, ctx).map_err(|_| OpenError {
        reason: OpenReason::Tag,
        chunk: None,
        newer: false,
    })?;
    let cipher = cipher(key);
    let mut p: Zeroizing<Vec<u8>> = Zeroizing::new(body.to_vec());
    let mut r = 0usize;
    let mut w = 0usize;
    for i in 0..chunks {
        let sealed_len = (body.len() - r).min(SEALED_CHUNK);
        let last = i + 1 == chunks;
        let array: XNonce = nonce(&prefix, i as u32, last).into();
        let msg_len = sealed_len - TAG_LEN;
        {
            let buf: &mut [u8] = &mut p;
            let (msg, tag_bytes) = buf[r..r + sealed_len].split_at_mut(msg_len);
            let tag = Tag::<XChaCha20Poly1305>::try_from(&*tag_bytes).map_err(|_| OpenError {
                reason: OpenReason::Tag,
                chunk: Some(i as u32),
                newer: false,
            })?;
            cipher
                .decrypt_inout_detached(&array, &ad, msg.into(), &tag)
                .map_err(|_| OpenError {
                    reason: OpenReason::Tag,
                    chunk: Some(i as u32),
                    newer: false,
                })?;
        }
        p.copy_within(r..r + msg_len, w);
        w += msg_len;
        r += sealed_len;
    }
    p.truncate(w);
    if p.len() < 4 {
        return Err(OpenError::reason(OpenReason::MetaLength));
    }
    let meta_len = u32::from_be_bytes([p[0], p[1], p[2], p[3]]) as usize;
    if meta_len > META_MAX || 4 + meta_len > p.len() {
        return Err(OpenError::reason(OpenReason::MetaLength));
    }
    check_meta(&p[4..4 + meta_len], ctx.meta_version()).map_err(|invalid| match invalid {
        MetaInvalid::Json => OpenError::reason(OpenReason::MetaJson),
        MetaInvalid::V => OpenError::reason(OpenReason::MetaV),
        MetaInvalid::Newer => OpenError {
            newer: ctx.purpose != "hist"
                || crate::strict::object(&p[4..4 + meta_len])
                    .and_then(|meta| crate::strict::string(&meta, "kind"))
                    .is_some_and(|kind| kind == "hist"),
            ..OpenError::reason(OpenReason::MetaV)
        },
    })?;
    Ok(Opened {
        meta: Zeroizing::new(p[4..4 + meta_len].to_vec()),
        payload: Zeroizing::new(p[4 + meta_len..].to_vec()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context {
        Context::new("file", "scope", "f/oid")
    }

    #[test]
    fn meta_v_is_the_token_1_exactly() {
        for meta in [
            br#"{"v":1}"#.as_slice(),
            br#"{"v": 1 }"#,
            br#"{"x":[1,{"y":null}],"v":1}"#,
        ] {
            assert_eq!(
                check_meta(meta, 1),
                Ok(()),
                "{}",
                String::from_utf8_lossy(meta)
            );
        }
        for meta in [
            r#"{"v":1.0}"#,
            r#"{"v":1e0}"#,
            r#"{"v":1E0}"#,
            r#"{"v":10e-1}"#,
            r#"{"v":0.1e1}"#,
            r#"{"v":1.000000000000000055511151231257827021181583404541015625}"#,
            r#"{"v":0.999999999999999944488848768742172978818416595458984375}"#,
            r#"{"v":1.00000000000000011102230246251565404236316680908203125}"#,
            r#"{"v":-0}"#,
            r#"{"v":9007199254740992}"#,
        ] {
            assert_eq!(
                check_meta(meta.as_bytes(), 1),
                Err(MetaInvalid::V),
                "{meta}"
            );
        }
        assert_eq!(check_meta(br#"{"v":01}"#, 1), Err(MetaInvalid::Json));
    }

    #[test]
    fn meta_v_above_one_is_newer() {
        for meta in [r#"{"v":2}"#, r#"{"v":3}"#, r#"{"v":9007199254740991}"#] {
            assert_eq!(
                check_meta(meta.as_bytes(), 1),
                Err(MetaInvalid::Newer),
                "{meta}"
            );
        }
        for meta in [
            r#"{"v":9007199254740992}"#,
            r#"{"v":2.0}"#,
            r#"{"v":2e0}"#,
            r#"{"v":-2}"#,
            r#"{"v":"2"}"#,
            r#"{"v":0}"#,
        ] {
            assert_eq!(
                check_meta(meta.as_bytes(), 1),
                Err(MetaInvalid::V),
                "{meta}"
            );
        }
        let key = [7u8; 32];
        let open_meta = |meta: &[u8]| {
            let mut p = u32::try_from(meta.len())
                .expect("short")
                .to_be_bytes()
                .to_vec();
            p.extend_from_slice(meta);
            let sealed = seal_p_inner(&key, &[3u8; PREFIX_LEN], &ctx(), &p).expect("seals");
            open(&sealed, &key, &ctx())
                .map(|_| ())
                .expect_err("refused")
        };
        let newer = open_meta(br#"{"v":2}"#);
        assert_eq!((newer.reason, newer.newer), (OpenReason::MetaV, true));
        let damaged = open_meta(br#"{"v":1.5}"#);
        assert_eq!((damaged.reason, damaged.newer), (OpenReason::MetaV, false));
        assert_eq!(
            seal(&key, &ctx(), br#"{"v":2}"#, b"").map(|_| ()),
            Err(SealError::MetaV)
        );
    }

    #[test]
    fn meta_v_not_one_is_v() {
        let cases: [&[u8]; 7] = [
            br#"{"v":1.5}"#,
            br#"{"v":"1"}"#,
            br#"{"v":true}"#,
            br#"{"v":null}"#,
            br#"{"v":[1]}"#,
            br#"{"v":{"v":1}}"#,
            br#"{}"#,
        ];
        for meta in cases {
            assert_eq!(
                check_meta(meta, 1),
                Err(MetaInvalid::V),
                "{}",
                String::from_utf8_lossy(meta)
            );
        }
    }

    #[test]
    fn meta_not_an_object_is_json() {
        let cases: [&[u8]; 9] = [
            b"[1]",
            b"1",
            b"\"x\"",
            b"null",
            b"not json",
            b"",
            b"{\"v\":1",
            b"\xef\xbb\xbf{\"v\":1}",
            b"{\"\xff\":1}",
        ];
        for meta in cases {
            assert_eq!(
                check_meta(meta, 1),
                Err(MetaInvalid::Json),
                "{}",
                String::from_utf8_lossy(meta)
            );
        }
    }

    #[test]
    fn ijson_must_fail() {
        let cases: [&[u8]; 13] = [
            br#"{"v":1,"x":1e400}"#,
            br#"{"v":1e400}"#,
            br#"{"v":1,"x":-1e400}"#,
            br#"{"v":1,"x":[1e400]}"#,
            br#"{"v":1,"x":"\ud800"}"#,
            br#"{"v":"\ud800"}"#,
            br#"{"v":1,"x":"\ude00"}"#,
            br#"{"v":1,"v":1}"#,
            br#"{"v":1,"v":2}"#,
            br#"{"v":1,"x":1,"x":2}"#,
            br#"{"v":1,"x":{"a":1,"a":2}}"#,
            br#"{"v":1,"x":[{"a":1},{"a":1,"a":2}]}"#,
            b"{\"v\":1,\"A\":1,\"\\u0041\":2}",
        ];
        for meta in cases {
            assert_eq!(
                check_meta(meta, 1),
                Err(MetaInvalid::Json),
                "{}",
                String::from_utf8_lossy(meta)
            );
        }
        for meta in [
            r#"{"v":1,"x":"\ud83d\ude00"}"#,
            r#"{"v":1,"\u0041":1}"#,
            r#"{"v":1,"x":1.7976931348623157e308}"#,
            r#"{"v":1,"x":-1.7976931348623157e308}"#,
        ] {
            assert_eq!(check_meta(meta.as_bytes(), 1), Ok(()), "{meta}");
        }
    }

    #[test]
    fn ijson_nesting_depth() {
        for (n, expected) in [
            (30usize, Ok(())),
            (31, Ok(())),
            (32, Err(MetaInvalid::Json)),
        ] {
            let arrays = format!("{{\"v\":1,\"x\":{}}}", "[".repeat(n) + "1" + &"]".repeat(n));
            assert_eq!(check_meta(arrays.as_bytes(), 1), expected, "{n} arrays");
            let mut inner = String::from("1");
            for _ in 0..n {
                inner = format!("{{\"a\":{inner}}}");
            }
            let objects = format!("{{\"v\":1,\"x\":{inner}}}");
            assert_eq!(check_meta(objects.as_bytes(), 1), expected, "{n} objects");
        }
        let deep = format!("{{\"v\":1,\"x\":{}}}", "[".repeat(2000) + &"]".repeat(2000));
        assert_eq!(check_meta(deep.as_bytes(), 1), Err(MetaInvalid::Json));
    }

    #[test]
    fn seal_refuses_meta_no_reader_would_open() {
        let key = [0x11u8; 32];
        assert_eq!(
            seal(&key, &ctx(), b"not json", b"").map(|_| ()),
            Err(SealError::MetaJson)
        );
        assert_eq!(
            seal(&key, &ctx(), b"\xef\xbb\xbf{\"v\":1}", b"").map(|_| ()),
            Err(SealError::MetaJson)
        );
        assert_eq!(
            seal(&key, &ctx(), br#"{"v":2}"#, b"").map(|_| ()),
            Err(SealError::MetaV)
        );
        let big = vec![0u8; META_MAX + 1];
        assert_eq!(
            seal(&key, &ctx(), &big, b"").map(|_| ()),
            Err(SealError::MetaTooLong)
        );
        assert!(seal(&key, &ctx(), br#"{"v":1}"#, b"hi").is_ok());
    }

    #[test]
    fn chunk_limit_is_more_than_2_to_32() {
        assert_eq!(MAX_CHUNKS, 1 << 32);
        assert_eq!(MAX_CHUNKS, u64::from(u32::MAX) + 1);
    }

    #[test]
    fn opened_fields_are_wiped_on_drop() {
        fn is_wiped(_: &Zeroizing<Vec<u8>>) {}
        let opened = Opened {
            meta: Zeroizing::new(vec![1]),
            payload: Zeroizing::new(vec![2]),
        };
        is_wiped(&opened.meta);
        is_wiped(&opened.payload);
        assert_eq!(opened.meta.as_slice(), &[1]);
    }

    #[test]
    fn seal_open_roundtrip() {
        let key = [0x22u8; 32];
        let meta = br#"{"v":1,"kind":"file"}"#;
        let object = seal(&key, &ctx(), meta, b"payload").expect("seals");
        let opened = open(&object, &key, &ctx()).expect("opens");
        assert_eq!(opened.meta.as_slice(), &meta[..]);
        assert_eq!(opened.payload.as_slice(), b"payload");
    }
}

#[cfg(test)]
mod history_json_tests {
    use super::*;

    #[test]
    fn history_json_archive_cap_stops_at_the_excess_key() {
        let text = r#"{"files":{"first":0,"second":not_json}}"#;
        let mut parser = serde_json::Deserializer::from_str(text);
        let Err(error) = TopSeed(Some(1)).deserialize(&mut parser) else {
            panic!("oversized archive parsed");
        };
        assert!(
            error.to_string().contains("too many archive rows"),
            "{error}"
        );
    }

    #[test]
    fn history_json_uses_blake3_for_decoded_keys() {
        let mut plain = serde_json::Deserializer::from_str(r#""Notes: 1.md""#);
        let mut escaped = serde_json::Deserializer::from_str(r#""Notes\u003a 1.md""#);
        let KeyValue(expected, ..) = KeySeed(JsonMode::History).deserialize(&mut plain).unwrap();
        let KeyValue(got, ..) = KeySeed(JsonMode::History)
            .deserialize(&mut escaped)
            .unwrap();
        let digest = blake3::hash(b"Notes: 1.md");
        assert_eq!(
            expected,
            u128::from_le_bytes(digest.as_bytes()[..16].try_into().unwrap())
        );
        assert_eq!(expected, got);
    }
}
