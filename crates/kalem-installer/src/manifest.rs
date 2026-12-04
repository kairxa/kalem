use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use url::Url;

use crate::config::{Channel, EditionConfig, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES};
use crate::error::InstallerError;
use crate::policy::{validate_channel_version, validate_download_url};

const TARGET_NSIS: &str = "windows-x86_64-nsis";
const TARGET_FALLBACK: &str = "windows-x86_64";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseManifest {
    pub channel: Channel,
    pub version: String,
    pub url: Url,
    pub signature: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    platforms: BTreeMap<String, RawPlatform>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct RawPlatform {
    url: String,
    signature: String,
}

struct NoDuplicateKeys;

impl<'de> DeserializeSeed<'de> for NoDuplicateKeys {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(NoDuplicateVisitor)
    }
}

struct NoDuplicateVisitor;

impl<'de> Visitor<'de> for NoDuplicateVisitor {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("valid JSON with no duplicate object keys")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(NoDuplicateKeys)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(serde::de::Error::custom(format!(
                    "duplicate JSON key '{key}'"
                )));
            }
            map.next_value_seed(NoDuplicateKeys)?;
        }
        Ok(())
    }
}

fn check_no_duplicate_keys(bytes: &[u8]) -> Result<(), InstallerError> {
    let mut de = serde_json::Deserializer::from_slice(bytes);
    NoDuplicateKeys
        .deserialize(&mut de)
        .map_err(|e| InstallerError::InvalidManifest(e.to_string()))?;
    de.end()
        .map_err(|e| InstallerError::InvalidManifest(e.to_string()))
}

pub fn parse_manifest(
    bytes: &[u8],
    channel: Channel,
    edition: &EditionConfig,
) -> Result<ReleaseManifest, InstallerError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(InstallerError::ManifestTooLarge {
            limit: MAX_MANIFEST_BYTES,
        });
    }
    check_no_duplicate_keys(bytes)?;
    let raw: RawManifest = serde_json::from_slice(bytes)
        .map_err(|e| InstallerError::InvalidManifest(e.to_string()))?;

    validate_channel_version(channel, &raw.version, edition.min_version)?;

    let nsis = raw.platforms.get(TARGET_NSIS);
    let fallback = raw.platforms.get(TARGET_FALLBACK);
    let platform = match (nsis, fallback) {
        (Some(a), Some(b)) => {
            if a.url != b.url || a.signature.trim() != b.signature.trim() {
                return Err(InstallerError::PlatformMismatch);
            }
            a
        }
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return Err(InstallerError::MissingPlatform),
    };

    let url = validate_download_url(&platform.url, channel, &raw.version, edition)?;
    let signature = platform.signature.trim().to_string();
    if signature.is_empty() || signature.len() > MAX_SIGNATURE_BYTES {
        return Err(InstallerError::InvalidSignature(
            "signature is empty or exceeds maximum length".into(),
        ));
    }

    Ok(ReleaseManifest {
        channel,
        version: raw.version,
        url,
        signature,
        notes: raw.notes,
        pub_date: raw.pub_date,
    })
}
