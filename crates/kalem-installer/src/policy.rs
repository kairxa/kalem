use semver::Version;
use url::{Host, Url};

use crate::config::{Channel, DOWNLOAD_HOST, DOWNLOAD_ORIGIN, EditionConfig, MANIFEST_HOST};
use crate::error::InstallerError;

pub fn validate_channel_version(
    channel: Channel,
    raw: &str,
    min_version: &str,
) -> Result<Version, InstallerError> {
    let invalid = || InstallerError::InvalidChannelVersion {
        channel: channel.cli_name(),
        version: raw.to_string(),
    };
    if raw.is_empty() || raw.len() > 128 {
        return Err(invalid());
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return Err(invalid());
    }
    let parsed = Version::parse(raw).map_err(|_| invalid())?;
    if !parsed.build.is_empty() {
        return Err(invalid());
    }
    if parsed.to_string() != raw {
        return Err(invalid());
    }
    if channel == Channel::Stable && !parsed.pre.is_empty() {
        return Err(invalid());
    }
    let floor = Version::parse(min_version).map_err(|_| invalid())?;
    if parsed < floor {
        return Err(InstallerError::VersionBelowFloor {
            version: raw.to_string(),
            minimum: min_version.to_string(),
        });
    }
    Ok(parsed)
}

pub fn expected_setup_filename(
    edition: &EditionConfig,
    channel: Channel,
    version: &str,
) -> Result<String, InstallerError> {
    validate_channel_version(channel, version, edition.min_version)?;
    let filename = edition.expected_filename(version);
    if !filename
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        || filename.contains("..")
    {
        return Err(InstallerError::InvalidUrl(format!(
            "unsafe installer filename '{filename}'"
        )));
    }
    Ok(filename)
}

fn check_raw_url_hygiene(raw: &str) -> Result<(), InstallerError> {
    if raw.is_empty() || raw.len() > 512 {
        return Err(InstallerError::InvalidUrl(
            "URL length out of bounds".into(),
        ));
    }
    if raw.bytes().any(|b| b <= 0x20 || b >= 0x7f) {
        return Err(InstallerError::InvalidUrl(
            "URL contains control or non-ASCII characters".into(),
        ));
    }
    if raw.contains('\\')
        || raw.contains('%')
        || raw.contains("..")
        || raw.contains('?')
        || raw.contains('#')
        || raw.contains('@')
    {
        return Err(InstallerError::InvalidUrl(
            "URL contains forbidden characters or traversal sequence".into(),
        ));
    }
    Ok(())
}

fn check_strict_https_host(raw: &str, expected_host: &str) -> Result<Url, InstallerError> {
    check_raw_url_hygiene(raw)?;
    let expected_prefix = format!("https://{expected_host}/");
    if !raw.starts_with(&expected_prefix) {
        return Err(InstallerError::InvalidUrl(format!(
            "URL must use https://{expected_host}/ without custom port or userinfo"
        )));
    }
    let parsed = Url::parse(raw).map_err(|e| InstallerError::InvalidUrl(e.to_string()))?;
    if parsed.scheme() != "https" {
        return Err(InstallerError::InvalidUrl(
            "URL scheme must be https".into(),
        ));
    }
    if parsed.host() != Some(Host::Domain(expected_host)) {
        return Err(InstallerError::InvalidUrl(format!(
            "URL host must be {expected_host}"
        )));
    }
    if parsed.port().is_some() {
        return Err(InstallerError::InvalidUrl(
            "URL must not specify a port".into(),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(InstallerError::InvalidUrl(
            "URL must not contain userinfo".into(),
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(InstallerError::InvalidUrl(
            "URL must not contain query or fragment".into(),
        ));
    }
    Ok(parsed)
}

pub fn validate_manifest_url(raw: &str, expected_path: &str) -> Result<Url, InstallerError> {
    let parsed = check_strict_https_host(raw, MANIFEST_HOST)?;
    let expected = format!("https://{MANIFEST_HOST}{expected_path}");
    if parsed.path() != expected_path || raw != expected || parsed.as_str() != expected {
        return Err(InstallerError::InvalidUrl(format!(
            "manifest URL must match {expected}"
        )));
    }
    Ok(parsed)
}

pub fn validate_download_url(
    raw: &str,
    channel: Channel,
    version: &str,
    edition: &EditionConfig,
) -> Result<Url, InstallerError> {
    let filename = expected_setup_filename(edition, channel, version)?;
    let expected_path = format!("/{}/{version}/{filename}", channel.path_segment());
    let expected_url = format!("{DOWNLOAD_ORIGIN}{expected_path}");
    let parsed = check_strict_https_host(raw, DOWNLOAD_HOST)?;
    if parsed.path() != expected_path || raw != expected_url || parsed.as_str() != expected_url {
        return Err(InstallerError::InvalidUrl(format!(
            "download URL must match {expected_url}"
        )));
    }
    Ok(parsed)
}
