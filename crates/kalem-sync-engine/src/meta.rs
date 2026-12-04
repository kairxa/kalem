use std::collections::BTreeMap;
use std::fmt;

use serde_json::value::RawValue;
use zeroize::Zeroizing;

use crate::crypto::encoding::{from_b64url, to_b64url};
use crate::crypto::ids::{decode_id, iid, is_ident, oid};
use crate::crypto::secret::{IdentKey, NameKey, ProjectKey};
use crate::model::{B3, DeviceId, Ident, Key, Stamp};
use crate::strict;

pub const RULE: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Invalid,
    Newer,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid => write!(f, "invalid meta"),
            Self::Newer => write!(f, "a newer format"),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct FileMeta {
    pub path: String,
    pub stamp: Stamp,
    pub base: Option<Stamp>,
    pub size: u64,
    pub blake3: B3,
    pub deflate: bool,
    pub blob: Option<BlobRef>,
    pub ident: Option<Ident>,
    pub rule: u64,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct BlobRef {
    pub id: String,
    pub size: u64,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct TombMeta {
    pub path: String,
    pub stamp: Stamp,
    pub base: Option<Stamp>,
    pub ident: Option<Ident>,
    pub rule: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobMeta {
    pub size: u64,
    pub deflate: bool,
}

pub struct ProjectMeta {
    pub pk: ProjectKey,
    pub project_id: String,
    pub title: String,
}

#[cfg(test)]
impl fmt::Debug for ProjectMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectMeta")
            .field("pk", &"(redacted)")
            .field("project_id", &self.project_id)
            .field("title", &self.title)
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Meta {
    File(FileMeta),
    Tomb(TombMeta),
    Blob(BlobMeta),
}

fn stamp_json(stamp: &Stamp) -> serde_json::Value {
    serde_json::Value::Array(vec![
        serde_json::Value::from(stamp.counter),
        serde_json::Value::from(stamp.device.as_str()),
    ])
}

fn to_bytes(map: serde_json::Map<String, serde_json::Value>) -> Vec<u8> {
    serde_json::to_vec(&serde_json::Value::Object(map)).unwrap_or_default()
}

#[must_use]
pub fn build_file(meta: &FileMeta) -> Vec<u8> {
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("kind".to_owned(), serde_json::Value::from("file"));
    map.insert(
        "path".to_owned(),
        serde_json::Value::from(meta.path.as_str()),
    );
    map.insert("stamp".to_owned(), stamp_json(&meta.stamp));
    map.insert(
        "base".to_owned(),
        meta.base
            .as_ref()
            .map_or(serde_json::Value::Null, stamp_json),
    );
    map.insert("size".to_owned(), serde_json::Value::from(meta.size));
    map.insert(
        "blake3".to_owned(),
        serde_json::Value::from(meta.blake3.to_b64url()),
    );
    map.insert("deflate".to_owned(), serde_json::Value::from(meta.deflate));
    map.insert(
        "blob".to_owned(),
        meta.blob
            .as_ref()
            .map_or(serde_json::Value::Null, |pointer| {
                let mut blob = serde_json::Map::new();
                blob.insert(
                    "id".to_owned(),
                    serde_json::Value::from(pointer.id.as_str()),
                );
                blob.insert("size".to_owned(), serde_json::Value::from(pointer.size));
                serde_json::Value::Object(blob)
            }),
    );
    map.insert(
        "ident".to_owned(),
        meta.ident
            .as_ref()
            .map_or(serde_json::Value::Null, |ident| {
                serde_json::Value::from(ident.as_str())
            }),
    );
    map.insert("rule".to_owned(), serde_json::Value::from(meta.rule));
    to_bytes(map)
}

#[must_use]
pub fn build_tomb(meta: &TombMeta) -> Vec<u8> {
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("kind".to_owned(), serde_json::Value::from("tomb"));
    map.insert(
        "path".to_owned(),
        serde_json::Value::from(meta.path.as_str()),
    );
    map.insert("stamp".to_owned(), stamp_json(&meta.stamp));
    map.insert(
        "base".to_owned(),
        meta.base
            .as_ref()
            .map_or(serde_json::Value::Null, stamp_json),
    );
    map.insert(
        "ident".to_owned(),
        meta.ident
            .as_ref()
            .map_or(serde_json::Value::Null, |ident| {
                serde_json::Value::from(ident.as_str())
            }),
    );
    map.insert("rule".to_owned(), serde_json::Value::from(meta.rule));
    to_bytes(map)
}

#[must_use]
pub fn build_blob(meta: &BlobMeta) -> Vec<u8> {
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("kind".to_owned(), serde_json::Value::from("blob"));
    map.insert("size".to_owned(), serde_json::Value::from(meta.size));
    map.insert("deflate".to_owned(), serde_json::Value::from(meta.deflate));
    to_bytes(map)
}

#[must_use]
pub fn build_project(meta: &ProjectMeta) -> Vec<u8> {
    let mut map = serde_json::Map::new();
    map.insert("v".to_owned(), serde_json::Value::from(1u64));
    map.insert("kind".to_owned(), serde_json::Value::from("project"));
    map.insert(
        "pk".to_owned(),
        serde_json::Value::from(to_b64url(meta.pk.expose())),
    );
    map.insert(
        "projectId".to_owned(),
        serde_json::Value::from(meta.project_id.as_str()),
    );
    map.insert(
        "title".to_owned(),
        serde_json::Value::from(meta.title.as_str()),
    );
    to_bytes(map)
}

fn stamp_raw(text: &str) -> Result<Stamp, Refusal> {
    let items: Vec<Box<RawValue>> = strict::array_raw(text).ok_or(Refusal::Invalid)?;
    if items.len() != 2 {
        return Err(Refusal::Invalid);
    }
    let counter = strict::integer_raw(items[0].get()).ok_or(Refusal::Invalid)?;
    let device = strict::string_raw(items[1].get()).ok_or(Refusal::Invalid)?;
    let device = DeviceId::parse(&device).ok_or(Refusal::Invalid)?;
    Ok(Stamp { counter, device })
}

fn base_field(map: &BTreeMap<String, Box<RawValue>>) -> Result<Option<Stamp>, Refusal> {
    let text = strict::raw(map, "base").ok_or(Refusal::Invalid)?;
    if text == "null" {
        return Ok(None);
    }
    stamp_raw(text).map(Some)
}

fn ident_field(map: &BTreeMap<String, Box<RawValue>>) -> Result<Option<Ident>, Refusal> {
    ident_raw(strict::raw(map, "ident").ok_or(Refusal::Invalid)?)
}

pub(crate) fn ident_raw(text: &str) -> Result<Option<Ident>, Refusal> {
    if text == "null" {
        return Ok(None);
    }
    let ident = strict::string_raw(text).ok_or(Refusal::Invalid)?;
    Ident::parse(&ident).map(Some).ok_or(Refusal::Invalid)
}

fn rule_field(map: &BTreeMap<String, Box<RawValue>>) -> Result<u64, Refusal> {
    let rule = strict::integer(map, "rule").ok_or(Refusal::Invalid)?;
    if rule == 0 {
        return Err(Refusal::Invalid);
    }
    if rule > RULE {
        return Err(Refusal::Newer);
    }
    Ok(rule)
}

pub(crate) fn check_binding(
    key: &Key,
    path: &str,
    ident: Option<&Ident>,
    name_key: &NameKey,
    ident_key: &IdentKey,
) -> Result<(), Refusal> {
    let id = match ident {
        Some(found) => iid(ident_key, found.as_str()),
        None => oid(name_key, path),
    };
    if key.id() == id {
        Ok(())
    } else {
        Err(Refusal::Invalid)
    }
}

fn read_file_meta(
    map: &BTreeMap<String, Box<RawValue>>,
    key: &Key,
    name_key: &NameKey,
    ident_key: &IdentKey,
) -> Result<FileMeta, Refusal> {
    let rule = rule_field(map)?;
    let path = strict::string(map, "path").ok_or(Refusal::Invalid)?;
    let stamp = stamp_raw(strict::raw(map, "stamp").ok_or(Refusal::Invalid)?)?;
    let base = base_field(map)?;
    let size = strict::integer(map, "size").ok_or(Refusal::Invalid)?;
    let blake3 = strict::string(map, "blake3").ok_or(Refusal::Invalid)?;
    let blake3 = B3::parse_b64url(&blake3).ok_or(Refusal::Invalid)?;
    let deflate = strict::boolean(map, "deflate").ok_or(Refusal::Invalid)?;
    let blob = match strict::raw(map, "blob").ok_or(Refusal::Invalid)? {
        "null" => None,
        text => {
            let pointer = strict::object_raw(text).ok_or(Refusal::Invalid)?;
            let id = strict::string(&pointer, "id").ok_or(Refusal::Invalid)?;
            if decode_id(&id).is_none() {
                return Err(Refusal::Invalid);
            }
            let size = strict::integer(&pointer, "size").ok_or(Refusal::Invalid)?;
            Some(BlobRef { id, size })
        }
    };
    let ident = ident_field(map)?;
    check_binding(key, &path, ident.as_ref(), name_key, ident_key)?;
    Ok(FileMeta {
        path,
        stamp,
        base,
        size,
        blake3,
        deflate,
        blob,
        ident,
        rule,
    })
}

fn read_tomb_meta(
    map: &BTreeMap<String, Box<RawValue>>,
    key: &Key,
    name_key: &NameKey,
    ident_key: &IdentKey,
) -> Result<TombMeta, Refusal> {
    let rule = rule_field(map)?;
    let path = strict::string(map, "path").ok_or(Refusal::Invalid)?;
    let stamp = stamp_raw(strict::raw(map, "stamp").ok_or(Refusal::Invalid)?)?;
    let base = base_field(map)?;
    let ident = ident_field(map)?;
    check_binding(key, &path, ident.as_ref(), name_key, ident_key)?;
    Ok(TombMeta {
        path,
        stamp,
        base,
        ident,
        rule,
    })
}

pub fn read(
    meta: &[u8],
    key: &Key,
    name_key: &NameKey,
    ident_key: &IdentKey,
) -> Result<Meta, Refusal> {
    let map = strict::object(meta).ok_or(Refusal::Invalid)?;
    if strict::raw(&map, "v") != Some("1") {
        return Err(Refusal::Invalid);
    }
    let kind = strict::string(&map, "kind").ok_or(Refusal::Invalid)?;
    match kind.as_str() {
        "file" => {
            if !key.is_file() {
                return Err(Refusal::Invalid);
            }
            read_file_meta(&map, key, name_key, ident_key).map(Meta::File)
        }
        "tomb" => {
            if !key.is_file() {
                return Err(Refusal::Invalid);
            }
            read_tomb_meta(&map, key, name_key, ident_key).map(Meta::Tomb)
        }
        "blob" => {
            if key.is_file() {
                return Err(Refusal::Invalid);
            }
            let size = strict::integer(&map, "size").ok_or(Refusal::Invalid)?;
            let deflate = strict::boolean(&map, "deflate").ok_or(Refusal::Invalid)?;
            Ok(Meta::Blob(BlobMeta { size, deflate }))
        }
        _ => Err(Refusal::Newer),
    }
}

pub fn read_project(meta: &[u8]) -> Result<ProjectMeta, Refusal> {
    let map = strict::object(meta).ok_or(Refusal::Invalid)?;
    if strict::raw(&map, "v") != Some("1") {
        return Err(Refusal::Invalid);
    }
    match strict::string(&map, "kind")
        .ok_or(Refusal::Invalid)?
        .as_str()
    {
        "project" => {}
        "file" | "tomb" | "blob" => return Err(Refusal::Invalid),
        _ => return Err(Refusal::Newer),
    }
    let pk = strict::string(&map, "pk").ok_or(Refusal::Invalid)?;
    let pk = from_b64url(&pk).ok_or(Refusal::Invalid)?;
    if pk.len() != 32 {
        return Err(Refusal::Invalid);
    }
    let mut bytes = Zeroizing::new([0u8; 32]);
    bytes.copy_from_slice(&pk);
    let project_id = strict::string(&map, "projectId").ok_or(Refusal::Invalid)?;
    if !is_ident(&project_id) {
        return Err(Refusal::Invalid);
    }
    let title = strict::string(&map, "title").ok_or(Refusal::Invalid)?;
    Ok(ProjectMeta {
        pk: ProjectKey::from_bytes(bytes),
        project_id,
        title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive::{ident_key, name_key};
    use crate::crypto::secret::ProjectKey as SecretProjectKey;

    fn keys() -> (NameKey, IdentKey) {
        let pk = SecretProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
        (name_key(&pk), ident_key(&pk))
    }

    fn device() -> DeviceId {
        DeviceId::parse("abcdefgh").expect("a test device")
    }

    fn stamp() -> Stamp {
        Stamp {
            counter: 3,
            device: device(),
        }
    }

    fn file_meta() -> FileMeta {
        FileMeta {
            path: "manuscript/scene.md".to_owned(),
            stamp: stamp(),
            base: None,
            size: 5,
            blake3: B3::of(b"hello"),
            deflate: false,
            blob: None,
            ident: Ident::parse("k7f3q2xd"),
            rule: RULE,
        }
    }

    fn key_for(meta: &FileMeta) -> Key {
        let (name, ident) = keys();
        let id = match &meta.ident {
            Some(found) => iid(&ident, found.as_str()),
            None => oid(&name, &meta.path),
        };
        Key::parse(&format!("f/{id}")).expect("a test key")
    }

    fn read_file(text: &str) -> Result<Meta, Refusal> {
        let meta = file_meta();
        let key = key_for(&meta);
        let (name, ident) = keys();
        read(text.as_bytes(), &key, &name, &ident)
    }

    fn swapped(from: &str, to: &str) -> String {
        let text = String::from_utf8(build_file(&file_meta())).expect("UTF-8 meta");
        assert!(text.contains(from), "fixture holds {from:?}: {text}");
        text.replacen(from, to, 1)
    }

    #[test]
    fn file_roundtrip() {
        let (name, ident) = keys();
        let mut meta = file_meta();
        meta.base = Some(Stamp {
            counter: 2,
            device: device(),
        });
        let key = key_for(&meta);
        assert_eq!(
            read(&build_file(&meta), &key, &name, &ident),
            Ok(Meta::File(meta))
        );
        let meta = FileMeta {
            path: "research/note.md".to_owned(),
            stamp: stamp(),
            base: None,
            size: 100,
            blake3: B3::of(&[9u8; 100]),
            deflate: true,
            blob: Some(BlobRef {
                id: "a".repeat(26),
                size: 100,
            }),
            ident: None,
            rule: RULE,
        };
        let key = key_for(&meta);
        assert_eq!(
            read(&build_file(&meta), &key, &name, &ident),
            Ok(Meta::File(meta))
        );
    }

    #[test]
    fn tomb_blob_and_project_roundtrip() {
        let (name, ident) = keys();
        let tomb = TombMeta {
            path: "manuscript/scene.md".to_owned(),
            stamp: stamp(),
            base: Some(stamp()),
            ident: Ident::parse("a-b"),
            rule: RULE,
        };
        let id = iid(&ident, "a-b");
        let key = Key::parse(&format!("f/{id}")).expect("a test key");
        assert_eq!(
            read(&build_tomb(&tomb), &key, &name, &ident),
            Ok(Meta::Tomb(tomb))
        );
        let blob = BlobMeta {
            size: 200_000,
            deflate: true,
        };
        let key = Key::parse(&format!("b/{}", "a".repeat(26))).expect("a test key");
        assert_eq!(
            read(&build_blob(&blob), &key, &name, &ident),
            Ok(Meta::Blob(blob))
        );
        let project = ProjectMeta {
            pk: SecretProjectKey::from_bytes(Zeroizing::new([0x11u8; 32])),
            project_id: "a1b2c3d4".to_owned(),
            title: "My Book".to_owned(),
        };
        let back = read_project(&build_project(&project)).expect("project meta");
        assert_eq!(back.pk.expose(), project.pk.expose());
        assert_eq!(back.project_id, project.project_id);
        assert_eq!(back.title, project.title);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let (name, ident) = keys();
        let file = file_meta();
        let key = key_for(&file);
        let mut text = String::from_utf8(build_file(&file)).expect("UTF-8 meta");
        text.pop();
        text.push_str(r#","zzz":[1,{"a":null}],"future":"x"}"#);
        assert_eq!(
            read(text.as_bytes(), &key, &name, &ident),
            Ok(Meta::File(file))
        );
        let tomb = TombMeta {
            path: "p".to_owned(),
            stamp: stamp(),
            base: None,
            ident: None,
            rule: RULE,
        };
        let id = oid(&name, "p");
        let key = Key::parse(&format!("f/{id}")).expect("a test key");
        let mut text = String::from_utf8(build_tomb(&tomb)).expect("UTF-8 meta");
        text.pop();
        text.push_str(r#","zzz":1}"#);
        assert_eq!(
            read(text.as_bytes(), &key, &name, &ident),
            Ok(Meta::Tomb(tomb))
        );
        let blob = BlobMeta {
            size: 1,
            deflate: false,
        };
        let key = Key::parse(&format!("b/{}", "a".repeat(26))).expect("a test key");
        let mut text = String::from_utf8(build_blob(&blob)).expect("UTF-8 meta");
        text.pop();
        text.push_str(r#","rule":2,"zzz":1}"#);
        assert_eq!(
            read(text.as_bytes(), &key, &name, &ident),
            Ok(Meta::Blob(blob))
        );
        let project = ProjectMeta {
            pk: SecretProjectKey::from_bytes(Zeroizing::new([0x22u8; 32])),
            project_id: "p1".to_owned(),
            title: "t".to_owned(),
        };
        let mut text = String::from_utf8(build_project(&project)).expect("UTF-8 meta");
        text.pop();
        text.push_str(r#","zzz":1}"#);
        let back = read_project(text.as_bytes()).expect("project meta");
        assert_eq!(back.project_id, "p1");
    }

    #[test]
    fn integer_spellings_are_refused() {
        for size in ["1.0", "01", "-0", "9007199254740992"] {
            let text = swapped("\"size\":5", &format!("\"size\":{size}"));
            assert_eq!(read_file(&text), Err(Refusal::Invalid), "size {size}");
        }
        for counter in ["1.0", "01", "-0"] {
            let text = swapped("[3,\"abcdefgh\"]", &format!("[{counter},\"abcdefgh\"]"));
            assert_eq!(read_file(&text), Err(Refusal::Invalid), "counter {counter}");
        }
    }

    #[test]
    fn bad_paths_stamps_and_hashes_are_refused() {
        let text = swapped("\"path\":\"manuscript/scene.md\"", "\"path\":7");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        for device in ["ABCDEFGH", "abcdefg", "abcdefghi", "abcd-efg"] {
            let text = swapped("[3,\"abcdefgh\"]", &format!("[3,\"{device}\"]"));
            assert_eq!(read_file(&text), Err(Refusal::Invalid), "device {device}");
        }
        let text = swapped("[3,\"abcdefgh\"]", "[3]");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        let text = swapped("\"base\":null", "\"base\":7");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        let text = swapped(
            &format!("\"blake3\":\"{}\"", B3::of(b"hello").to_b64url()),
            "\"blake3\":\"AA\"",
        );
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        let mut meta = file_meta();
        meta.blob = Some(BlobRef {
            id: "a".repeat(26),
            size: 5,
        });
        let text = String::from_utf8(build_file(&meta)).expect("UTF-8 meta");
        let bad_id = text.replacen(&"a".repeat(26), &"b".repeat(26), 1);
        assert_eq!(read_file(&bad_id), Err(Refusal::Invalid));
        let bad_size = text.replacen("\"size\":5}", "\"size\":1.0}", 1);
        assert_eq!(read_file(&bad_size), Err(Refusal::Invalid));
    }

    #[test]
    fn binding_refusals() {
        let (name, ident) = keys();
        let mut meta = file_meta();
        meta.ident = None;
        let id = iid(&ident, "k7f3q2xd");
        let key = Key::parse(&format!("f/{id}")).expect("a test key");
        assert_eq!(
            read(&build_file(&meta), &key, &name, &ident),
            Err(Refusal::Invalid)
        );
        let meta = file_meta();
        let id = oid(&name, &meta.path);
        let key = Key::parse(&format!("f/{id}")).expect("a test key");
        assert_eq!(
            read(&build_file(&meta), &key, &name, &ident),
            Err(Refusal::Invalid)
        );
        let id = iid(&ident, "another");
        let key = Key::parse(&format!("f/{id}")).expect("a test key");
        assert_eq!(
            read(&build_file(&meta), &key, &name, &ident),
            Err(Refusal::Invalid)
        );
        let long = "a".repeat(65);
        for bad_ident in ["", long.as_str(), "ch1/scene"] {
            let text = swapped(
                "\"ident\":\"k7f3q2xd\"",
                &format!("\"ident\":{bad_ident:?}"),
            );
            assert_eq!(
                read_file(&text),
                Err(Refusal::Invalid),
                "ident {bad_ident:?}"
            );
        }
        let text = swapped("\"ident\":\"k7f3q2xd\"", "\"ident\":7");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        for rule in ["0", "\"1\"", "1.0"] {
            let text = swapped("\"rule\":1", &format!("\"rule\":{rule}"));
            assert_eq!(read_file(&text), Err(Refusal::Invalid), "rule {rule}");
        }
        let text = swapped("\"rule\":1", "\"rule\":2");
        assert_eq!(read_file(&text), Err(Refusal::Newer));
        let text =
            swapped("\"rule\":1", "\"rule\":2").replacen("\"path\":", "\"path\":7,\"dropped\":", 1);
        assert_eq!(read_file(&text), Err(Refusal::Newer));
    }

    #[test]
    fn newer_and_invalid() {
        let text = swapped("\"kind\":\"file\"", "\"kind\":\"weird\"");
        assert_eq!(read_file(&text), Err(Refusal::Newer));
        let text = swapped("\"kind\":\"file\",", "");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        let text = swapped("\"kind\":\"file\"", "\"kind\":7");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        let text = swapped("\"v\":1", "\"v\":2");
        assert_eq!(read_file(&text), Err(Refusal::Invalid));
        let (name, ident) = keys();
        let file = file_meta();
        let key = Key::parse(&format!("b/{}", "a".repeat(26))).expect("a test key");
        assert_eq!(
            read(&build_file(&file), &key, &name, &ident),
            Err(Refusal::Invalid)
        );
        let blob = BlobMeta {
            size: 1,
            deflate: false,
        };
        let key = key_for(&file);
        assert_eq!(
            read(&build_blob(&blob), &key, &name, &ident),
            Err(Refusal::Invalid)
        );
        assert_eq!(read_file("[1]"), Err(Refusal::Invalid));
    }

    #[test]
    fn project_refusals() {
        let project = ProjectMeta {
            pk: SecretProjectKey::from_bytes(Zeroizing::new([0x33u8; 32])),
            project_id: "a1b2c3d4".to_owned(),
            title: "t".to_owned(),
        };
        let text = String::from_utf8(build_project(&project)).expect("UTF-8 meta");
        let bad_pk = text.replacen(
            &format!("\"pk\":\"{}\"", to_b64url(&[0x33u8; 32])),
            "\"pk\":\"AA\"",
            1,
        );
        assert!(matches!(
            read_project(bad_pk.as_bytes()),
            Err(Refusal::Invalid)
        ));
        let bad_id = text.replacen(
            "\"projectId\":\"a1b2c3d4\"",
            "\"projectId\":\"has space\"",
            1,
        );
        assert!(matches!(
            read_project(bad_id.as_bytes()),
            Err(Refusal::Invalid)
        ));
        let bad_title = text.replacen("\"title\":\"t\"", "\"title\":7", 1);
        assert!(matches!(
            read_project(bad_title.as_bytes()),
            Err(Refusal::Invalid)
        ));
        let newer = text.replacen("\"kind\":\"project\"", "\"kind\":\"directory\"", 1);
        assert!(matches!(
            read_project(newer.as_bytes()),
            Err(Refusal::Newer)
        ));
        let wrong_kind = text.replacen("\"kind\":\"project\"", "\"kind\":\"file\"", 1);
        assert!(matches!(
            read_project(wrong_kind.as_bytes()),
            Err(Refusal::Invalid)
        ));
    }
}
