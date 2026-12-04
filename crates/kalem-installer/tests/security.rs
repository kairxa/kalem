use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use blake2::{Blake2b512, Digest as _};
use ring::signature::{Ed25519KeyPair, KeyPair};
use url::Url;

use kalem_installer::cli::{CliAction, parse_args};
use kalem_installer::config::{
    Channel, EditionConfig, MAX_INSTALLER_BYTES, MIN_RELEASE_VERSION, RELEASE_PUBKEY,
};
use kalem_installer::error::InstallerError;
use kalem_installer::i18n::{Lang, Strings};
use kalem_installer::manifest::parse_manifest;
use kalem_installer::policy::{
    validate_channel_version, validate_download_url, validate_manifest_url,
};
use kalem_installer::runner::{resolve_explicit_channel, stage_explicit_channel};
use kalem_installer::staging::{CancelGate, StageEvent, download_and_verify};
use kalem_installer::transport::{
    ChannelStatus, ManifestHttpResponse, Transport, probe_all_channels, run_on_shared_runtime,
};
use kalem_installer::verify::{
    parse_trusted_comment, parse_wrapped_pubkey, verify_reader, verify_reader_with_cancel,
    verify_signature_metadata,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn fixture_dir() -> PathBuf {
    repo_root()
        .join("src-tauri")
        .join("tests")
        .join("fixtures")
        .join("update")
}

fn plain_edition(pubkey: &'static str) -> EditionConfig {
    EditionConfig {
        is_ai: false,
        edition_name: "Kalem",
        installer_title: "Kalem Installer",
        bin_name: "kalem-installer.exe",
        setup_prefix: "kalem_",
        stable_manifest_path: "/stable.json",
        early_access_manifest_path: "/alpha.json",
        stable_manifest_url: "https://updates.kalem.ink/stable.json",
        early_access_manifest_url: "https://updates.kalem.ink/alpha.json",
        pubkey,
        min_version: "0.1.0-alpha.2",
    }
}

fn ai_edition(pubkey: &'static str) -> EditionConfig {
    EditionConfig {
        is_ai: true,
        edition_name: "Kalem AI",
        installer_title: "Kalem AI Installer",
        bin_name: "kalem-ai-installer.exe",
        setup_prefix: "kalem-ai_",
        stable_manifest_path: "/stable-ai.json",
        early_access_manifest_path: "/alpha-ai.json",
        stable_manifest_url: "https://updates.kalem.ink/stable-ai.json",
        early_access_manifest_url: "https://updates.kalem.ink/alpha-ai.json",
        pubkey,
        min_version: "0.1.0-alpha.2",
    }
}

struct SyntheticSigner {
    keypair: Ed25519KeyPair,
    key_id: [u8; 8],
    pubkey_b64: String,
}

impl SyntheticSigner {
    fn new(seed: [u8; 32], key_id: [u8; 8]) -> Self {
        let keypair = Ed25519KeyPair::from_seed_unchecked(&seed).expect("valid seed");
        let mut pk_bytes = Vec::with_capacity(42);
        pk_bytes.extend_from_slice(b"Ed");
        pk_bytes.extend_from_slice(&key_id);
        pk_bytes.extend_from_slice(keypair.public_key().as_ref());
        let pub_text = format!(
            "untrusted comment: minisign public key: {:016X}\n{}\n",
            u64::from_le_bytes(key_id),
            STANDARD.encode(&pk_bytes)
        );
        let pubkey_b64 = STANDARD.encode(pub_text.as_bytes());
        Self {
            keypair,
            key_id,
            pubkey_b64,
        }
    }

    fn sign(&self, data: &[u8], trusted_comment: &str) -> String {
        let prehash = Blake2b512::digest(data);
        let data_sig = self.keypair.sign(prehash.as_slice());

        let mut sig_line = Vec::with_capacity(74);
        sig_line.extend_from_slice(b"ED");
        sig_line.extend_from_slice(&self.key_id);
        sig_line.extend_from_slice(data_sig.as_ref());

        let mut global_msg = Vec::with_capacity(64 + trusted_comment.len());
        global_msg.extend_from_slice(data_sig.as_ref());
        global_msg.extend_from_slice(trusted_comment.as_bytes());
        let global_sig = self.keypair.sign(&global_msg);

        let sig_text = format!(
            "untrusted comment: signature from synthetic test key\n{}\ntrusted comment: {trusted_comment}\n{}\n",
            STANDARD.encode(&sig_line),
            STANDARD.encode(global_sig.as_ref()),
        );
        STANDARD.encode(sig_text.as_bytes())
    }
}

fn mz_payload(len: usize) -> Vec<u8> {
    let mut bytes = vec![0x42u8; len];
    bytes[0] = b'M';
    bytes[1] = b'Z';
    bytes
}

fn make_manifest_json(version: &str, url: &str, signature: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "version": version,
        "notes": "Release notes",
        "pub_date": "2026-12-04T00:00:00Z",
        "platforms": {
            "windows-x86_64-nsis": { "url": url, "signature": signature },
            "windows-x86_64": { "url": url, "signature": signature }
        }
    }))
    .expect("serialize manifest")
}

struct MockTransport {
    manifests: HashMap<String, ManifestHttpResponse>,
    downloads: HashMap<String, (Vec<u8>, Option<u64>)>,
    requested_urls: Mutex<Vec<String>>,
}

impl MockTransport {
    fn new() -> Self {
        Self {
            manifests: HashMap::new(),
            downloads: HashMap::new(),
            requested_urls: Mutex::new(Vec::new()),
        }
    }

    fn with_manifest(mut self, url: &str, resp: ManifestHttpResponse) -> Self {
        self.manifests.insert(url.to_string(), resp);
        self
    }

    fn with_download(mut self, url: &str, data: Vec<u8>, content_length: Option<u64>) -> Self {
        self.downloads
            .insert(url.to_string(), (data, content_length));
        self
    }

    fn requested(&self) -> Vec<String> {
        self.requested_urls.lock().unwrap().clone()
    }
}

impl Transport for MockTransport {
    fn fetch_manifest(&self, url: &Url) -> Result<ManifestHttpResponse, InstallerError> {
        self.requested_urls
            .lock()
            .unwrap()
            .push(url.as_str().to_string());
        Ok(self
            .manifests
            .get(url.as_str())
            .cloned()
            .unwrap_or(ManifestHttpResponse::NotFound))
    }

    fn download_to(
        &self,
        url: &Url,
        channel: Channel,
        version: &str,
        edition: &EditionConfig,
        cancel: &CancelGate,
        writer: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<u64, InstallerError> {
        validate_download_url(url.as_str(), channel, version, edition)?;
        if cancel.is_cancelled() {
            return Err(InstallerError::Cancelled);
        }
        self.requested_urls
            .lock()
            .unwrap()
            .push(url.as_str().to_string());
        let Some((bytes, len)) = self.downloads.get(url.as_str()) else {
            return Err(InstallerError::HttpStatus {
                status: 404,
                url: url.to_string(),
            });
        };
        if let Some(declared) = *len
            && declared > MAX_INSTALLER_BYTES
        {
            return Err(InstallerError::DownloadTooLarge {
                limit: MAX_INSTALLER_BYTES,
            });
        }
        let mut downloaded: u64 = 0;
        for chunk in bytes.chunks(2048) {
            if cancel.is_cancelled() {
                return Err(InstallerError::Cancelled);
            }
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if downloaded > MAX_INSTALLER_BYTES {
                return Err(InstallerError::DownloadTooLarge {
                    limit: MAX_INSTALLER_BYTES,
                });
            }
            writer
                .write_all(chunk)
                .map_err(|e| InstallerError::Io(e.to_string()))?;
            on_progress(downloaded, *len);
        }
        Ok(downloaded)
    }
}

#[test]
fn compiled_config_matches_feature_and_embedded_pubkey_matches_tauri_conf() {
    let compiled = EditionConfig::compiled();
    parse_wrapped_pubkey(RELEASE_PUBKEY).expect("embedded release pubkey must decode cleanly");
    assert_eq!(compiled.min_version, MIN_RELEASE_VERSION);

    let conf_text = std::fs::read_to_string(repo_root().join("src-tauri/tauri.conf.json"))
        .expect("read tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(&conf_text).expect("parse tauri.conf.json");
    let expected_pubkey = conf["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("updater.pubkey string");
    assert_eq!(RELEASE_PUBKEY, expected_pubkey);

    if cfg!(feature = "ai") {
        assert!(compiled.is_ai);
        assert_eq!(compiled.setup_prefix, "kalem-ai_");
        assert_eq!(
            compiled.stable_manifest_url,
            "https://updates.kalem.ink/stable-ai.json"
        );
        assert_eq!(
            compiled.early_access_manifest_url,
            "https://updates.kalem.ink/alpha-ai.json"
        );
    } else {
        assert!(!compiled.is_ai);
        assert_eq!(compiled.setup_prefix, "kalem_");
        assert_eq!(
            compiled.stable_manifest_url,
            "https://updates.kalem.ink/stable.json"
        );
        assert_eq!(
            compiled.early_access_manifest_url,
            "https://updates.kalem.ink/alpha.json"
        );
        for field in [
            compiled.edition_name,
            compiled.installer_title,
            compiled.bin_name,
            compiled.setup_prefix,
            compiled.stable_manifest_path,
            compiled.early_access_manifest_path,
            compiled.stable_manifest_url,
            compiled.early_access_manifest_url,
        ] {
            assert!(
                !field.contains("-ai") && !field.contains("AI"),
                "plain config leaked AI marker in '{field}'"
            );
        }
    }
}

#[test]
fn real_fixtures_verify_plain_and_ai_and_reject_tampering_and_wrong_keys() {
    let dir = fixture_dir();
    let test_pub: &'static str = Box::leak(
        std::fs::read_to_string(dir.join("test.key.pub"))
            .unwrap()
            .into_boxed_str(),
    );
    let foreign_pub = std::fs::read_to_string(dir.join("foreign.key.pub")).unwrap();

    let plain_blob =
        std::fs::read(dir.join("blobs/plain-a2/kalem_0.1.0-alpha.2_x64-setup.exe")).unwrap();
    let plain_sig =
        std::fs::read_to_string(dir.join("blobs/plain-a2/kalem_0.1.0-alpha.2_x64-setup.exe.sig"))
            .unwrap();

    let plain = plain_edition(test_pub);
    let ai = ai_edition(test_pub);

    let meta = verify_signature_metadata(
        test_pub,
        &plain_sig,
        Channel::EarlyAccess,
        "0.1.0-alpha.2",
        &plain,
    )
    .expect("signature metadata must authenticate before payload download");
    assert_eq!(meta.version, "0.1.0-alpha.2");
    assert_eq!(meta.file, "kalem_0.1.0-alpha.2_x64-setup.exe");

    let verified = verify_reader(
        &mut Cursor::new(&plain_blob),
        test_pub,
        &plain_sig,
        Channel::EarlyAccess,
        "0.1.0-alpha.2",
        &plain,
    )
    .expect("valid plain-a2 fixture must verify");
    assert_eq!(verified.version, "0.1.0-alpha.2");
    assert_eq!(verified.filename, "kalem_0.1.0-alpha.2_x64-setup.exe");
    assert_eq!(verified.size_bytes, plain_blob.len() as u64);
    assert_eq!(verified.sha256_hex.len(), 64);

    let ai_blob =
        std::fs::read(dir.join("blobs/ai-a2/kalem-ai_0.1.0-alpha.2_x64-setup.exe")).unwrap();
    let ai_sig =
        std::fs::read_to_string(dir.join("blobs/ai-a2/kalem-ai_0.1.0-alpha.2_x64-setup.exe.sig"))
            .unwrap();
    let verified_ai = verify_reader(
        &mut Cursor::new(&ai_blob),
        test_pub,
        &ai_sig,
        Channel::EarlyAccess,
        "0.1.0-alpha.2",
        &ai,
    )
    .expect("valid ai-a2 fixture must verify");
    assert_eq!(verified_ai.filename, "kalem-ai_0.1.0-alpha.2_x64-setup.exe");

    let mut flipped = plain_blob.clone();
    flipped[100] ^= 0x01;
    assert_eq!(
        verify_reader(
            &mut Cursor::new(&flipped),
            test_pub,
            &plain_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.2",
            &plain,
        ),
        Err(InstallerError::SignatureMismatch)
    );

    assert_eq!(
        verify_reader(
            &mut Cursor::new(&plain_blob),
            &foreign_pub,
            &plain_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.2",
            &plain,
        ),
        Err(InstallerError::SignatureMismatch)
    );

    let foreign_blob =
        std::fs::read(dir.join("blobs/foreign-a2/kalem_0.1.0-alpha.2_x64-setup.exe")).unwrap();
    let foreign_sig =
        std::fs::read_to_string(dir.join("blobs/foreign-a2/kalem_0.1.0-alpha.2_x64-setup.exe.sig"))
            .unwrap();
    assert_eq!(
        verify_reader(
            &mut Cursor::new(&foreign_blob),
            test_pub,
            &foreign_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.2",
            &plain,
        ),
        Err(InstallerError::SignatureMismatch)
    );

    assert!(matches!(
        verify_reader(
            &mut Cursor::new(&ai_blob),
            test_pub,
            &ai_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.2",
            &plain,
        ),
        Err(InstallerError::TrustedFileMismatch { .. })
    ));

    assert!(matches!(
        verify_reader(
            &mut Cursor::new(&plain_blob),
            test_pub,
            &plain_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.2",
            &ai,
        ),
        Err(InstallerError::TrustedFileMismatch { .. })
    ));

    let a1_blob =
        std::fs::read(dir.join("blobs/plain-a1/kalem_0.1.0-alpha.1_x64-setup.exe")).unwrap();
    let a1_sig =
        std::fs::read_to_string(dir.join("blobs/plain-a1/kalem_0.1.0-alpha.1_x64-setup.exe.sig"))
            .unwrap();
    assert!(matches!(
        verify_reader(
            &mut Cursor::new(&a1_blob),
            test_pub,
            &a1_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.1",
            &plain,
        ),
        Err(InstallerError::VersionBelowFloor { .. })
    ));

    let nover_blob =
        std::fs::read(dir.join("blobs/nover-a2/kalem_0.1.0-alpha.2_x64-setup.exe")).unwrap();
    let nover_sig =
        std::fs::read_to_string(dir.join("blobs/nover-a2/kalem_0.1.0-alpha.2_x64-setup.exe.sig"))
            .unwrap();
    assert!(matches!(
        verify_reader(
            &mut Cursor::new(&nover_blob),
            test_pub,
            &nover_sig,
            Channel::EarlyAccess,
            "0.1.0-alpha.2",
            &plain,
        ),
        Err(InstallerError::TrustedCommentInvalid(_))
    ));
}

#[test]
fn synthetic_minisign_verifies_stable_and_enforces_optional_channel_and_tamper_checks() {
    let signer = SyntheticSigner::new([7u8; 32], *b"KLMSTUB1");
    let pubkey: &'static str = Box::leak(signer.pubkey_b64.clone().into_boxed_str());
    let plain = plain_edition(pubkey);
    let ai = ai_edition(pubkey);
    let payload = mz_payload(4096);

    for ver in ["0.1.0", "1.2.3"] {
        let plain_file = format!("kalem_{ver}_x64-setup.exe");
        let sig = signer.sign(
            &payload,
            &format!("timestamp:1793041633\tfile:{plain_file}\tversion:{ver}\tchannel:stable"),
        );
        let ok = verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &sig,
            Channel::Stable,
            ver,
            &plain,
        )
        .expect("valid stable plain signature");
        assert_eq!(ok.version, ver);
        assert_eq!(ok.filename, plain_file);

        let ai_file = format!("kalem-ai_{ver}_x64-setup.exe");
        let ai_sig = signer.sign(
            &payload,
            &format!("timestamp:1793041633\tfile:{ai_file}\tversion:{ver}"),
        );
        let ok_ai = verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &ai_sig,
            Channel::Stable,
            ver,
            &ai,
        )
        .expect("valid stable AI signature");
        assert_eq!(ok_ai.filename, ai_file);
    }

    let wrong_channel_sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0\tchannel:alpha",
    );
    assert_eq!(
        verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &wrong_channel_sig,
            Channel::Stable,
            "0.1.0",
            &plain,
        ),
        Err(InstallerError::TrustedChannelMismatch {
            expected: "stable",
            actual: "alpha".into(),
        })
    );

    let valid_sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0",
    );
    let decoded = String::from_utf8(STANDARD.decode(&valid_sig).unwrap()).unwrap();
    let tampered = decoded.replace("version:0.1.0", "version:0.2.0");
    let tampered_b64 = STANDARD.encode(tampered.as_bytes());
    assert_eq!(
        verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &tampered_b64,
            Channel::Stable,
            "0.2.0",
            &plain,
        ),
        Err(InstallerError::SignatureMismatch)
    );

    let mismatched_ver_sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.1",
    );
    assert_eq!(
        verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &mismatched_ver_sig,
            Channel::Stable,
            "0.1.0",
            &plain,
        ),
        Err(InstallerError::TrustedVersionMismatch {
            expected: "0.1.0".into(),
            actual: "0.1.1".into(),
        })
    );

    let dup_key_sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0\tversion:0.1.0",
    );
    assert!(matches!(
        verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &dup_key_sig,
            Channel::Stable,
            "0.1.0",
            &plain,
        ),
        Err(InstallerError::TrustedCommentInvalid(_))
    ));

    let non_mz = vec![0x50u8; 4096];
    let non_mz_sig = signer.sign(
        &non_mz,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0",
    );
    assert_eq!(
        verify_reader(
            &mut Cursor::new(&non_mz),
            pubkey,
            &non_mz_sig,
            Channel::Stable,
            "0.1.0",
            &plain,
        ),
        Err(InstallerError::InvalidExecutableHeader)
    );

    let prerelease_in_trusted = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0-alpha.5",
    );
    assert!(matches!(
        verify_reader(
            &mut Cursor::new(&payload),
            pubkey,
            &prerelease_in_trusted,
            Channel::Stable,
            "0.1.0",
            &plain,
        ),
        Err(InstallerError::TrustedVersionMismatch { .. })
    ));

    assert!(parse_trusted_comment("file:a\tfile:b\tversion:0.1.0").is_err());
    assert!(parse_trusted_comment("file:a\tno_colon\tversion:0.1.0").is_err());
    assert!(parse_trusted_comment("file:a\tversion:0.1.0\r\n").is_err());
}

#[test]
fn channel_version_floor_and_url_pinning_enforce_strict_invariants() {
    let plain = plain_edition(RELEASE_PUBKEY);
    let ai = ai_edition(RELEASE_PUBKEY);

    assert!(validate_channel_version(Channel::Stable, "0.1.0", "0.1.0-alpha.5").is_ok());
    assert!(validate_channel_version(Channel::Stable, "1.2.3", "0.1.0-alpha.5").is_ok());
    assert!(matches!(
        validate_channel_version(Channel::EarlyAccess, "0.1.0-alpha.4", "0.1.0-alpha.5"),
        Err(InstallerError::VersionBelowFloor { .. })
    ));
    for bad in [
        "0.1.0-alpha.5",
        "0.1.0-beta.1",
        "0.1.0-rc.1",
        "0.1.0+build.1",
        "v0.1.0",
        "01.0.0",
        "",
    ] {
        assert!(
            validate_channel_version(Channel::Stable, bad, "0.1.0-alpha.5").is_err(),
            "stable must reject '{bad}'"
        );
    }

    assert!(
        validate_channel_version(Channel::EarlyAccess, "0.1.0-alpha.5", "0.1.0-alpha.5").is_ok()
    );
    assert!(
        validate_channel_version(Channel::EarlyAccess, "0.1.0-beta.1", "0.1.0-alpha.5").is_ok()
    );
    assert!(validate_channel_version(Channel::EarlyAccess, "0.1.0-rc.1", "0.1.0-alpha.5").is_ok());
    assert!(validate_channel_version(Channel::EarlyAccess, "0.1.0", "0.1.0-alpha.5").is_ok());
    assert!(
        validate_channel_version(Channel::EarlyAccess, "0.1.0+build", "0.1.0-alpha.5").is_err()
    );

    assert!(
        validate_download_url(
            "https://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
            Channel::Stable,
            "0.1.0",
            &plain,
        )
        .is_ok()
    );
    assert!(
        validate_download_url(
            "https://dl.kalem.ink/alpha/0.1.0-alpha.5/kalem-ai_0.1.0-alpha.5_x64-setup.exe",
            Channel::EarlyAccess,
            "0.1.0-alpha.5",
            &ai,
        )
        .is_ok()
    );

    let rejected_urls = [
        "http://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://evil.example/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink.evil.com/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink@evil.com/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://user:pass@dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink:8443/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink:443/stable/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink/stable/../alpha/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink/stable/%2e%2e/alpha/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink/stable/0.1.0\\kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe?token=1",
        "https://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe#frag",
        "https://dl.kalem.ink/alpha/0.1.0/kalem_0.1.0_x64-setup.exe",
        "https://dl.kalem.ink/stable/0.1.0/kalem-ai_0.1.0_x64-setup.exe",
    ];
    for bad in rejected_urls {
        assert!(
            validate_download_url(bad, Channel::Stable, "0.1.0", &plain).is_err(),
            "download validator must reject '{bad}'"
        );
    }

    assert!(
        validate_download_url(
            "https://dl.kalem.ink/stable/0.1.0-alpha.5/kalem_0.1.0-alpha.5_x64-setup.exe",
            Channel::EarlyAccess,
            "0.1.0-alpha.5",
            &plain,
        )
        .is_err()
    );

    assert!(validate_manifest_url("https://updates.kalem.ink/stable.json", "/stable.json").is_ok());
    assert!(validate_manifest_url("http://updates.kalem.ink/stable.json", "/stable.json").is_err());
    assert!(validate_manifest_url("https://updates.kalem.ink/alpha.json", "/stable.json").is_err());
}

#[test]
fn manifest_parser_enforces_platform_agreement_and_rejects_duplicate_keys_and_prerelease_stable() {
    let plain = plain_edition(RELEASE_PUBKEY);
    let url = "https://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe";

    let disagree = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.0",
        "platforms": {
            "windows-x86_64-nsis": { "url": url, "signature": "sigA" },
            "windows-x86_64": { "url": url, "signature": "sigB" }
        }
    }))
    .unwrap();
    assert_eq!(
        parse_manifest(&disagree, Channel::Stable, &plain),
        Err(InstallerError::PlatformMismatch)
    );

    let fallback_only = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.0",
        "platforms": {
            "windows-x86_64": { "url": url, "signature": "sigA" }
        }
    }))
    .unwrap();
    let parsed = parse_manifest(&fallback_only, Channel::Stable, &plain).expect("fallback allowed");
    assert_eq!(parsed.version, "0.1.0");

    let dup_keys = format!(
        r#"{{"version":"0.1.0","version":"0.2.0","platforms":{{"windows-x86_64-nsis":{{"url":"{url}","signature":"sigA"}}}}}}"#
    );
    assert!(matches!(
        parse_manifest(dup_keys.as_bytes(), Channel::Stable, &plain),
        Err(InstallerError::InvalidManifest(_))
    ));

    let stable_alpha = make_manifest_json(
        "0.1.0-alpha.5",
        "https://dl.kalem.ink/stable/0.1.0-alpha.5/kalem_0.1.0-alpha.5_x64-setup.exe",
        "sigA",
    );
    assert!(matches!(
        parse_manifest(&stable_alpha, Channel::Stable, &plain),
        Err(InstallerError::InvalidChannelVersion { .. })
    ));
}

#[test]
fn zero_silent_fallback_authenticates_probe_and_never_preselects_ea_on_stable_error() {
    let signer = SyntheticSigner::new([9u8; 32], *b"KLMSTUB2");
    let pubkey: &'static str = Box::leak(signer.pubkey_b64.clone().into_boxed_str());
    let plain = plain_edition(pubkey);
    let payload = mz_payload(4096);

    let ea_ver = "0.1.0-alpha.5";
    let ea_url = "https://dl.kalem.ink/alpha/0.1.0-alpha.5/kalem_0.1.0-alpha.5_x64-setup.exe";
    let ea_sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0-alpha.5_x64-setup.exe\tversion:0.1.0-alpha.5",
    );
    let ea_manifest = make_manifest_json(ea_ver, ea_url, &ea_sig);

    let pre_launch = MockTransport::new()
        .with_manifest(
            "https://updates.kalem.ink/stable.json",
            ManifestHttpResponse::NotFound,
        )
        .with_manifest(
            "https://updates.kalem.ink/alpha.json",
            ManifestHttpResponse::Ok(ea_manifest.clone()),
        );

    let probe = probe_all_channels(&pre_launch, &plain);
    assert_eq!(probe.stable, ChannelStatus::ComingSoon);
    assert!(matches!(probe.early_access, ChannelStatus::Available(_)));
    assert_eq!(probe.default_selection(), Some(Channel::EarlyAccess));

    let stable_503 = MockTransport::new()
        .with_manifest(
            "https://updates.kalem.ink/stable.json",
            ManifestHttpResponse::Status(503),
        )
        .with_manifest(
            "https://updates.kalem.ink/alpha.json",
            ManifestHttpResponse::Ok(ea_manifest.clone()),
        );
    let probe_err = probe_all_channels(&stable_503, &plain);
    assert!(matches!(probe_err.stable, ChannelStatus::Unavailable(_)));
    assert!(probe_err.stable_errored());
    assert!(matches!(
        probe_err.early_access,
        ChannelStatus::Available(_)
    ));
    assert_eq!(
        probe_err.default_selection(),
        None,
        "Stable 5xx/error must never preselect Early Access"
    );

    let spoofed_sig_manifest = make_manifest_json(ea_ver, ea_url, "bm90LWEtc2lnbmF0dXJl");
    let spoofed = MockTransport::new()
        .with_manifest(
            "https://updates.kalem.ink/stable.json",
            ManifestHttpResponse::NotFound,
        )
        .with_manifest(
            "https://updates.kalem.ink/alpha.json",
            ManifestHttpResponse::Ok(spoofed_sig_manifest),
        );
    let probe_spoofed = probe_all_channels(&spoofed, &plain);
    assert!(
        matches!(probe_spoofed.early_access, ChannelStatus::Unavailable(_)),
        "probe must reject unauthenticated signatures before displaying version"
    );

    let strings = Strings::for_lang(Lang::En);
    let explicit_transport = MockTransport::new()
        .with_manifest(
            "https://updates.kalem.ink/stable.json",
            ManifestHttpResponse::NotFound,
        )
        .with_manifest(
            "https://updates.kalem.ink/alpha.json",
            ManifestHttpResponse::Ok(ea_manifest.clone()),
        );
    let err = resolve_explicit_channel(&explicit_transport, Channel::Stable, &plain, &strings)
        .expect_err("--channel stable must fail closed on 404 without fallback");
    assert!(matches!(
        err,
        InstallerError::ChannelUnavailable {
            channel: "stable",
            ..
        }
    ));
    assert_eq!(
        explicit_transport.requested(),
        vec!["https://updates.kalem.ink/stable.json".to_string()],
        "explicit --channel stable must never even query alpha.json"
    );

    let stable_ver = "0.1.0";
    let stable_url = "https://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe";
    let stable_sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0",
    );
    let post_launch = MockTransport::new()
        .with_manifest(
            "https://updates.kalem.ink/stable.json",
            ManifestHttpResponse::Ok(make_manifest_json(stable_ver, stable_url, &stable_sig)),
        )
        .with_manifest(
            "https://updates.kalem.ink/alpha.json",
            ManifestHttpResponse::Ok(ea_manifest),
        );
    let probe_post = probe_all_channels(&post_launch, &plain);
    assert!(matches!(probe_post.stable, ChannelStatus::Available(_)));
    assert!(matches!(
        probe_post.early_access,
        ChannelStatus::Available(_)
    ));
    assert_eq!(probe_post.default_selection(), Some(Channel::Stable));
}

#[test]
fn mock_transport_download_verify_cleanup_size_cap_and_atomic_cancel_gate() {
    let signer = SyntheticSigner::new([11u8; 32], *b"KLMSTUB3");
    let pubkey: &'static str = Box::leak(signer.pubkey_b64.clone().into_boxed_str());
    let plain = plain_edition(pubkey);
    let payload = mz_payload(8192);
    let url = "https://dl.kalem.ink/stable/0.1.0/kalem_0.1.0_x64-setup.exe";
    let sig = signer.sign(
        &payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0",
    );
    let manifest_bytes = make_manifest_json("0.1.0", url, &sig);

    let transport = MockTransport::new()
        .with_manifest(
            "https://updates.kalem.ink/stable.json",
            ManifestHttpResponse::Ok(manifest_bytes.clone()),
        )
        .with_download(url, payload.clone(), Some(payload.len() as u64));

    let strings = Strings::for_lang(Lang::En);
    let cancel = CancelGate::new();
    let mut saw_download = false;
    let mut saw_verify = false;
    let staged = stage_explicit_channel(
        &transport,
        Channel::Stable,
        &plain,
        &strings,
        &cancel,
        |ev| match ev {
            StageEvent::Downloading { .. } => saw_download = true,
            StageEvent::Verifying => saw_verify = true,
        },
    )
    .expect("download and verify should succeed");

    assert!(saw_download && saw_verify);
    assert_eq!(staged.verified.size_bytes, payload.len() as u64);
    let staged_path = staged.path().to_path_buf();
    let staged_parent = staged_path.parent().unwrap().to_path_buf();
    assert!(staged_path.is_file());
    drop(staged);
    assert!(
        !staged_path.exists() && !staged_parent.exists(),
        "temp file and directory must be cleaned up on drop"
    );

    let mut bad_payload = payload.clone();
    bad_payload[500] ^= 0xff;
    let bad_transport = MockTransport::new().with_download(url, bad_payload, Some(8192));
    let manifest = parse_manifest(&manifest_bytes, Channel::Stable, &plain).unwrap();
    let err = download_and_verify(&bad_transport, &manifest, &plain, &cancel, |_| {})
        .err()
        .expect("corrupted download must fail verification");
    assert_eq!(err, InstallerError::SignatureMismatch);

    let huge_transport =
        MockTransport::new().with_download(url, payload.clone(), Some(MAX_INSTALLER_BYTES + 1));
    let err = download_and_verify(&huge_transport, &manifest, &plain, &cancel, |_| {})
        .err()
        .expect("oversized Content-Length must fail closed");
    assert_eq!(
        err,
        InstallerError::DownloadTooLarge {
            limit: MAX_INSTALLER_BYTES
        }
    );

    let pre_cancelled = CancelGate::new();
    assert!(pre_cancelled.request_cancel());
    let err = download_and_verify(&transport, &manifest, &plain, &pre_cancelled, |_| {})
        .err()
        .expect("cancelled download must abort");
    assert_eq!(err, InstallerError::Cancelled);
    assert_eq!(pre_cancelled.begin_launch(), Err(InstallerError::Cancelled));

    let gate_launch_first = CancelGate::new();
    assert!(gate_launch_first.begin_launch().is_ok());
    assert!(gate_launch_first.is_launching());
    assert!(
        !gate_launch_first.request_cancel(),
        "cancel after begin_launch must be refused"
    );

    let gate_cancel_after_stage = CancelGate::new();
    let staged2 = download_and_verify(
        &transport,
        &manifest,
        &plain,
        &gate_cancel_after_stage,
        |_| {},
    )
    .expect("stage before cancel");
    let p2 = staged2.path().to_path_buf();
    assert!(gate_cancel_after_stage.request_cancel());
    let launch_err = staged2
        .launch_and_wait(&gate_cancel_after_stage)
        .expect_err("cancel during verify/pre-launch must block launch");
    assert_eq!(launch_err, InstallerError::Cancelled);
    assert!(!p2.exists(), "cancelled staged file must be cleaned up");

    let cancel_mid_verify = CancelGate::new();
    let big_payload = mz_payload(256 * 1024);
    let big_sig = signer.sign(
        &big_payload,
        "timestamp:1793041633\tfile:kalem_0.1.0_x64-setup.exe\tversion:0.1.0",
    );
    struct CancellingReader<'a> {
        inner: Cursor<&'a [u8]>,
        reads: usize,
        cancel: &'a CancelGate,
    }
    impl std::io::Read for CancellingReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            if self.reads == 2 {
                self.cancel.request_cancel();
            }
            self.inner.read(buf)
        }
    }
    let mut creader = CancellingReader {
        inner: Cursor::new(&big_payload),
        reads: 0,
        cancel: &cancel_mid_verify,
    };
    assert_eq!(
        verify_reader_with_cancel(
            &mut creader,
            pubkey,
            &big_sig,
            Channel::Stable,
            "0.1.0",
            &plain,
            Some(&cancel_mid_verify),
        ),
        Err(InstallerError::Cancelled)
    );
    assert_eq!(
        creader.reads, 2,
        "verify loop must abort immediately on the next chunk after cancel"
    );

    let staged_keep_sibling =
        download_and_verify(&transport, &manifest, &plain, &CancelGate::new(), |_| {})
            .expect("stage for non-recursive cleanup check");
    let sibling_dir = staged_keep_sibling.path().parent().unwrap().to_path_buf();
    let sibling_file = sibling_dir.join("unrelated-user-file.txt");
    std::fs::write(&sibling_file, b"keep me").unwrap();
    let payload_path = staged_keep_sibling.path().to_path_buf();
    drop(staged_keep_sibling);
    assert!(!payload_path.exists(), "staged payload must be removed");
    assert!(
        sibling_file.is_file(),
        "non-recursive identity cleanup must never delete unrelated files"
    );
    let _ = std::fs::remove_file(&sibling_file);
    let _ = std::fs::remove_dir(&sibling_dir);

    let start = std::time::Instant::now();
    let stalled_res = run_on_shared_runtime(async {
        let blocking = tokio::task::spawn_blocking(|| {
            std::thread::sleep(std::time::Duration::from_secs(10));
        });
        tokio::time::timeout(std::time::Duration::from_millis(40), blocking).await
    })
    .expect("shared runtime must run");
    assert!(
        stalled_res.is_err(),
        "timeout must fire on stalled blocking op"
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(1),
        "runtime must return promptly without waiting for stalled blocking DNS thread"
    );
}

#[test]
fn cli_and_i18n_behave_strictly() {
    let argv = |xs: &[&str]| xs.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();

    assert_eq!(parse_args(argv(&["stub"])), Ok(CliAction::Interactive));
    assert_eq!(parse_args(argv(&["stub", "--help"])), Ok(CliAction::Help));
    assert_eq!(parse_args(argv(&["stub", "-h"])), Ok(CliAction::Help));
    assert_eq!(
        parse_args(argv(&["stub", "--version"])),
        Ok(CliAction::Version)
    );
    assert_eq!(parse_args(argv(&["stub", "-V"])), Ok(CliAction::Version));
    assert_eq!(
        parse_args(argv(&["stub", "--channel", "stable"])),
        Ok(CliAction::InstallChannel(Channel::Stable))
    );
    assert_eq!(
        parse_args(argv(&["stub", "--channel=early-access"])),
        Ok(CliAction::InstallChannel(Channel::EarlyAccess))
    );

    assert!(parse_args(argv(&["stub", "--channel", "alpha"])).is_err());
    assert!(parse_args(argv(&["stub", "--channel"])).is_err());
    assert!(
        parse_args(argv(&[
            "stub",
            "--channel=stable",
            "--channel=early-access"
        ]))
        .is_err()
    );
    assert!(parse_args(argv(&["stub", "--unknown"])).is_err());

    assert_eq!(Lang::from_win32_lang_id(0x0421), Lang::Id);
    assert_eq!(Lang::from_win32_lang_id(0x0409), Lang::En);
    assert_eq!(Lang::from_locale_tag("id_ID.UTF-8"), Lang::Id);
    assert_eq!(Lang::from_locale_tag("en_US.UTF-8"), Lang::En);

    let en_strings = Strings::for_lang(Lang::En);
    assert_eq!(
        en_strings.install_label_for(Some(Channel::EarlyAccess)),
        "Install Early Access"
    );
    assert_eq!(
        en_strings.install_label_for(Some(Channel::Stable)),
        "Install Stable"
    );

    let id_strings = Strings::for_lang(Lang::Id);
    assert!(id_strings.stable_coming_soon.contains("Stabil"));
    assert_eq!(
        id_strings.install_label_for(Some(Channel::EarlyAccess)),
        "Pasang Akses Awal"
    );
    assert!(
        id_strings
            .channel_available_label(Channel::EarlyAccess, "0.1.0-alpha.5")
            .contains("Akses Awal")
    );
}
