use crate::crypto::{
    encoding::from_b64url,
    envelope::{Context, open},
    ids::encode_id,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    Invalid,
    Newer,
    MissingBase,
}

pub struct Decoded {
    scope: String,
    identity: Value,
    full: bool,
    pub_id: Option<[u8; 16]>,
    archive_marker: Option<([u8; 32], u64)>,
    files: BTreeMap<String, Value>,
    removed: BTreeSet<String>,
    updates: BTreeMap<String, (u64, String)>,
    coverage: Value,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Checkpoint {
    scope: String,
    pub identity: Value,
    pub archive: BTreeMap<String, Value>,
    pub witnesses: BTreeMap<String, (u64, String)>,
    pub coverage: Value,
}

pub fn decode(bytes: &[u8], key: &[u8; 32], ctx: &Context) -> Result<Decoded, Fault> {
    let opened = open(bytes, key, ctx).map_err(|error| {
        if error.newer {
            Fault::Newer
        } else {
            Fault::Invalid
        }
    })?;
    let mut meta: Value = serde_json::from_slice(&opened.meta).map_err(|_| Fault::Invalid)?;
    let identity = meta.as_object_mut().ok_or(Fault::Invalid)?;
    let full = identity
        .remove("full")
        .and_then(|v| v.as_bool())
        .ok_or(Fault::Invalid)?;
    let deflate = identity
        .remove("deflate")
        .and_then(|v| v.as_bool())
        .ok_or(Fault::Invalid)?;
    let device = meta["device"].as_str().ok_or(Fault::Invalid)?;
    let counter = meta["counter"].as_u64().ok_or(Fault::Invalid)?;
    if meta["kind"] != "hist"
        || ctx.purpose != "hist"
        || ctx.key_string != format!("h/{device}/{counter:013}")
    {
        return Err(Fault::Invalid);
    }
    let pub_id: Option<[u8; 16]> = meta
        .get("pub_id")
        .and_then(Value::as_str)
        .and_then(from_b64url)
        .and_then(|bytes| bytes.try_into().ok());
    let archive_marker = (|| {
        let digest: [u8; 32] = from_b64url(meta.get("archive_digest")?.as_str()?)?
            .try_into()
            .ok()?;
        let proved_at = meta
            .get("archive_proved_at")?
            .as_u64()
            .filter(|&n| n < (1 << 53))?;
        Some((digest, proved_at))
    })();
    meta.as_object_mut()
        .ok_or(Fault::Invalid)?
        .retain(|name, _| {
            matches!(
                name.as_str(),
                "device" | "counter" | "time" | "reason" | "title" | "parent" | "tx_id"
            )
        });
    let inflated;
    let payload = if deflate {
        inflated =
            miniz_oxide::inflate::decompress_to_vec_with_limit(&opened.payload, 64 * 1024 * 1024)
                .map_err(|_| Fault::Invalid)?;
        inflated.as_slice()
    } else {
        opened.payload.as_slice()
    };
    let value: Value = serde_json::from_slice(payload).map_err(|_| Fault::Invalid)?;
    let files = value["files"]
        .as_object()
        .ok_or(Fault::Invalid)?
        .iter()
        .map(|(path, fields)| (path.clone(), fields.clone()))
        .collect();
    let removed = serde_json::from_value(value["removed"].clone()).map_err(|_| Fault::Invalid)?;
    let packed =
        from_b64url(value["observations"].as_str().ok_or(Fault::Invalid)?).ok_or(Fault::Invalid)?;
    let (packed_rows, remainder) = packed.as_chunks::<32>();
    if !remainder.is_empty() {
        return Err(Fault::Invalid);
    }
    let mut updates = BTreeMap::new();
    let mut previous = None;
    for row in packed_rows {
        let id: [u8; 16] = row[..16].try_into().map_err(|_| Fault::Invalid)?;
        if previous.is_some_and(|p| p >= id) {
            return Err(Fault::Invalid);
        }
        previous = Some(id);
        let stamp = u64::from_be_bytes(row[16..24].try_into().map_err(|_| Fault::Invalid)?);
        let device = std::str::from_utf8(&row[24..]).map_err(|_| Fault::Invalid)?;
        if stamp > (1 << 53) - 1
            || !device
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
        {
            return Err(Fault::Invalid);
        }
        updates.insert(encode_id(&id), (stamp, device.to_owned()));
    }
    Ok(Decoded {
        scope: ctx.scope.clone(),
        identity: meta,
        full,
        pub_id,
        archive_marker,
        files,
        removed,
        updates,
        coverage: value["coverage"].clone(),
    })
}

pub fn decode_blob(bytes: &[u8], secret: &[u8; 32], ctx: &Context) -> Result<Vec<u8>, Fault> {
    let opened = open(bytes, secret, ctx).map_err(|_| Fault::Invalid)?;
    let meta: Value = serde_json::from_slice(&opened.meta).map_err(|_| Fault::Invalid)?;
    if ctx.purpose != "blob" || meta["kind"] != "blob" || meta["v"] != 1 {
        return Err(Fault::Invalid);
    }
    let size = meta["size"]
        .as_u64()
        .filter(|&size| size <= 20 * 1024 * 1024)
        .ok_or(Fault::Invalid)? as usize;
    let deflate = meta["deflate"].as_bool().ok_or(Fault::Invalid)?;
    let plain = if deflate {
        miniz_oxide::inflate::decompress_to_vec_with_limit(&opened.payload, size)
            .map_err(|_| Fault::Invalid)?
    } else {
        opened.payload.to_vec()
    };
    if plain.len() == size {
        Ok(plain)
    } else {
        Err(Fault::Invalid)
    }
}

impl Decoded {
    #[must_use]
    pub fn pub_id(&self) -> Option<[u8; 16]> {
        self.pub_id
    }

    #[must_use]
    pub fn archive_marker(&self) -> Option<([u8; 32], u64)> {
        self.archive_marker
    }

    #[must_use]
    pub fn blobs(&self) -> BTreeSet<String> {
        self.files
            .values()
            .filter_map(|fields| fields[0].as_str().map(str::to_owned))
            .collect()
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.full
    }

    #[must_use]
    pub fn parent(&self) -> Option<u64> {
        self.identity["parent"].as_u64()
    }

    #[must_use]
    pub fn place(&self) -> Option<(String, u64)> {
        let device = self.identity["device"].as_str()?.to_owned();
        Some((device, self.identity["counter"].as_u64()?))
    }

    pub fn writer_checkpoint(self, before: Option<&Checkpoint>) -> Result<Checkpoint, Fault> {
        let counter = self.identity["counter"].as_u64().ok_or(Fault::Invalid)?;
        let parent = &self.identity["parent"];
        let valid_parent = if parent.is_null() {
            self.full
        } else {
            parent.as_u64().is_some_and(|n| (1..counter).contains(&n))
        };
        let transaction = self.identity["tx_id"].as_str().and_then(from_b64url);
        if !valid_parent || !transaction.is_some_and(|id| id.len() == 16) {
            return Err(Fault::Invalid);
        }
        if self.full {
            if !self.removed.is_empty() {
                return Err(Fault::Invalid);
            }
        } else {
            let base = self.published_base(before)?;
            if self
                .removed
                .iter()
                .any(|path| !base.archive.contains_key(path) || self.files.contains_key(path))
                || self
                    .files
                    .iter()
                    .any(|(path, row)| base.archive.get(path) == Some(row))
            {
                return Err(Fault::Invalid);
            }
        }
        self.checkpoint(before)
    }

    fn published_base<'a>(&self, before: Option<&'a Checkpoint>) -> Result<&'a Checkpoint, Fault> {
        before
            .filter(|base| {
                base.scope == self.scope
                    && base.identity["device"] == self.identity["device"]
                    && base.identity["counter"] == self.identity["parent"]
            })
            .ok_or(Fault::MissingBase)
    }

    pub fn checkpoint(self, before: Option<&Checkpoint>) -> Result<Checkpoint, Fault> {
        let (archive, witnesses) = if self.full {
            (self.files, self.updates)
        } else {
            let before = self.published_base(before)?;
            let mut archive = before.archive.clone();
            archive.retain(|path, _| !self.removed.contains(path));
            archive.extend(self.files);
            let mut witnesses = before.witnesses.clone();
            if self
                .updates
                .iter()
                .any(|(id, next)| witnesses.get(id).is_some_and(|old| next <= old))
            {
                return Err(Fault::Invalid);
            }
            witnesses.extend(self.updates);
            (archive, witnesses)
        };
        Ok(Checkpoint {
            scope: self.scope,
            identity: self.identity,
            archive,
            witnesses,
            coverage: self.coverage,
        })
    }
}

impl Checkpoint {
    #[must_use]
    pub fn blobs(&self) -> BTreeSet<String> {
        self.archive
            .values()
            .filter_map(|fields| fields[0].as_str().map(str::to_owned))
            .collect()
    }

    pub fn archive_available(&self, inventory: &BTreeSet<&str>) -> bool {
        self.archive.values().all(|fields| {
            fields[0]
                .as_str()
                .is_some_and(|blob| inventory.contains(blob))
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Head {
    Hold,
    WitnessesOnly,
    Complete,
}

pub fn head(
    candidate: Option<&Checkpoint>,
    high_water: u64,
    prior: Option<&Checkpoint>,
    inventory: &BTreeSet<&str>,
) -> Head {
    let Some(candidate) = candidate else {
        return Head::Hold;
    };
    let counter = candidate.identity["counter"].as_u64().unwrap();
    if counter < high_water
        || prior.is_some_and(|old| old.identity["counter"] == counter && old != candidate)
    {
        return Head::Hold;
    }
    if candidate.archive_available(inventory) {
        Head::Complete
    } else {
        Head::WitnessesOnly
    }
}
