mod activity;
mod encode;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::value::RawValue;

use crate::local::AdoptedFile;
use crate::model::{B3, Cursor, DeviceId, Ident, Key, Lane, Stamp, Version};
use crate::strict;

pub const FORMAT: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    NotJson,
    UnknownFormat,
    BadField(&'static str),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => write!(f, "not a JSON object"),
            Self::UnknownFormat => write!(f, "unknown state format"),
            Self::BadField(field) => write!(f, "bad field: {field}"),
        }
    }
}

impl std::error::Error for StateError {}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct SyncState {
    pub history: HistoryState,
    pub provisional: bool,
    pub device: DeviceId,
    pub lamport: u64,
    pub lease: u64,
    pub cursor: Option<Cursor>,
    pub entries: BTreeMap<Key, Entry>,
    pub pending: BTreeMap<Key, Pending>,
    pub applying: BTreeMap<Key, Applying>,
    pub strays: BTreeMap<String, u64>,
    pub parked: BTreeMap<(Key, Lane), Park>,
    pub pause: Option<Pause>,
    pub first_sync: Option<FirstSyncDecision>,
    pub first_sync_cleanup: BTreeSet<(Key, B3)>,
    pub remote_missing: BTreeSet<Key>,
    pub bulk_keep: BTreeSet<Key>,
    pub opaque_hold: BTreeSet<Key>,
    pub adopted_reports: BTreeMap<String, AdoptedFile>,
    pub eol_forms: BTreeMap<B3, [B3; 2]>,
    pub activity: VaultActivity,
}

pub(crate) mod history;
pub use activity::{
    ACTIVITY_DAYS, ACTIVITY_K, ActivityRow, PATH_HINT_BYTES, TITLE_BYTES, VaultActivity,
    activity_day,
};
pub(crate) use history::damage as history_damage;
pub(crate) use history::{GapReason, HistoryRow, ROW_LIMIT};
pub use history::{HeadRecord, HistoryState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstSyncDecision {
    pub compared: BTreeSet<FirstSyncRow>,
    pub answer: Option<crate::plan::FirstSyncAnswer>,
    pub replacements: BTreeMap<String, FirstSyncReplacement>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FirstSyncReplacement {
    pub tomb_counter: u64,
    pub tomb_device: String,
    pub path: String,
    pub size: u64,
    pub ident: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct FirstSyncRow {
    pub local_key: String,
    pub local_path: String,
    pub local_hash: Option<String>,
    pub remote_key: String,
    pub remote_path: String,
    pub remote_version: String,
    pub remote_hash: Option<String>,
    pub tomb: bool,
}

impl FirstSyncRow {
    pub(crate) fn same_comparison(&self, other: &Self) -> bool {
        self.local_key == other.local_key
            && self.local_path == other.local_path
            && self.local_hash == other.local_hash
            && self.remote_key == other.remote_key
            && self.remote_path == other.remote_path
            && self.tomb == other.tomb
            && match (self.remote_hash.as_ref(), other.remote_hash.as_ref()) {
                (Some(left), Some(right)) => left == right,
                _ => self.tomb || self.remote_version == other.remote_version,
            }
    }

    pub(crate) fn staging_path(&self) -> String {
        first_sync_staging_path(
            &self.remote_key,
            self.local_hash.as_deref().unwrap_or_default(),
        )
    }
}

pub(crate) fn first_sync_staging_path(remote_key: &str, hash: &str) -> String {
    let key = B3::of(remote_key.as_bytes()).to_b64url();
    format!(".kalem/recovery/first-sync/{key}-{hash}")
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Entry {
    pub path: String,
    pub version: Version,
    pub stamp: Stamp,
    pub base: Base,
    pub ident: Option<Ident>,
    pub sealed_size: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Base {
    Live { blake3: B3, size: u64 },
    Tomb,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Pending {
    pub version: Version,
    pub hold: Option<PendingHold>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum PendingHold {
    NeedsUpdate { app: String },
    Unopenable,
    Frozen,
    Unparseable,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Applying {
    pub version: Version,
    pub stamp: Stamp,
    pub states: Vec<(String, Option<B3>)>,
    pub place: bool,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Park {
    pub status: u16,
    pub max: Option<u64>,
    pub app: String,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Pause {
    BulkDelete { keys: Vec<Key> },
    FirstSync { n: u64 },
    DifferentBook,
    NoResend { status: u16, app: String },
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct DeviceState {
    pub device: DeviceId,
    pub floor: u64,
    pub day: Option<DayBound>,
    pub hosted_device_id: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct DayBound {
    pub utc_day: u64,
    pub reserved: u64,
}

impl SyncState {
    pub fn parse(bytes: &[u8]) -> Result<Self, StateError> {
        Self::parse_with_migration_stats(bytes).map(|(state, _)| state)
    }

    #[cfg(test)]
    pub(crate) fn parse_dropping_saved_floors(bytes: &[u8]) -> Result<Self, StateError> {
        let mut state = Self::parse(bytes)?;
        state.history.floors.clear();
        Ok(state)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 218 lines"
    )]
    pub fn parse_with_migration_stats(bytes: &[u8]) -> Result<(Self, usize), StateError> {
        let map = strict::object(bytes).ok_or(StateError::NotJson)?;
        if strict::integer(&map, "format") != Some(FORMAT) {
            return Err(StateError::UnknownFormat);
        }
        let device = strict::string(&map, "device")
            .ok_or(StateError::BadField("device"))
            .and_then(|text| DeviceId::parse(&text).ok_or(StateError::BadField("device")))?;
        let lamport = strict::integer(&map, "lamport").ok_or(StateError::BadField("lamport"))?;
        let lease = strict::integer(&map, "lease").ok_or(StateError::BadField("lease"))?;
        let cursor = match strict::raw(&map, "cursor").ok_or(StateError::BadField("cursor"))? {
            "null" => None,
            text => Some(Cursor::new(
                strict::string_raw(text).ok_or(StateError::BadField("cursor"))?,
            )),
        };
        let entries = strict::object_field(&map, "entries")
            .ok_or(StateError::BadField("entries"))
            .and_then(|entries| {
                entries
                    .iter()
                    .map(|(key, raw)| {
                        let key = read_file_key(key, "entries")?;
                        let entry = strict::object_raw(raw.get())
                            .ok_or(StateError::BadField("entries"))
                            .and_then(read_entry)?;
                        Ok((key, entry))
                    })
                    .collect::<Result<BTreeMap<Key, Entry>, StateError>>()
            })?;
        let pending = strict::object_field(&map, "pending")
            .ok_or(StateError::BadField("pending"))
            .and_then(|pending| {
                pending
                    .iter()
                    .map(|(key, raw)| {
                        let key = read_file_key(key, "pending")?;
                        let value = strict::object_raw(raw.get())
                            .ok_or(StateError::BadField("pending"))
                            .and_then(read_pending)?;
                        Ok((key, value))
                    })
                    .collect::<Result<BTreeMap<Key, Pending>, StateError>>()
            })?;
        let raw_applying =
            strict::object_field(&map, "applying").ok_or(StateError::BadField("applying"))?;
        let mut applying = BTreeMap::new();
        let mut dropped_receipts = 0;
        for (key, raw) in raw_applying {
            let key = read_file_key(&key, "applying")?;
            let fields = strict::object_raw(raw.get()).ok_or(StateError::BadField("applying"))?;
            if let Some(receipt) = read_applying(fields)? {
                applying.insert(key, receipt);
            } else {
                dropped_receipts += 1;
            }
        }
        let strays = strict::object_field(&map, "strays")
            .ok_or(StateError::BadField("strays"))
            .and_then(|strays| {
                strays
                    .iter()
                    .map(|(path, raw)| {
                        let size =
                            strict::integer_raw(raw.get()).ok_or(StateError::BadField("strays"))?;
                        Ok((path.clone(), size))
                    })
                    .collect::<Result<BTreeMap<String, u64>, StateError>>()
            })?;
        let parked = strict::array(&map, "parked")
            .ok_or(StateError::BadField("parked"))
            .and_then(|parked| {
                parked
                    .iter()
                    .map(|raw| {
                        let park = strict::object_raw(raw.get())
                            .ok_or(StateError::BadField("parked"))
                            .and_then(read_park)?;
                        Ok(park)
                    })
                    .collect::<Result<BTreeMap<(Key, Lane), Park>, StateError>>()
            })?;
        let pause = match strict::raw(&map, "pause").ok_or(StateError::BadField("pause"))? {
            "null" => None,
            text => Some(
                strict::object_raw(text)
                    .ok_or(StateError::BadField("pause"))
                    .and_then(read_pause)?,
            ),
        };
        let bulk_keep = match strict::raw(&map, "bulkKeep") {
            None => BTreeSet::new(),
            Some(text) => strict::array_raw(text)
                .ok_or(StateError::BadField("bulkKeep"))?
                .iter()
                .map(|raw| {
                    strict::string_raw(raw.get())
                        .ok_or(StateError::BadField("bulkKeep"))
                        .and_then(|text| read_file_key(&text, "bulkKeep"))
                })
                .collect::<Result<BTreeSet<Key>, StateError>>()?,
        };
        let opaque_hold = match strict::raw(&map, "opaqueHold") {
            None => BTreeSet::new(),
            Some(text) => strict::array_raw(text)
                .ok_or(StateError::BadField("opaqueHold"))?
                .iter()
                .map(|raw| {
                    strict::string_raw(raw.get())
                        .ok_or(StateError::BadField("opaqueHold"))
                        .and_then(|text| read_file_key(&text, "opaqueHold"))
                })
                .collect::<Result<BTreeSet<Key>, StateError>>()?,
        };
        let adopted_reports = match strict::raw(&map, "adoptedReports") {
            None => BTreeMap::new(),
            Some(text) => strict::object_raw(text)
                .ok_or(StateError::BadField("adoptedReports"))?
                .iter()
                .map(|(path, raw)| {
                    let one = strict::object_raw(raw.get())
                        .ok_or(StateError::BadField("adoptedReports"))?;
                    let id = strict::string(&one, "id")
                        .ok_or(StateError::BadField("adoptedReports"))
                        .and_then(|text| {
                            Ident::parse(&text).ok_or(StateError::BadField("adoptedReports"))
                        })?;
                    let before = read_hash(
                        strict::raw(&one, "before")
                            .ok_or(StateError::BadField("adoptedReports"))?,
                        "adoptedReports",
                    )?;
                    Ok((
                        path.clone(),
                        AdoptedFile {
                            path: path.clone(),
                            id: id.as_str().to_owned(),
                            before,
                        },
                    ))
                })
                .collect::<Result<BTreeMap<String, AdoptedFile>, StateError>>()?,
        };
        let eol_forms = match strict::raw(&map, "eolForms") {
            None => BTreeMap::new(),
            Some(text) => strict::object_raw(text)
                .ok_or(StateError::BadField("eolForms"))?
                .iter()
                .map(|(hash, raw)| {
                    let hash = B3::parse_b64url(hash).ok_or(StateError::BadField("eolForms"))?;
                    let forms: Vec<String> = serde_json::from_str(raw.get())
                        .map_err(|_| StateError::BadField("eolForms"))?;
                    let [lf, crlf] = forms.as_slice() else {
                        return Err(StateError::BadField("eolForms"));
                    };
                    Ok((
                        hash,
                        [
                            B3::parse_b64url(lf).ok_or(StateError::BadField("eolForms"))?,
                            B3::parse_b64url(crlf).ok_or(StateError::BadField("eolForms"))?,
                        ],
                    ))
                })
                .collect::<Result<BTreeMap<B3, [B3; 2]>, StateError>>()?,
        };
        let first_sync = strict::raw(&map, "firstSyncDecision")
            .map(read_first_sync)
            .transpose()?;
        let mut first_sync_cleanup = BTreeSet::new();
        if let Some(raw) = strict::raw(&map, "firstSyncCleanup") {
            const FIELD: &str = "firstSyncCleanup";
            let files: Vec<(String, String)> =
                serde_json::from_str(raw).map_err(|_| StateError::BadField(FIELD))?;
            for (key, hash) in files {
                first_sync_cleanup.insert((
                    read_file_key(&key, FIELD)?,
                    B3::parse_b64url(&hash).ok_or(StateError::BadField(FIELD))?,
                ));
            }
        }
        let mut remote_missing = BTreeSet::new();
        if let Some(raw) = strict::raw(&map, "remoteMissing") {
            for key in strict::array_raw(raw).ok_or(StateError::BadField("remoteMissing"))? {
                let key =
                    strict::string_raw(key.get()).ok_or(StateError::BadField("remoteMissing"))?;
                remote_missing.insert(read_file_key(&key, "remoteMissing")?);
            }
        }
        let history = strict::raw(&map, "historyRead")
            .map(HistoryState::parse)
            .transpose()?
            .unwrap_or_default();
        let activity = strict::raw(&map, "activity")
            .map(VaultActivity::parse)
            .unwrap_or_default();
        let provisional = match strict::raw(&map, "provisional") {
            None | Some("false") => false,
            Some("true") => true,
            Some(_) => return Err(StateError::BadField("provisional")),
        };
        let state = Self {
            history,
            provisional,
            first_sync,
            first_sync_cleanup,
            remote_missing,
            device,
            lamport,
            lease,
            cursor,
            entries,
            pending,
            applying,
            strays,
            parked,
            pause,
            bulk_keep,
            opaque_hold,
            adopted_reports,
            eol_forms,
            activity,
        };
        Ok((state, dropped_receipts))
    }
}

fn read_first_sync(raw: &str) -> Result<FirstSyncDecision, StateError> {
    use crate::plan::FirstSyncAnswer;
    const FIELD: &str = "firstSyncDecision";
    let bad = StateError::BadField(FIELD);
    let object = strict::object_raw(raw).ok_or(bad)?;
    let answer = match strict::raw(&object, "answer").ok_or(bad)? {
        "null" => None,
        r#""keepBoth""# => Some(FirstSyncAnswer::KeepBoth),
        r#""useSynced""# => Some(FirstSyncAnswer::UseSynced),
        r#""useThis""# => Some(FirstSyncAnswer::UseThis),
        _ => return Err(bad),
    };
    let compared_raw =
        strict::array_raw(strict::raw(&object, "compared").ok_or(bad)?).ok_or(bad)?;
    let mut compared = BTreeSet::new();
    for raw in compared_raw {
        let row = strict::object_raw(raw.get()).ok_or(bad)?;
        let text = |key| strict::string(&row, key).ok_or(bad);
        let local_key = text("localKey")?;
        let remote_key = text("remoteKey")?;
        read_file_key(&local_key, FIELD)?;
        read_file_key(&remote_key, FIELD)?;
        let local_hash = match strict::raw(&row, "localHash").ok_or(bad)? {
            "null" => None,
            text => Some(
                strict::string_raw(text)
                    .filter(|hash| B3::parse_b64url(hash).is_some())
                    .ok_or(bad)?,
            ),
        };
        let tomb = match strict::raw(&row, "tomb").ok_or(bad)? {
            "true" => true,
            "false" => false,
            _ => return Err(bad),
        };
        if !compared.insert(FirstSyncRow {
            local_key,
            local_path: text("localPath")?,
            local_hash,
            remote_key,
            remote_path: text("remotePath")?,
            remote_version: text("remoteVersion")?,
            remote_hash: match strict::raw(&row, "remoteHash") {
                None | Some("null") => None,
                Some(raw) => Some(
                    strict::string_raw(raw)
                        .filter(|hash| B3::parse_b64url(hash).is_some())
                        .ok_or(bad)?,
                ),
            },
            tomb,
        }) {
            return Err(bad);
        }
    }
    let mut replacements = BTreeMap::new();
    for (key, raw) in strict::object_field(&object, "replacements").ok_or(bad)? {
        read_file_key(&key, FIELD)?;
        let staged = strict::object_raw(raw.get()).ok_or(bad)?;
        let stamp = read_stamp(strict::raw(&staged, "stamp").ok_or(bad)?, FIELD)?;
        let ident = match strict::raw(&staged, "ident").ok_or(bad)? {
            "null" => None,
            text => Some(
                strict::string_raw(text)
                    .filter(|ident| Ident::parse(ident).is_some())
                    .ok_or(bad)?,
            ),
        };
        replacements.insert(
            key,
            FirstSyncReplacement {
                tomb_counter: stamp.counter,
                tomb_device: stamp.device.as_str().to_owned(),
                path: strict::string(&staged, "path").ok_or(bad)?,
                size: strict::integer(&staged, "size").ok_or(bad)?,
                ident,
            },
        );
    }
    Ok(FirstSyncDecision {
        compared,
        answer,
        replacements,
    })
}

fn read_file_key(text: &str, field: &'static str) -> Result<Key, StateError> {
    Key::parse(text)
        .filter(|key| key.is_file())
        .ok_or(StateError::BadField(field))
}

fn read_stamp(text: &str, field: &'static str) -> Result<Stamp, StateError> {
    let items: Vec<Box<RawValue>> = strict::array_raw(text).ok_or(StateError::BadField(field))?;
    if items.len() != 2 {
        return Err(StateError::BadField(field));
    }
    let counter = strict::integer_raw(items[0].get()).ok_or(StateError::BadField(field))?;
    let device = strict::string_raw(items[1].get())
        .ok_or(StateError::BadField(field))
        .and_then(|text| DeviceId::parse(&text).ok_or(StateError::BadField(field)))?;
    Ok(Stamp { counter, device })
}

fn read_hash(text: &str, field: &'static str) -> Result<B3, StateError> {
    strict::string_raw(text)
        .ok_or(StateError::BadField(field))
        .and_then(|text| B3::parse_b64url(&text).ok_or(StateError::BadField(field)))
}

fn read_entry(map: BTreeMap<String, Box<RawValue>>) -> Result<Entry, StateError> {
    let path = strict::string(&map, "path").ok_or(StateError::BadField("entries"))?;
    let version = strict::string(&map, "version")
        .ok_or(StateError::BadField("entries"))
        .map(Version::new)?;
    let stamp = read_stamp(
        strict::raw(&map, "stamp").ok_or(StateError::BadField("entries"))?,
        "entries",
    )?;
    let base = match strict::raw(&map, "base").ok_or(StateError::BadField("entries"))? {
        "\"tomb\"" => Base::Tomb,
        text => {
            let live = strict::object_raw(text).ok_or(StateError::BadField("entries"))?;
            let blake3 = read_hash(
                strict::raw(&live, "blake3").ok_or(StateError::BadField("entries"))?,
                "entries",
            )?;
            let size = strict::integer(&live, "size").ok_or(StateError::BadField("entries"))?;
            Base::Live { blake3, size }
        }
    };
    let ident = match strict::raw(&map, "ident").ok_or(StateError::BadField("entries"))? {
        "null" => None,
        text => Some(
            strict::string_raw(text)
                .ok_or(StateError::BadField("entries"))
                .and_then(|text| Ident::parse(&text).ok_or(StateError::BadField("entries")))?,
        ),
    };
    let sealed_size = match strict::raw(&map, "sealedSize") {
        None | Some("null") => None,
        Some(text) => Some(strict::integer_raw(text).ok_or(StateError::BadField("entries"))?),
    };
    Ok(Entry {
        path,
        version,
        stamp,
        base,
        ident,
        sealed_size,
    })
}

fn read_pending(map: BTreeMap<String, Box<RawValue>>) -> Result<Pending, StateError> {
    let version = strict::string(&map, "version")
        .ok_or(StateError::BadField("pending"))
        .map(Version::new)?;
    let hold = match strict::raw(&map, "hold").ok_or(StateError::BadField("pending"))? {
        "null" => None,
        text => {
            let hold = strict::object_raw(text).ok_or(StateError::BadField("pending"))?;
            if hold.contains_key("needsUpdate") {
                let app =
                    strict::string(&hold, "needsUpdate").ok_or(StateError::BadField("pending"))?;
                Some(PendingHold::NeedsUpdate { app })
            } else if strict::raw(&hold, "unopenable") == Some("true") {
                Some(PendingHold::Unopenable)
            } else if strict::raw(&hold, "frozen") == Some("true") {
                Some(PendingHold::Frozen)
            } else if strict::raw(&hold, "unparseable") == Some("true") {
                Some(PendingHold::Unparseable)
            } else {
                return Err(StateError::BadField("pending"));
            }
        }
    };
    Ok(Pending { version, hold })
}

fn read_applying(map: BTreeMap<String, Box<RawValue>>) -> Result<Option<Applying>, StateError> {
    if strict::boolean(&map, "own") != Some(true) {
        return Ok(None);
    }
    let version = strict::string(&map, "version")
        .ok_or(StateError::BadField("applying"))
        .map(Version::new)?;
    let stamp = read_stamp(
        strict::raw(&map, "stamp").ok_or(StateError::BadField("applying"))?,
        "applying",
    )?;
    let states = strict::array(&map, "states")
        .ok_or(StateError::BadField("applying"))?
        .iter()
        .map(|raw| {
            let pair: Vec<Box<RawValue>> =
                strict::array_raw(raw.get()).ok_or(StateError::BadField("applying"))?;
            if pair.len() != 2 {
                return Err(StateError::BadField("applying"));
            }
            let path = strict::string_raw(pair[0].get()).ok_or(StateError::BadField("applying"))?;
            let hash = match pair[1].get() {
                "null" => None,
                text => Some(read_hash(text, "applying")?),
            };
            Ok((path, hash))
        })
        .collect::<Result<Vec<(String, Option<B3>)>, StateError>>()?;
    let place = strict::boolean(&map, "place").ok_or(StateError::BadField("applying"))?;
    Ok(Some(Applying {
        version,
        stamp,
        place,
        states,
    }))
}

fn read_status(text: &str, field: &'static str) -> Result<u16, StateError> {
    let status = strict::integer_raw(text).ok_or(StateError::BadField(field))?;
    u16::try_from(status).map_err(|_| StateError::BadField(field))
}

fn read_park(map: BTreeMap<String, Box<RawValue>>) -> Result<((Key, Lane), Park), StateError> {
    let key = strict::string(&map, "key")
        .ok_or(StateError::BadField("parked"))
        .and_then(|text| Key::parse(&text).ok_or(StateError::BadField("parked")))?;
    let lane = match strict::string(&map, "lane")
        .ok_or(StateError::BadField("parked"))?
        .as_str()
    {
        "writes" => Lane::Writes,
        "reads" => Lane::Reads,
        _ => return Err(StateError::BadField("parked")),
    };
    let status = read_status(
        strict::raw(&map, "status").ok_or(StateError::BadField("parked"))?,
        "parked",
    )?;
    let max = match strict::raw(&map, "max").ok_or(StateError::BadField("parked"))? {
        "null" => None,
        text => Some(strict::integer_raw(text).ok_or(StateError::BadField("parked"))?),
    };
    let app = strict::string(&map, "app").ok_or(StateError::BadField("parked"))?;
    Ok(((key, lane), Park { status, max, app }))
}

fn read_pause(map: BTreeMap<String, Box<RawValue>>) -> Result<Pause, StateError> {
    if map.contains_key("bulkDelete") {
        let bulk = strict::object_field(&map, "bulkDelete").ok_or(StateError::BadField("pause"))?;
        let keys = strict::array(&bulk, "keys")
            .ok_or(StateError::BadField("pause"))?
            .iter()
            .map(|raw| {
                strict::string_raw(raw.get())
                    .ok_or(StateError::BadField("pause"))
                    .and_then(|text| read_file_key(&text, "pause"))
            })
            .collect::<Result<Vec<Key>, StateError>>()?;
        return Ok(Pause::BulkDelete { keys });
    }
    if map.contains_key("firstSync") {
        let first = strict::object_field(&map, "firstSync").ok_or(StateError::BadField("pause"))?;
        let n = strict::integer(&first, "n").ok_or(StateError::BadField("pause"))?;
        return Ok(Pause::FirstSync { n });
    }
    if strict::raw(&map, "differentBook") == Some("true") {
        return Ok(Pause::DifferentBook);
    }
    if map.contains_key("noResend") {
        let no = strict::object_field(&map, "noResend").ok_or(StateError::BadField("pause"))?;
        let status = read_status(
            strict::raw(&no, "status").ok_or(StateError::BadField("pause"))?,
            "pause",
        )?;
        let app = strict::string(&no, "app").ok_or(StateError::BadField("pause"))?;
        return Ok(Pause::NoResend { status, app });
    }
    Err(StateError::BadField("pause"))
}

fn to_text(map: serde_json::Map<String, serde_json::Value>) -> String {
    serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_default()
}

impl DeviceState {
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut top = serde_json::Map::new();
        top.insert("format".to_owned(), serde_json::Value::from(FORMAT));
        top.insert(
            "device".to_owned(),
            serde_json::Value::from(self.device.as_str()),
        );
        top.insert("floor".to_owned(), serde_json::Value::from(self.floor));
        if let Some(day) = &self.day {
            let mut bound = serde_json::Map::new();
            bound.insert("utcDay".to_owned(), serde_json::Value::from(day.utc_day));
            bound.insert("reserved".to_owned(), serde_json::Value::from(day.reserved));
            top.insert("day".to_owned(), serde_json::Value::Object(bound));
        }
        if let Some(id) = &self.hosted_device_id {
            top.insert(
                "hostedDeviceId".to_owned(),
                serde_json::Value::from(id.as_str()),
            );
        }
        to_text(top)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, StateError> {
        let map = strict::object(bytes).ok_or(StateError::NotJson)?;
        if strict::integer(&map, "format") != Some(FORMAT) {
            return Err(StateError::UnknownFormat);
        }
        let device = strict::string(&map, "device")
            .ok_or(StateError::BadField("device"))
            .and_then(|text| DeviceId::parse(&text).ok_or(StateError::BadField("device")))?;
        let floor = strict::integer(&map, "floor").ok_or(StateError::BadField("floor"))?;
        let day = match strict::raw(&map, "day") {
            None | Some("null") => None,
            Some(_) => {
                let bound = strict::object_field(&map, "day").ok_or(StateError::BadField("day"))?;
                let utc_day =
                    strict::integer(&bound, "utcDay").ok_or(StateError::BadField("day"))?;
                let reserved =
                    strict::integer(&bound, "reserved").ok_or(StateError::BadField("day"))?;
                Some(DayBound { utc_day, reserved })
            }
        };
        let hosted_device_id = match strict::raw(&map, "hostedDeviceId") {
            None | Some("null") => None,
            Some(_) => Some(
                strict::string(&map, "hostedDeviceId")
                    .filter(|id| !id.is_empty())
                    .ok_or(StateError::BadField("hostedDeviceId"))?,
            ),
        };
        Ok(Self {
            device,
            floor,
            day,
            hosted_device_id,
        })
    }
}

#[cfg(test)]
mod tests;
