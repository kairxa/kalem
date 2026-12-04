use std::collections::HashMap;
use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use ring::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};

use crate::config::{
    Channel, EditionConfig, MAX_INSTALLER_BYTES, MAX_SIGNATURE_BYTES, MIN_INSTALLER_BYTES,
};
use crate::error::InstallerError;
use crate::policy::{expected_setup_filename, validate_channel_version};
use crate::staging::CancelGate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedComment {
    pub file: String,
    pub version: String,
    pub timestamp: Option<String>,
    pub channel: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedPayload {
    pub sha256_hex: String,
    pub size_bytes: u64,
    pub version: String,
    pub filename: String,
}

struct DecodedPublicKey {
    key_id: [u8; 8],
    ed25519_key: [u8; 32],
    minisign: PublicKey,
}

struct DecodedSignature {
    key_id: [u8; 8],
    data_sig: [u8; 64],
    trusted_comment_raw: String,
    global_sig: [u8; 64],
    minisign: Signature,
}

fn unwrap_base64_utf8(raw: &str, max_len: usize) -> Result<String, String> {
    let trimmed = raw.trim_matches(|c| c == '\r' || c == '\n');
    if trimmed.is_empty() || trimmed.len() > max_len {
        return Err("empty or oversized base64 envelope".into());
    }
    if trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err("unexpected whitespace inside base64 envelope".into());
    }
    let decoded = STANDARD
        .decode(trimmed)
        .map_err(|_| "invalid base64 encoding".to_string())?;
    String::from_utf8(decoded).map_err(|_| "decoded envelope is not valid UTF-8".to_string())
}

fn collect_exact_lines(text: &str, expected: usize) -> Result<Vec<&str>, String> {
    let without_trailing = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    let lines: Vec<&str> = without_trailing
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.len() != expected {
        return Err(format!("expected {expected} lines, got {}", lines.len()));
    }
    if lines.iter().any(|l| l.is_empty()) {
        return Err("blank line inside minisign block".into());
    }
    Ok(lines)
}

fn decode_pubkey(pubkey_b64: &str) -> Result<DecodedPublicKey, InstallerError> {
    let text = unwrap_base64_utf8(pubkey_b64, 512).map_err(InstallerError::InvalidPublicKey)?;
    let lines = collect_exact_lines(&text, 2).map_err(InstallerError::InvalidPublicKey)?;
    if !lines[0].starts_with("untrusted comment: ") {
        return Err(InstallerError::InvalidPublicKey(
            "missing untrusted comment header".into(),
        ));
    }
    let raw = STANDARD
        .decode(lines[1])
        .map_err(|_| InstallerError::InvalidPublicKey("invalid inner base64".into()))?;
    if raw.len() != 42 || &raw[0..2] != b"Ed" {
        return Err(InstallerError::InvalidPublicKey(
            "not an Ed25519 minisign public key".into(),
        ));
    }
    let mut key_id = [0u8; 8];
    key_id.copy_from_slice(&raw[2..10]);
    let mut ed25519_key = [0u8; 32];
    ed25519_key.copy_from_slice(&raw[10..42]);

    let normalized = format!("{}\n{}", lines[0], lines[1]);
    let minisign = PublicKey::decode(&normalized)
        .map_err(|e| InstallerError::InvalidPublicKey(e.to_string()))?;

    Ok(DecodedPublicKey {
        key_id,
        ed25519_key,
        minisign,
    })
}

fn decode_signature(sig_b64: &str) -> Result<DecodedSignature, InstallerError> {
    let text = unwrap_base64_utf8(sig_b64, MAX_SIGNATURE_BYTES)
        .map_err(InstallerError::InvalidSignature)?;
    let lines = collect_exact_lines(&text, 4).map_err(InstallerError::InvalidSignature)?;
    if !lines[0].starts_with("untrusted comment: ") {
        return Err(InstallerError::InvalidSignature(
            "missing untrusted comment header".into(),
        ));
    }
    let Some(trusted_comment_raw) = lines[2].strip_prefix("trusted comment: ") else {
        return Err(InstallerError::InvalidSignature(
            "missing trusted comment header".into(),
        ));
    };
    let raw_sig = STANDARD
        .decode(lines[1])
        .map_err(|_| InstallerError::InvalidSignature("invalid inner signature base64".into()))?;
    if raw_sig.len() != 74 || &raw_sig[0..2] != b"ED" {
        return Err(InstallerError::InvalidSignature(
            "expected prehashed ED minisign signature".into(),
        ));
    }
    let raw_global = STANDARD
        .decode(lines[3])
        .map_err(|_| InstallerError::InvalidSignature("invalid global signature base64".into()))?;
    if raw_global.len() != 64 {
        return Err(InstallerError::InvalidSignature(
            "invalid global signature length".into(),
        ));
    }

    let mut key_id = [0u8; 8];
    key_id.copy_from_slice(&raw_sig[2..10]);
    let mut data_sig = [0u8; 64];
    data_sig.copy_from_slice(&raw_sig[10..74]);
    let mut global_sig = [0u8; 64];
    global_sig.copy_from_slice(&raw_global);

    let normalized = format!("{}\n{}\n{}\n{}", lines[0], lines[1], lines[2], lines[3]);
    let minisign = Signature::decode(&normalized)
        .map_err(|e| InstallerError::InvalidSignature(e.to_string()))?;

    Ok(DecodedSignature {
        key_id,
        data_sig,
        trusted_comment_raw: trusted_comment_raw.to_string(),
        global_sig,
        minisign,
    })
}

pub fn parse_wrapped_pubkey(pubkey_b64: &str) -> Result<PublicKey, InstallerError> {
    Ok(decode_pubkey(pubkey_b64)?.minisign)
}

pub fn parse_wrapped_signature(sig_b64: &str) -> Result<Signature, InstallerError> {
    Ok(decode_signature(sig_b64)?.minisign)
}

pub fn parse_trusted_comment(raw: &str) -> Result<TrustedComment, InstallerError> {
    if raw.is_empty() || raw.len() > 1024 {
        return Err(InstallerError::TrustedCommentInvalid(
            "trusted comment length out of bounds".into(),
        ));
    }
    let mut fields: HashMap<&str, &str> = HashMap::new();
    for segment in raw.split('\t') {
        if segment.is_empty() {
            return Err(InstallerError::TrustedCommentInvalid(
                "empty field in trusted comment".into(),
            ));
        }
        if segment.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(InstallerError::TrustedCommentInvalid(
                "control character in trusted comment".into(),
            ));
        }
        let Some((key, value)) = segment.split_once(':') else {
            return Err(InstallerError::TrustedCommentInvalid(format!(
                "malformed field '{segment}'"
            )));
        };
        if key.is_empty()
            || value.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(InstallerError::TrustedCommentInvalid(format!(
                "invalid key/value '{segment}'"
            )));
        }
        if fields.insert(key, value).is_some() {
            return Err(InstallerError::TrustedCommentInvalid(format!(
                "duplicate key '{key}'"
            )));
        }
    }

    let file = fields
        .get("file")
        .ok_or_else(|| InstallerError::TrustedCommentInvalid("missing 'file' field".into()))?;
    let version = fields
        .get("version")
        .ok_or_else(|| InstallerError::TrustedCommentInvalid("missing 'version' field".into()))?;

    Ok(TrustedComment {
        file: (*file).to_string(),
        version: (*version).to_string(),
        timestamp: fields.get("timestamp").map(|v| (*v).to_string()),
        channel: fields.get("channel").map(|v| (*v).to_string()),
    })
}

fn check_authenticated_metadata(
    pk: &DecodedPublicKey,
    sig: &DecodedSignature,
    channel: Channel,
    expected_version: &str,
    edition: &EditionConfig,
) -> Result<TrustedComment, InstallerError> {
    validate_channel_version(channel, expected_version, edition.min_version)?;
    let expected_filename = expected_setup_filename(edition, channel, expected_version)?;

    if pk.key_id != sig.key_id {
        return Err(InstallerError::SignatureMismatch);
    }

    let mut global_msg = Vec::with_capacity(64 + sig.trusted_comment_raw.len());
    global_msg.extend_from_slice(&sig.data_sig);
    global_msg.extend_from_slice(sig.trusted_comment_raw.as_bytes());
    UnparsedPublicKey::new(&ED25519, &pk.ed25519_key)
        .verify(&global_msg, &sig.global_sig)
        .map_err(|_| InstallerError::SignatureMismatch)?;

    let trusted = parse_trusted_comment(&sig.trusted_comment_raw)?;
    if trusted.file != expected_filename {
        return Err(InstallerError::TrustedFileMismatch {
            expected: expected_filename,
            actual: trusted.file,
        });
    }
    if trusted.version != expected_version {
        return Err(InstallerError::TrustedVersionMismatch {
            expected: expected_version.to_string(),
            actual: trusted.version,
        });
    }
    validate_channel_version(channel, &trusted.version, edition.min_version)?;
    if let Some(ref signed_channel) = trusted.channel
        && signed_channel != channel.path_segment()
    {
        return Err(InstallerError::TrustedChannelMismatch {
            expected: channel.path_segment(),
            actual: signed_channel.clone(),
        });
    }
    Ok(trusted)
}

pub fn verify_signature_metadata(
    pubkey_b64: &str,
    sig_b64: &str,
    channel: Channel,
    expected_version: &str,
    edition: &EditionConfig,
) -> Result<TrustedComment, InstallerError> {
    let pk = decode_pubkey(pubkey_b64)?;
    let sig = decode_signature(sig_b64)?;
    check_authenticated_metadata(&pk, &sig, channel, expected_version, edition)
}

pub fn verify_reader<R: Read>(
    reader: &mut R,
    pubkey_b64: &str,
    sig_b64: &str,
    channel: Channel,
    expected_version: &str,
    edition: &EditionConfig,
) -> Result<VerifiedPayload, InstallerError> {
    verify_reader_with_cancel(
        reader,
        pubkey_b64,
        sig_b64,
        channel,
        expected_version,
        edition,
        None,
    )
}

pub fn verify_reader_with_cancel<R: Read>(
    reader: &mut R,
    pubkey_b64: &str,
    sig_b64: &str,
    channel: Channel,
    expected_version: &str,
    edition: &EditionConfig,
    cancel: Option<&CancelGate>,
) -> Result<VerifiedPayload, InstallerError> {
    if cancel.is_some_and(CancelGate::is_cancelled) {
        return Err(InstallerError::Cancelled);
    }
    let pk = decode_pubkey(pubkey_b64)?;
    let sig = decode_signature(sig_b64)?;
    let trusted = check_authenticated_metadata(&pk, &sig, channel, expected_version, edition)?;

    let mut verifier = pk
        .minisign
        .verify_stream(&sig.minisign)
        .map_err(|_| InstallerError::SignatureMismatch)?;

    let mut sha256 = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    let mut magic = [0u8; 2];
    let mut magic_len: usize = 0;

    loop {
        if cancel.is_some_and(CancelGate::is_cancelled) {
            return Err(InstallerError::Cancelled);
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| InstallerError::Io(e.to_string()))?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        total = total.saturating_add(n as u64);
        if total > MAX_INSTALLER_BYTES {
            return Err(InstallerError::DownloadTooLarge {
                limit: MAX_INSTALLER_BYTES,
            });
        }
        if magic_len < 2 {
            let need = 2 - magic_len;
            let take = need.min(n);
            magic[magic_len..magic_len + take].copy_from_slice(&chunk[..take]);
            magic_len += take;
        }
        verifier.update(chunk);
        sha256.update(chunk);
    }

    if cancel.is_some_and(CancelGate::is_cancelled) {
        return Err(InstallerError::Cancelled);
    }

    verifier
        .finalize()
        .map_err(|_| InstallerError::SignatureMismatch)?;

    if total < MIN_INSTALLER_BYTES {
        return Err(InstallerError::PayloadTooSmall { size: total });
    }
    if magic != *b"MZ" {
        return Err(InstallerError::InvalidExecutableHeader);
    }

    let digest = sha256.finalize();
    let mut sha256_hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut sha256_hex, "{byte:02x}");
    }

    Ok(VerifiedPayload {
        sha256_hex,
        size_bytes: total,
        version: trusted.version,
        filename: trusted.file,
    })
}
