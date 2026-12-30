use std::collections::{BTreeMap, BTreeSet};

use miniz_oxide::inflate::{
    TINFLStatus,
    core::{
        DecompressorOxide, decompress, inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
    },
};
use serde::ser::{Serialize, SerializeMap, Serializer};
use zeroize::Zeroizing;

use super::{HistoryKey, check_parent_full, check_reason};
use crate::{
    crypto::{
        encoding::{from_b64url, to_b64url},
        envelope::{self, Context},
        ids::{decode_id, encode_id},
        unicode::fold_path,
    },
    meta::{Refusal, check_binding, ident_raw},
    model::{B3, DeviceId, Ident, Key, Stamp},
    paths::path_ok,
    strict::{self, INT_MAX},
    vault::VaultKeys,
};

pub const HISTORY_INFLATED_MAX: usize = 64 * 1024 * 1024;
pub const HISTORY_ROW_MAX: usize = 200_000;
pub const HISTORY_TRIAL_SEALED_MAX: usize = 4_000_000;
pub const HISTORY_PAID_SEALED_MAX: usize = 16 * 1024 * 1024;
pub const HISTORY_READER_SEALED_MAX: usize = HISTORY_PAID_SEALED_MAX;

pub(super) mod writer;

const HISTORY_FILE_MAX: u64 = 20 * 1024 * 1024;
const WITNESS_BYTES: usize = 32;
const PUB_ID: &str = "pub_id";
const ARCHIVE_DIGEST: &str = "archive_digest";
const ARCHIVE_PROVED_AT: &str = "archive_proved_at";
pub const ARCHIVE_MARKER_META_MAX: usize = 100;

pub(crate) fn publication_id(
    keys: &VaultKeys,
    device: &DeviceId,
    interval: u64,
    oid: &str,
    confirmed: u64,
) -> [u8; 16] {
    let subkey = blake3::derive_key(
        "kalem-sync History publication id key v1",
        keys.content.expose(),
    );
    let mut hash = blake3::Hasher::new_keyed(&subkey);
    let field = |hash: &mut blake3::Hasher, bytes: &[u8]| {
        hash.update(&(bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    };
    field(&mut hash, b"kalem-sync History publication id v1");
    field(&mut hash, keys.rpid.as_bytes());
    field(&mut hash, device.as_str().as_bytes());
    hash.update(&interval.to_be_bytes());
    field(&mut hash, oid.as_bytes());
    hash.update(&confirmed.to_be_bytes());
    let out = hash.finalize();
    out.as_bytes()[..16]
        .try_into()
        .expect("16-byte publication id")
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ArchiveMarker {
    pub digest: B3,
    pub proved_at: u64,
}

#[must_use]
pub fn writer_sealed_allowance(trial: bool, service_max: usize) -> usize {
    let plan_max = if trial {
        HISTORY_TRIAL_SEALED_MAX
    } else {
        HISTORY_PAID_SEALED_MAX
    };
    plan_max.min(service_max) * 95 / 100
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ManifestMeta {
    pub key: HistoryKey,
    pub time: u64,
    pub reason: String,
    pub title: Option<String>,
    pub parent: Option<u64>,
    pub full: bool,
    pub deflate: bool,
    pub tx_id: [u8; 16],
    pub pub_id: Option<[u8; 16]>,
}

impl ManifestMeta {
    #[must_use]
    pub fn canonical_json(&self) -> Vec<u8> {
        self.encode_meta(true, None)
    }

    #[must_use]
    pub fn sealed_json(&self, marker: Option<&ArchiveMarker>) -> Vec<u8> {
        self.encode_meta(true, marker)
    }

    fn encode_meta(&self, representation: bool, marker: Option<&ArchiveMarker>) -> Vec<u8> {
        let mut result = Vec::new();
        let mut serializer = serde_json::Serializer::new(&mut result);
        let mut map = serializer.serialize_map(None).expect("JSON object");
        if representation {
            map.serialize_entry("v", &2).expect("JSON version");
            map.serialize_entry("kind", "hist").expect("JSON kind");
        }
        map.serialize_entry("device", self.key.device().as_str())
            .expect("JSON device");
        map.serialize_entry("counter", &self.key.counter())
            .expect("JSON counter");
        map.serialize_entry("time", &self.time).expect("JSON time");
        map.serialize_entry("reason", &self.reason)
            .expect("JSON reason");
        map.serialize_entry("title", &self.title)
            .expect("JSON title");
        map.serialize_entry("parent", &self.parent)
            .expect("JSON parent");
        if representation {
            map.serialize_entry("deflate", &self.deflate)
                .expect("JSON compression flag");
        }
        map.serialize_entry("tx_id", &to_b64url(&self.tx_id))
            .expect("JSON transaction");
        if representation {
            map.serialize_entry("full", &self.full)
                .expect("JSON representation flag");
            if let Some(pub_id) = &self.pub_id {
                map.serialize_entry(PUB_ID, &to_b64url(pub_id))
                    .expect("JSON publication id");
            }
            if let Some(marker) = marker {
                map.serialize_entry(ARCHIVE_DIGEST, &marker.digest.to_b64url())
                    .expect("JSON archive digest");
                map.serialize_entry(ARCHIVE_PROVED_AT, &marker.proved_at)
                    .expect("JSON archive proof time");
            }
        }
        map.end().expect("JSON object");
        result
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ArchiveRow {
    pub blob: Key,
    pub size: u64,
    pub live_key: Option<Key>,
    pub ident: Option<Ident>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Omission {
    TooLarge,
    Excluded,
    Unsupported,
}

impl Omission {
    fn token(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::Excluded => "excluded",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Coverage {
    pub file_max: u64,
    pub omitted: BTreeMap<String, Omission>,
    pub unknown: BTreeSet<String>,
}

pub struct ManifestPayload {
    pub files: BTreeMap<String, ArchiveRow>,
    pub removed: BTreeSet<String>,
    pub observations: BTreeMap<[u8; 16], Stamp>,
    pub coverage: Coverage,
}

impl ManifestPayload {
    #[must_use]
    pub fn canonical_json(&self) -> Vec<u8> {
        canonical_payload(
            &self.files,
            &self.removed,
            &self.observations,
            &self.coverage,
        )
    }
}

impl Serialize for Coverage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let omitted: BTreeMap<_, _> = self
            .omitted
            .iter()
            .map(|(path, why)| (path, why.token()))
            .collect();
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("fileMax", &self.file_max)?;
        map.serialize_entry("omitted", &omitted)?;
        map.serialize_entry("unknown", &self.unknown)?;
        map.end()
    }
}

fn canonical_payload(
    files: &BTreeMap<String, ArchiveRow>,
    removed: &BTreeSet<String>,
    observations: &BTreeMap<[u8; 16], Stamp>,
    coverage: &Coverage,
) -> Vec<u8> {
    let rows: BTreeMap<_, _> = files
        .iter()
        .map(|(path, row)| {
            (
                path,
                (
                    row.blob.id(),
                    row.size,
                    row.live_key.as_ref().map(Key::id),
                    row.ident.as_ref().map(Ident::as_str),
                ),
            )
        })
        .collect();
    let mut packed = Vec::with_capacity(observations.len() * WITNESS_BYTES);
    for (key, stamp) in observations {
        packed.extend_from_slice(key);
        packed.extend_from_slice(&stamp.counter.to_be_bytes());
        packed.extend_from_slice(stamp.device.as_str().as_bytes());
    }
    let mut result = Vec::new();
    let mut serializer = serde_json::Serializer::new(&mut result);
    let mut map = serializer.serialize_map(Some(4)).expect("JSON object");
    map.serialize_entry("files", &rows).expect("JSON archive");
    map.serialize_entry("removed", removed).expect("JSON paths");
    map.serialize_entry("observations", &to_b64url(&packed))
        .expect("JSON witnesses");
    map.serialize_entry("coverage", coverage)
        .expect("JSON coverage");
    map.end().expect("JSON object");
    result
}

pub struct Manifest {
    scope: String,
    meta: ManifestMeta,
    payload: ManifestPayload,
    archive_marker: Option<ArchiveMarker>,
}

impl Manifest {
    pub fn open(keys: &VaultKeys, key: &HistoryKey, object: &[u8]) -> Result<Self, Refusal> {
        Self::open_bounded(keys, key, object, HISTORY_INFLATED_MAX).map(|(manifest, _)| manifest)
    }

    pub fn open_bounded(
        keys: &VaultKeys,
        key: &HistoryKey,
        object: &[u8],
        max_inflated_bytes: usize,
    ) -> Result<(Self, usize), Refusal> {
        if object.len() > HISTORY_READER_SEALED_MAX {
            return Err(Refusal::Invalid);
        }
        let cap = max_inflated_bytes.min(HISTORY_INFLATED_MAX);
        let context = history_context(&keys.rpid, key);
        let opened = envelope::open(object, keys.content.expose(), &context)
            .map_err(crate::vault::envelope_refusal)?;
        let meta = read_meta(&opened.meta, key).ok_or(Refusal::Invalid)?;
        let archive_marker = read_archive_marker(&opened.meta);
        let inflated;
        let bytes = if meta.deflate {
            inflated = inflate_bounded(&opened.payload, cap).ok_or(Refusal::Invalid)?;
            inflated.as_slice()
        } else {
            if opened.payload.len() > cap {
                return Err(Refusal::Invalid);
            }
            opened.payload.as_slice()
        };
        let plain_len = bytes.len();
        let payload = read_payload(bytes, keys, meta.full).ok_or(Refusal::Invalid)?;
        Ok((
            Self {
                scope: keys.rpid.clone(),
                meta,
                payload,
                archive_marker,
            },
            plain_len,
        ))
    }

    #[must_use]
    pub fn archive_marker(&self) -> Option<&ArchiveMarker> {
        self.archive_marker.as_ref()
    }

    #[must_use]
    pub fn meta(&self) -> &ManifestMeta {
        &self.meta
    }

    #[must_use]
    pub fn payload(&self) -> &ManifestPayload {
        &self.payload
    }

    pub fn materialize(
        self,
        base: Option<&Materialized>,
    ) -> Result<Materialized, MaterializeError> {
        let ManifestPayload {
            files,
            removed,
            observations,
            coverage,
        } = self.payload;
        let (archive, witnesses) = if self.meta.full {
            (files, observations)
        } else {
            let base = base
                .filter(|base| {
                    base.scope == self.scope
                        && base.meta.key.device() == self.meta.key.device()
                        && Some(base.meta.key.counter()) == self.meta.parent
                })
                .ok_or(MaterializeError::MissingBase)?;
            let mut archive = base.archive.clone();
            for path in &removed {
                archive.remove(path);
            }
            for (path, row) in files {
                if archive.len() == HISTORY_ROW_MAX && !archive.contains_key(&path) {
                    return Err(MaterializeError::Invalid);
                }
                archive.insert(path, row);
            }
            let mut witnesses = base.witnesses.clone();
            for (key, stamp) in observations {
                let invalid = match witnesses.get(&key) {
                    Some(old) => old >= &stamp,
                    None => witnesses.len() == HISTORY_ROW_MAX,
                };
                if invalid {
                    return Err(MaterializeError::Invalid);
                }
                witnesses.insert(key, stamp);
            }
            (archive, witnesses)
        };

        if archive.iter().any(|(path, row)| {
            row.size > coverage.file_max.min(HISTORY_FILE_MAX)
                || coverage.omitted.contains_key(path)
        }) || (!self.meta.full && !distinct_paths(archive.keys()))
        {
            return Err(MaterializeError::Invalid);
        }
        Ok(Materialized {
            scope: self.scope,
            meta: self.meta,
            archive,
            witnesses,
            coverage,
            archive_marker: self.archive_marker,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterializeError {
    MissingBase,
    Invalid,
}

pub struct Materialized {
    scope: String,
    meta: ManifestMeta,
    archive: BTreeMap<String, ArchiveRow>,
    witnesses: BTreeMap<[u8; 16], Stamp>,
    coverage: Coverage,
    archive_marker: Option<ArchiveMarker>,
}

impl Materialized {
    #[must_use]
    pub fn archive_marker(&self) -> Option<&ArchiveMarker> {
        self.archive_marker.as_ref()
    }

    #[must_use]
    pub fn meta(&self) -> &ManifestMeta {
        &self.meta
    }

    #[must_use]
    pub fn archive(&self) -> &BTreeMap<String, ArchiveRow> {
        &self.archive
    }

    #[must_use]
    pub fn witnesses(&self) -> &BTreeMap<[u8; 16], Stamp> {
        &self.witnesses
    }

    #[must_use]
    pub fn covers(&self, floors: &BTreeMap<[u8; 16], Stamp>) -> bool {
        floors
            .iter()
            .all(|(key, floor)| self.witnesses.get(key).is_some_and(|stamp| stamp >= floor))
    }

    #[must_use]
    pub fn coverage(&self) -> &Coverage {
        &self.coverage
    }

    #[must_use]
    pub fn head_evidence(&self) -> HeadEvidence {
        let mut hash = blake3::Hasher::new_derive_key("kalem-sync History logical head v1");
        hash.update(&(self.scope.len() as u64).to_be_bytes());
        hash.update(self.scope.as_bytes());
        hash.update(&self.meta.encode_meta(false, None));
        hash.update(&canonical_payload(
            &self.archive,
            &BTreeSet::new(),
            &self.witnesses,
            &self.coverage,
        ));
        HeadEvidence {
            scope: self.scope.clone(),
            key: self.meta.key.clone(),
            tx_id: self.meta.tx_id,
            parent: self.meta.parent,
            digest: B3::from_bytes(*hash.finalize().as_bytes()),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct HeadEvidence {
    pub scope: String,
    pub key: HistoryKey,
    pub tx_id: [u8; 16],
    pub parent: Option<u64>,
    pub digest: B3,
}

impl HeadEvidence {
    #[must_use]
    pub fn matches(&self, candidate: &Materialized) -> bool {
        self.scope == candidate.scope
            && self.key == candidate.meta.key
            && self.tx_id == candidate.meta.tx_id
            && self.parent == candidate.meta.parent
            && self.digest == candidate.head_evidence().digest
    }
}

#[must_use]
pub fn archive_blob_ids(archive: &BTreeMap<String, ArchiveRow>) -> BTreeSet<[u8; 16]> {
    archive
        .values()
        .filter_map(|row| decode_id(row.blob.id()))
        .collect()
}

pub fn archive_digest_ids<'a>(
    epoch: &str,
    bids: &BTreeSet<[u8; 16]>,
    mut row_of: impl FnMut(&str) -> Option<(&'a str, [u8; 32])>,
) -> Option<B3> {
    let mut ids: Vec<String> = bids.iter().map(encode_id).collect();
    ids.sort_unstable();
    let mut hash = blake3::Hasher::new_derive_key("kalem-sync History archive digest v1");
    let field = |hash: &mut blake3::Hasher, bytes: &[u8]| {
        hash.update(&(bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    };
    field(&mut hash, epoch.as_bytes());
    for bid in &ids {
        let (version, sealed) = row_of(bid)?;
        field(&mut hash, bid.as_bytes());
        field(&mut hash, version.as_bytes());
        hash.update(&sealed);
    }
    Some(B3::from_bytes(*hash.finalize().as_bytes()))
}

pub(crate) fn read_archive_marker(bytes: &[u8]) -> Option<ArchiveMarker> {
    let raw = strict::object(bytes)?;
    let digest = B3::parse_b64url(&strict::string(&raw, ARCHIVE_DIGEST)?)?;
    let proved_at = strict::integer(&raw, ARCHIVE_PROVED_AT)?;
    Some(ArchiveMarker { digest, proved_at })
}

pub(crate) fn read_sealed_marker(
    keys: &VaultKeys,
    key: &HistoryKey,
    object: &[u8],
) -> Option<ArchiveMarker> {
    let context = history_context(&keys.rpid, key);
    let opened = envelope::open(object, keys.content.expose(), &context).ok()?;
    read_archive_marker(&opened.meta)
}

fn history_context(scope: &str, key: &HistoryKey) -> Context {
    Context::new("hist", scope, &key.wire_key())
}

pub(crate) fn open_saved_full(
    keys: &VaultKeys,
    meta: ManifestMeta,
    saved: &[u8],
) -> Option<Materialized> {
    if !meta.full {
        return None;
    }
    let payload = read_payload(&inflate(saved)?, keys, true)?;
    Manifest {
        scope: keys.rpid.clone(),
        meta,
        payload,
        archive_marker: None,
    }
    .materialize(None)
    .ok()
}

pub(crate) fn seal_saved_payload(
    keys: &VaultKeys,
    meta: &ManifestMeta,
    saved: &[u8],
    marker: Option<&ArchiveMarker>,
) -> Option<crate::vault::Sealed> {
    let plain = inflate(saved)?;
    read_payload(&plain, keys, meta.full)?;
    let bytes = if meta.deflate { saved } else { &plain };
    let meta_json = meta.sealed_json(marker);
    if envelope::sealed_len(meta_json.len(), bytes.len())? > HISTORY_PAID_SEALED_MAX {
        return None;
    }
    crate::vault::seal_with(
        keys.content.expose(),
        &history_context(&keys.rpid, &meta.key),
        &meta_json,
        bytes,
    )
    .ok()
}

pub(crate) fn parse_saved_meta(bytes: &[u8], key: &HistoryKey) -> Option<ManifestMeta> {
    if bytes.len() > envelope::META_MAX || strict::integer(&strict::object(bytes)?, "v")? != 2 {
        return None;
    }
    read_meta(bytes, key)
}

fn read_meta(bytes: &[u8], key: &HistoryKey) -> Option<ManifestMeta> {
    let raw = strict::object(bytes)?;
    if strict::string(&raw, "kind")? != "hist"
        || strict::string(&raw, "device")? != key.device().as_str()
        || strict::integer(&raw, "counter")? != key.counter()
    {
        return None;
    }
    let full = strict::boolean(&raw, "full")?;
    let parent = match strict::raw(&raw, "parent")? {
        "null" => None,
        token => Some(strict::integer_raw(token).filter(|n| (1..key.counter()).contains(n))?),
    };
    check_parent_full(parent, full).ok()?;
    let reason = strict::string(&raw, "reason")?;
    check_reason(&reason).ok()?;
    let title = match strict::raw(&raw, "title")? {
        "null" => None,
        token => Some(strict::string_raw(token).filter(|s| !s.is_empty() && s.trim() == s)?),
    };
    let pub_id = strict::string(&raw, PUB_ID)
        .and_then(|s| from_b64url(&s))
        .and_then(|b| b.try_into().ok());
    Some(ManifestMeta {
        key: key.clone(),
        time: strict::integer(&raw, "time")?,
        reason,
        title,
        parent,
        full,
        deflate: strict::boolean(&raw, "deflate")?,
        tx_id: from_b64url(&strict::string(&raw, "tx_id")?)?
            .try_into()
            .ok()?,
        pub_id,
    })
}

fn inflate(input: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    inflate_bounded(input, HISTORY_INFLATED_MAX)
}

fn inflate_bounded(mut input: &[u8], max_bytes: usize) -> Option<Zeroizing<Vec<u8>>> {
    let cap = max_bytes.min(HISTORY_INFLATED_MAX);
    if cap == 0 {
        return None;
    }
    let initial = (input.len().saturating_mul(2)).max(128).min(cap);
    let mut output = Zeroizing::new(vec![0; initial]);
    let mut decoder = DecompressorOxide::new();
    let mut written = 0;
    loop {
        let (status, used, produced) = decompress(
            &mut decoder,
            input,
            &mut output,
            written,
            TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
        );
        written += produced;
        input = &input[used..];
        match status {
            TINFLStatus::Done if input.is_empty() => {
                output.truncate(written);
                return Some(output);
            }
            TINFLStatus::HasMoreOutput if output.len() < cap => {
                let next = output.len().saturating_mul(2).min(cap);
                output.resize(next, 0);
            }
            _ => return None,
        }
    }
}

fn read_payload(bytes: &[u8], keys: &VaultKeys, full: bool) -> Option<ManifestPayload> {
    if bytes.len() > HISTORY_INFLATED_MAX || !envelope::is_history_ijson(bytes, HISTORY_ROW_MAX) {
        return None;
    }
    let raw = strict::object(bytes)?;
    let file_rows = strict::object_field(&raw, "files")?;
    if !distinct_paths(file_rows.keys()) {
        return None;
    }
    let files = file_rows
        .into_iter()
        .map(|(path, row)| {
            let row = archive_row(&path, row.get(), keys)?;
            Some((path, row))
        })
        .collect::<Option<BTreeMap<_, _>>>()?;
    let removed = path_set(strict::raw(&raw, "removed")?, false)?;
    if full && !removed.is_empty() {
        return None;
    }
    Some(ManifestPayload {
        files,
        removed,
        observations: read_witnesses(&strict::string(&raw, "observations")?)?,
        coverage: read_coverage(strict::raw(&raw, "coverage")?)?,
    })
}

fn archive_row(path: &str, row: &str, keys: &VaultKeys) -> Option<ArchiveRow> {
    if !path_ok(path) {
        return None;
    }
    let [blob, size, live_key, ident] = strict::array_raw(row)?.try_into().ok()?;
    let blob = Key::parse(&format!("b/{}", strict::string_raw(blob.get())?))?;
    let size = strict::integer_raw(size.get())?;
    let ident = ident_raw(ident.get()).ok()?;
    let live_key = match live_key.get() {
        "null" => None,
        token => {
            let key = Key::parse(&format!("f/{}", strict::string_raw(token)?))?;
            check_binding(&key, path, ident.as_ref(), &keys.name, &keys.ident).ok()?;
            Some(key)
        }
    };
    Some(ArchiveRow {
        blob,
        size,
        live_key,
        ident,
    })
}

fn read_witnesses(encoded: &str) -> Option<BTreeMap<[u8; 16], Stamp>> {
    let max_bytes = HISTORY_ROW_MAX * WITNESS_BYTES;
    if encoded.len() > (max_bytes * 4).div_ceil(3) {
        return None;
    }
    let packed = from_b64url(encoded)?;
    let rows = packed.as_chunks::<WITNESS_BYTES>();
    if !rows.1.is_empty() || rows.0.len() > HISTORY_ROW_MAX {
        return None;
    }
    let mut witnesses = BTreeMap::new();
    for row in rows.0 {
        let key: [u8; 16] = row[..16].try_into().ok()?;
        if witnesses
            .last_key_value()
            .is_some_and(|(last, _)| last >= &key)
        {
            return None;
        }
        let counter = u64::from_be_bytes(row[16..24].try_into().ok()?);
        if counter > INT_MAX {
            return None;
        }
        let device = DeviceId::parse(std::str::from_utf8(&row[24..]).ok()?)?;
        witnesses.insert(key, Stamp { counter, device });
    }
    Some(witnesses)
}

fn read_coverage(text: &str) -> Option<Coverage> {
    let raw = strict::object_raw(text)?;
    let file_max = strict::integer(&raw, "fileMax").filter(|&n| n > 0)?;
    let omitted = strict::object_field(&raw, "omitted")?
        .into_iter()
        .map(|(path, reason)| {
            if !coverage_path(&path) {
                return None;
            }
            let reason = match strict::string_raw(reason.get())?.as_str() {
                "too_large" => Omission::TooLarge,
                "excluded" => Omission::Excluded,
                "unsupported" => Omission::Unsupported,
                _ => return None,
            };
            Some((path, reason))
        })
        .collect::<Option<_>>()?;
    let unknown = path_set(strict::raw(&raw, "unknown")?, true)?;
    Some(Coverage {
        file_max,
        omitted,
        unknown,
    })
}

fn coverage_path(path: &str) -> bool {
    !path.starts_with('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn path_set(text: &str, allow_root: bool) -> Option<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    for item in strict::array_raw(text)? {
        let path = strict::string_raw(item.get())?;
        let valid = if allow_root {
            path.is_empty() || coverage_path(&path)
        } else {
            path_ok(&path)
        };
        if !valid || !paths.insert(path) {
            return None;
        }
    }
    Some(paths)
}

fn distinct_paths<'a>(paths: impl Iterator<Item = &'a String>) -> bool {
    let mut sorted: Vec<_> = paths
        .map(|path| (fold_path(path).replace('/', "\0"), path))
        .collect();
    sorted.sort_unstable();
    sorted.windows(2).all(|pair| {
        let [(left, left_raw), (right, right_raw)] = pair else {
            unreachable!()
        };
        if left == right
            || right
                .strip_prefix(left)
                .is_some_and(|tail| tail.starts_with('\0'))
        {
            return false;
        }
        left.split('\0')
            .zip(right.split('\0'))
            .zip(left_raw.split('/').zip(right_raw.split('/')))
            .take_while(|((a, b), _)| a == b)
            .all(|(_, (a, b))| a == b)
    })
}
