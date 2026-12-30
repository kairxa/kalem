use std::fmt;

use zeroize::Zeroizing;

pub use crate::crypto::Sealed;
use crate::crypto::envelope::{self, Context, SealError};
use crate::crypto::ids::{bid, iid, oid};
use crate::crypto::secret::{AccountKey, BlobKey, ContentKey, IdentKey, NameKey};
use crate::meta::{self, BlobMeta, FileMeta, ProjectMeta, Refusal, TombMeta};
use crate::model::{B3, IdentOf, Key};

pub struct VaultKeys {
    pub rpid: String,
    pub content: ContentKey,
    pub name: NameKey,
    pub blob: BlobKey,
    pub ident: IdentKey,
}

impl VaultKeys {
    #[must_use]
    pub fn key_of(&self, path: &str, ident: &IdentOf) -> Key {
        let id = match ident {
            IdentOf::Id(found) | IdentOf::Unparseable { ident: Some(found) } => {
                iid(&self.ident, found.as_str())
            }
            IdentOf::Out | IdentOf::NoId | IdentOf::Unparseable { ident: None } => {
                oid(&self.name, path)
            }
        };
        Key::parse(&format!("f/{id}")).expect("an oid or iid is always a valid key")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealFail {
    Seal(SealError),
    ContentMismatch,
    KeyMismatch,
}

impl fmt::Display for SealFail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Seal(error) => write!(f, "{error}"),
            Self::ContentMismatch => write!(f, "the content does not match the meta"),
            Self::KeyMismatch => write!(f, "the key does not fit the kind"),
        }
    }
}

impl std::error::Error for SealFail {}

pub(crate) fn seal_with(
    key: &[u8; 32],
    ctx: &Context,
    meta: &[u8],
    payload: &[u8],
) -> Result<Sealed, SealError> {
    Sealed::seal(key, ctx, meta, payload)
}

pub(crate) const DEFLATE_LEVEL: u8 = 6;

fn deflate_payload(deflate: bool, content: &[u8]) -> Vec<u8> {
    if deflate {
        miniz_oxide::deflate::compress_to_vec(content, DEFLATE_LEVEL)
    } else {
        content.to_vec()
    }
}

fn file_payload(meta: &FileMeta, content: &[u8]) -> Result<Vec<u8>, SealFail> {
    if meta.blob.is_some() {
        if content.is_empty() {
            return Ok(Vec::new());
        }
        return Err(SealFail::ContentMismatch);
    }
    if content.len() as u64 != meta.size || B3::of(content) != meta.blake3 {
        return Err(SealFail::ContentMismatch);
    }
    Ok(deflate_payload(meta.deflate, content))
}

pub fn seal_file(
    keys: &VaultKeys,
    key: &Key,
    meta: &FileMeta,
    content: &[u8],
) -> Result<Sealed, SealFail> {
    if !key.is_file() {
        return Err(SealFail::KeyMismatch);
    }
    let payload = file_payload(meta, content)?;
    let ctx = Context::new("file", &keys.rpid, key.as_str());
    seal_with(
        keys.content.expose(),
        &ctx,
        &meta::build_file(meta),
        &payload,
    )
    .map_err(SealFail::Seal)
}

pub fn seal_tomb(keys: &VaultKeys, key: &Key, meta: &TombMeta) -> Result<Sealed, SealFail> {
    if !key.is_file() {
        return Err(SealFail::KeyMismatch);
    }
    let ctx = Context::new("file", &keys.rpid, key.as_str());
    seal_with(keys.content.expose(), &ctx, &meta::build_tomb(meta), &[]).map_err(SealFail::Seal)
}

pub fn seal_blob(
    keys: &VaultKeys,
    key: &Key,
    meta: &BlobMeta,
    content: &[u8],
) -> Result<Sealed, SealFail> {
    if key.is_file() || key.id() != bid(&keys.blob, content) {
        return Err(SealFail::KeyMismatch);
    }
    if content.len() as u64 != meta.size {
        return Err(SealFail::ContentMismatch);
    }
    let payload = deflate_payload(meta.deflate, content);
    let ctx = Context::new("blob", &keys.rpid, key.as_str());
    seal_with(
        keys.content.expose(),
        &ctx,
        &meta::build_blob(meta),
        &payload,
    )
    .map_err(SealFail::Seal)
}

pub fn seal_project(
    account: &AccountKey,
    rpid: &str,
    meta: &ProjectMeta,
) -> Result<Sealed, SealFail> {
    let ctx = Context::new("project", rpid, "k/project");
    seal_with(account.expose(), &ctx, &meta::build_project(meta), &[]).map_err(SealFail::Seal)
}

fn check_version(object: &[u8]) -> Result<(), Refusal> {
    if object.len() > 4 {
        if object[4] == 0 {
            return Err(Refusal::Invalid);
        }
        if object[4] > 1 {
            return Err(Refusal::Newer);
        }
    }
    Ok(())
}

pub(crate) fn envelope_refusal(e: envelope::OpenError) -> Refusal {
    if e.newer {
        Refusal::Newer
    } else {
        Refusal::Invalid
    }
}

fn inflate_capped(deflate: bool, payload: &[u8], size: u64) -> Result<Vec<u8>, Refusal> {
    if !deflate {
        return Ok(payload.to_vec());
    }
    let limit = usize::try_from(size.saturating_add(1)).map_err(|_| Refusal::Invalid)?;
    let content = miniz_oxide::inflate::decompress_to_vec_with_limit(payload, limit)
        .map_err(|_| Refusal::Invalid)?;
    if content.len() as u64 > size {
        return Err(Refusal::Invalid);
    }
    Ok(content)
}

fn inline_content(
    size: u64,
    blake3: &B3,
    deflate: bool,
    pointer: bool,
    payload: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    if pointer {
        if payload.is_empty() {
            return Ok(Zeroizing::new(Vec::new()));
        }
        return Err(Refusal::Invalid);
    }
    let content = inflate_capped(deflate, payload, size)?;
    if content.len() as u64 != size || B3::of(&content) != *blake3 {
        return Err(Refusal::Invalid);
    }
    Ok(Zeroizing::new(content))
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct OpenedFile {
    pub meta: FileMeta,
    pub content: Zeroizing<Vec<u8>>,
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Opened {
    File(OpenedFile),
    Tomb(TombMeta),
}

#[derive(PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct OpenedBlob {
    pub meta: BlobMeta,
    pub content: Zeroizing<Vec<u8>>,
}

pub fn open(keys: &VaultKeys, key: &Key, object: &[u8]) -> Result<Opened, Refusal> {
    if !key.is_file() {
        return Err(Refusal::Invalid);
    }
    check_version(object)?;
    let ctx = Context::new("file", &keys.rpid, key.as_str());
    let opened = envelope::open(object, keys.content.expose(), &ctx).map_err(envelope_refusal)?;
    match meta::read(&opened.meta, key, &keys.name, &keys.ident)? {
        meta::Meta::File(file) => {
            let content = inline_content(
                file.size,
                &file.blake3,
                file.deflate,
                file.blob.is_some(),
                &opened.payload,
            )?;
            Ok(Opened::File(OpenedFile {
                meta: file,
                content,
            }))
        }
        meta::Meta::Tomb(tomb) => {
            if opened.payload.is_empty() {
                Ok(Opened::Tomb(tomb))
            } else {
                Err(Refusal::Invalid)
            }
        }
        meta::Meta::Blob(_) => Err(Refusal::Invalid),
    }
}

pub fn open_blob(keys: &VaultKeys, key: &Key, object: &[u8]) -> Result<OpenedBlob, Refusal> {
    open_blob_inner(keys, key, object, None)
}

pub fn open_blob_capped(
    keys: &VaultKeys,
    key: &Key,
    object: &[u8],
    expected_plain_size: u64,
    max_plain_bytes: usize,
) -> Result<OpenedBlob, Refusal> {
    if expected_plain_size > max_plain_bytes as u64 {
        return Err(Refusal::Invalid);
    }
    open_blob_inner(
        keys,
        key,
        object,
        Some((expected_plain_size, max_plain_bytes)),
    )
}

fn open_blob_inner(
    keys: &VaultKeys,
    key: &Key,
    object: &[u8],
    bounds: Option<(u64, usize)>,
) -> Result<OpenedBlob, Refusal> {
    if key.is_file() {
        return Err(Refusal::Invalid);
    }
    check_version(object)?;
    let ctx = Context::new("blob", &keys.rpid, key.as_str());
    let opened = envelope::open(object, keys.content.expose(), &ctx).map_err(envelope_refusal)?;
    let meta = match meta::read(&opened.meta, key, &keys.name, &keys.ident)? {
        meta::Meta::Blob(blob) => blob,
        _ => return Err(Refusal::Invalid),
    };
    if let Some((expected, max_bytes)) = bounds
        && (meta.size != expected || meta.size > max_bytes as u64)
    {
        return Err(Refusal::Invalid);
    }
    let content = inflate_capped(meta.deflate, &opened.payload, meta.size)?;
    if content.len() as u64 != meta.size {
        return Err(Refusal::Invalid);
    }
    if key.id() != bid(&keys.blob, &content) {
        return Err(Refusal::Invalid);
    }
    Ok(OpenedBlob {
        meta,
        content: Zeroizing::new(content),
    })
}

pub fn open_project(
    account: &AccountKey,
    rpid: &str,
    object: &[u8],
) -> Result<ProjectMeta, Refusal> {
    check_version(object)?;
    let ctx = Context::new("project", rpid, "k/project");
    let opened = envelope::open(object, account.expose(), &ctx).map_err(envelope_refusal)?;
    let meta = meta::read_project(&opened.meta)?;
    if opened.payload.is_empty() {
        Ok(meta)
    } else {
        Err(Refusal::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
    use crate::crypto::secret::ProjectKey;
    use crate::model::{DeviceId, Ident, Stamp};

    fn vault() -> VaultKeys {
        let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
        VaultKeys {
            rpid: "a".repeat(26),
            content: content_key(&pk),
            name: name_key(&pk),
            blob: blob_key(&pk),
            ident: ident_key(&pk),
        }
    }

    fn account() -> AccountKey {
        AccountKey::from_bytes(Zeroizing::new([0x77u8; 32]))
    }

    fn stamp() -> Stamp {
        Stamp {
            counter: 3,
            device: DeviceId::parse("abcdefgh").expect("a test device"),
        }
    }

    fn file_meta(path: &str, content: &[u8]) -> FileMeta {
        FileMeta {
            path: path.to_owned(),
            stamp: stamp(),
            base: None,
            size: content.len() as u64,
            blake3: B3::of(content),
            deflate: false,
            blob: None,
            ident: Ident::parse("k7f3q2xd"),
            rule: meta::RULE,
        }
    }

    #[test]
    fn files_key_by_ident_or_path() {
        let keys = vault();
        let id = Ident::parse("k7f3q2xd").expect("an ident");
        let by_ident = iid(&keys.ident, "k7f3q2xd");
        assert_eq!(
            keys.key_of("wherever.md", &IdentOf::Id(id)).as_str(),
            format!("f/{by_ident}")
        );
        assert_eq!(
            keys.key_of(
                "wherever.md",
                &IdentOf::Unparseable {
                    ident: Ident::parse("k7f3q2xd")
                }
            )
            .as_str(),
            format!("f/{by_ident}")
        );
        let by_path = oid(&keys.name, "research/note.md");
        for ident in [
            IdentOf::Out,
            IdentOf::NoId,
            IdentOf::Unparseable { ident: None },
        ] {
            assert_eq!(
                keys.key_of("research/note.md", &ident).as_str(),
                format!("f/{by_path}")
            );
        }
    }

    #[test]
    fn seal_opens_per_purpose() {
        let keys = vault();
        for deflate in [false, true] {
            let content = if deflate {
                vec![b'a'; 1000]
            } else {
                b"hello".to_vec()
            };
            let mut meta = file_meta("manuscript/scene.md", &content);
            meta.deflate = deflate;
            let key = keys.key_of(
                &meta.path,
                &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
            );
            let sealed = seal_file(&keys, &key, &meta, &content).expect("a sealed file");
            assert_eq!(
                sealed.sha256(),
                &crate::crypto::multipart::part_hash(sealed.bytes())
            );
            match open(&keys, &key, sealed.bytes()).expect("an opened file") {
                Opened::File(back) => {
                    assert_eq!(back.meta, meta);
                    assert_eq!(back.content.as_slice(), content.as_slice());
                }
                Opened::Tomb(_) => panic!("a file opens as a file"),
            }
        }
        let meta = FileMeta {
            blob: Some(meta::BlobRef {
                id: "a".repeat(26),
                size: 100,
            }),
            ..file_meta("research/big.bin", &[])
        };
        let key = keys.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
        );
        let sealed = seal_file(&keys, &key, &meta, &[]).expect("a sealed pointer");
        match open(&keys, &key, sealed.bytes()).expect("an opened pointer") {
            Opened::File(back) => {
                assert_eq!(back.meta, meta);
                assert!(back.content.is_empty());
            }
            Opened::Tomb(_) => panic!("a pointer opens as a file"),
        }
        let tomb = TombMeta {
            path: "manuscript/scene.md".to_owned(),
            stamp: stamp(),
            base: Some(stamp()),
            ident: Ident::parse("k7f3q2xd"),
            rule: meta::RULE,
        };
        let key = keys.key_of(
            &tomb.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
        );
        let sealed = seal_tomb(&keys, &key, &tomb).expect("a sealed tomb");
        assert_eq!(open(&keys, &key, sealed.bytes()), Ok(Opened::Tomb(tomb)));
        for deflate in [false, true] {
            let content = if deflate {
                vec![7u8; 1000]
            } else {
                b"blob".to_vec()
            };
            let meta = BlobMeta {
                size: content.len() as u64,
                deflate,
            };
            let key = Key::parse(&format!("b/{}", bid(&keys.blob, &content))).expect("a blob key");
            let sealed = seal_blob(&keys, &key, &meta, &content).expect("a sealed blob");
            let back = open_blob(&keys, &key, sealed.bytes()).expect("an opened blob");
            assert_eq!(back.meta, meta);
            assert_eq!(back.content.as_slice(), content.as_slice());
        }
        let project = ProjectMeta {
            pk: ProjectKey::from_bytes(Zeroizing::new([0x11u8; 32])),
            project_id: "a1b2c3d4".to_owned(),
            title: "My Book".to_owned(),
        };
        let sealed = seal_project(&account(), &keys.rpid, &project).expect("a sealed project");
        let back = open_project(&account(), &keys.rpid, sealed.bytes()).expect("an opened project");
        assert_eq!(back.pk.expose(), project.pk.expose());
        assert_eq!(back.title, "My Book");
    }

    #[test]
    fn version_byte_above_1_is_newer_and_0_is_invalid() {
        let keys = vault();
        let content = b"hello".to_vec();
        let meta = file_meta("manuscript/scene.md", &content);
        let key = keys.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
        );
        let sealed = seal_file(&keys, &key, &meta, &content).expect("a sealed file");
        let mut object = sealed.bytes().to_vec();
        object[4] = 0;
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid), "byte 0");
        for byte in [2u8, 255] {
            let mut object = sealed.bytes().to_vec();
            object[4] = byte;
            assert_eq!(
                open(&keys, &key, &object),
                Err(Refusal::Newer),
                "byte {byte}"
            );
        }
        assert_eq!(open(&keys, &key, b"KSY"), Err(Refusal::Invalid));
    }

    #[test]
    fn content_checks_fail_closed() {
        let keys = vault();
        let content = b"hello".to_vec();
        let meta = file_meta("manuscript/scene.md", &content);
        let key = keys.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
        );
        let ctx = Context::new("file", &keys.rpid, key.as_str());
        let big = vec![b'a'; 100];
        let mut meta = file_meta("manuscript/scene.md", &big);
        meta.size = 5;
        meta.deflate = true;
        let payload = miniz_oxide::deflate::compress_to_vec(&big, 6);
        let object = envelope::seal(
            keys.content.expose(),
            &ctx,
            &meta::build_file(&meta),
            &payload,
        )
        .expect("a sealed object");
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid));
        let mut meta = file_meta("manuscript/scene.md", &content);
        meta.size = 1;
        let object = envelope::seal(
            keys.content.expose(),
            &ctx,
            &meta::build_file(&meta),
            &content,
        )
        .expect("a sealed object");
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid));
        let mut meta = file_meta("manuscript/scene.md", &content);
        meta.blake3 = B3::of(b"other");
        let object = envelope::seal(
            keys.content.expose(),
            &ctx,
            &meta::build_file(&meta),
            &content,
        )
        .expect("a sealed object");
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid));
        let meta = FileMeta {
            blob: Some(meta::BlobRef {
                id: "a".repeat(26),
                size: 5,
            }),
            ..file_meta("manuscript/scene.md", &content)
        };
        let object = envelope::seal(
            keys.content.expose(),
            &ctx,
            &meta::build_file(&meta),
            &content,
        )
        .expect("a sealed object");
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid));
        let tomb = TombMeta {
            path: "manuscript/scene.md".to_owned(),
            stamp: stamp(),
            base: None,
            ident: Ident::parse("k7f3q2xd"),
            rule: meta::RULE,
        };
        let object = envelope::seal(
            keys.content.expose(),
            &ctx,
            &meta::build_tomb(&tomb),
            &content,
        )
        .expect("a sealed object");
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid));
        let content = b"blob".to_vec();
        let meta = BlobMeta {
            size: content.len() as u64,
            deflate: false,
        };
        let other = Key::parse(&format!("b/{}", bid(&keys.blob, b"other"))).expect("a blob key");
        let ctx = Context::new("blob", &keys.rpid, other.as_str());
        let object = envelope::seal(
            keys.content.expose(),
            &ctx,
            &meta::build_blob(&meta),
            &content,
        )
        .expect("a sealed object");
        assert_eq!(open_blob(&keys, &other, &object), Err(Refusal::Invalid));
    }

    #[test]
    fn seal_refuses_its_own_mismatches() {
        let keys = vault();
        let content = b"hello".to_vec();
        let meta = file_meta("manuscript/scene.md", &content);
        let key = keys.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
        );
        let blob_key = Key::parse(&format!("b/{}", "a".repeat(26))).expect("a blob key");
        let mut meta = meta.clone();
        meta.size = 1;
        assert_eq!(
            seal_file(&keys, &key, &meta, &content).map(|_| ()),
            Err(SealFail::ContentMismatch)
        );
        let mut meta = file_meta("manuscript/scene.md", &content);
        meta.blob = Some(meta::BlobRef {
            id: "a".repeat(26),
            size: 5,
        });
        assert_eq!(
            seal_file(&keys, &key, &meta, &content).map(|_| ()),
            Err(SealFail::ContentMismatch)
        );
        let meta = file_meta("manuscript/scene.md", &content);
        assert_eq!(
            seal_file(&keys, &blob_key, &meta, &content).map(|_| ()),
            Err(SealFail::KeyMismatch)
        );
        let blob = BlobMeta {
            size: content.len() as u64,
            deflate: false,
        };
        assert_eq!(
            seal_blob(&keys, &key, &blob, &content).map(|_| ()),
            Err(SealFail::KeyMismatch)
        );
        let other = Key::parse(&format!("b/{}", bid(&keys.blob, b"other"))).expect("a blob key");
        assert_eq!(
            seal_blob(&keys, &other, &blob, &content).map(|_| ()),
            Err(SealFail::KeyMismatch)
        );
    }

    #[test]
    fn wrong_keys_and_contexts_are_refused() {
        let keys = vault();
        let content = b"hello".to_vec();
        let meta = file_meta("manuscript/scene.md", &content);
        let key = keys.key_of(
            &meta.path,
            &IdentOf::Id(Ident::parse("k7f3q2xd").expect("an ident")),
        );
        let sealed = seal_file(&keys, &key, &meta, &content).expect("a sealed file");
        let mut other = vault();
        let pk = ProjectKey::from_bytes(Zeroizing::new([0x99u8; 32]));
        other.content = content_key(&pk);
        assert_eq!(open(&other, &key, sealed.bytes()), Err(Refusal::Invalid));
        let blob_key = Key::parse(&format!("b/{}", "a".repeat(26))).expect("a blob key");
        assert_eq!(
            open_blob(&keys, &blob_key, sealed.bytes()),
            Err(Refusal::Invalid)
        );
        let elsewhere = Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key");
        assert_eq!(
            open(&keys, &elsewhere, sealed.bytes()),
            Err(Refusal::Invalid)
        );
        let mut object = sealed.bytes().to_vec();
        let last = object.len() - 1;
        object[last] ^= 1;
        assert_eq!(open(&keys, &key, &object), Err(Refusal::Invalid));
    }
}
