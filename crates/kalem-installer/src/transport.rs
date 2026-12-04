use std::io::Write;
use std::sync::{Arc, Once, OnceLock};

use reqwest::{Client, redirect};
use tokio::runtime::{Builder as RuntimeBuilder, Runtime};
use url::Url;

use crate::config::{
    CONNECT_TIMEOUT, Channel, DOWNLOAD_IDLE_TIMEOUT, EditionConfig, MANIFEST_WALL_TIMEOUT,
    MAX_INSTALLER_BYTES, MAX_MANIFEST_BYTES, USER_AGENT,
};
use crate::error::InstallerError;
use crate::manifest::{ReleaseManifest, parse_manifest};
use crate::policy::{validate_download_url, validate_manifest_url};
use crate::staging::CancelGate;
use crate::verify::verify_signature_metadata;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestHttpResponse {
    Ok(Vec<u8>),
    NotFound,
    Status(u16),
}

pub trait Transport: Send + Sync {
    fn fetch_manifest(&self, url: &Url) -> Result<ManifestHttpResponse, InstallerError>;
    #[allow(clippy::too_many_arguments)]
    fn download_to(
        &self,
        url: &Url,
        channel: Channel,
        version: &str,
        edition: &EditionConfig,
        cancel: &CancelGate,
        writer: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<u64, InstallerError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelStatus {
    Available(ReleaseManifest),
    ComingSoon,
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelProbe {
    pub stable: ChannelStatus,
    pub early_access: ChannelStatus,
}

impl ChannelProbe {
    pub fn default_selection(&self) -> Option<Channel> {
        match (&self.stable, &self.early_access) {
            (ChannelStatus::Available(_), _) => Some(Channel::Stable),
            (ChannelStatus::ComingSoon, ChannelStatus::Available(_)) => Some(Channel::EarlyAccess),
            _ => None,
        }
    }

    pub fn has_any_available(&self) -> bool {
        matches!(self.stable, ChannelStatus::Available(_))
            || matches!(self.early_access, ChannelStatus::Available(_))
    }

    pub fn stable_errored(&self) -> bool {
        matches!(self.stable, ChannelStatus::Unavailable(_))
    }

    pub fn manifest_for(&self, channel: Channel) -> Option<&ReleaseManifest> {
        let status = match channel {
            Channel::Stable => &self.stable,
            Channel::EarlyAccess => &self.early_access,
        };
        match status {
            ChannelStatus::Available(m) => Some(m),
            _ => None,
        }
    }
}

pub fn probe_channel(
    transport: &dyn Transport,
    channel: Channel,
    edition: &EditionConfig,
) -> ChannelStatus {
    let raw_url = channel.manifest_url(edition);
    let expected_path = channel.manifest_path(edition);
    let url = match validate_manifest_url(raw_url, expected_path) {
        Ok(u) => u,
        Err(e) => return ChannelStatus::Unavailable(e.to_string()),
    };
    match transport.fetch_manifest(&url) {
        Ok(ManifestHttpResponse::Ok(bytes)) => match parse_manifest(&bytes, channel, edition) {
            Ok(manifest) => match verify_signature_metadata(
                edition.pubkey,
                &manifest.signature,
                channel,
                &manifest.version,
                edition,
            ) {
                Ok(_) => ChannelStatus::Available(manifest),
                Err(e) => ChannelStatus::Unavailable(e.to_string()),
            },
            Err(e) => ChannelStatus::Unavailable(e.to_string()),
        },
        Ok(ManifestHttpResponse::NotFound) => {
            if channel == Channel::Stable {
                ChannelStatus::ComingSoon
            } else {
                ChannelStatus::Unavailable(format!("HTTP 404 from {url}"))
            }
        }
        Ok(ManifestHttpResponse::Status(code)) => {
            ChannelStatus::Unavailable(format!("HTTP {code} from {url}"))
        }
        Err(e) => ChannelStatus::Unavailable(e.to_string()),
    }
}

pub fn probe_all_channels(transport: &dyn Transport, edition: &EditionConfig) -> ChannelProbe {
    ChannelProbe {
        stable: probe_channel(transport, Channel::Stable, edition),
        early_access: probe_channel(transport, Channel::EarlyAccess, edition),
    }
}

fn install_ring_provider() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn build_tls_config() -> Result<rustls::ClientConfig, InstallerError> {
    install_ring_provider();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = rustls_platform_verifier::Verifier::new(provider.clone())
        .map_err(|e| InstallerError::Network(format!("TLS platform verifier init failed: {e}")))?;
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(rustls::ALL_VERSIONS)
        .map_err(|e| InstallerError::Network(format!("TLS protocol setup failed: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(config)
}

pub fn run_on_shared_runtime<F, T>(future: F) -> Result<T, InstallerError>
where
    F: std::future::Future<Output = T>,
{
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    let rt = RUNTIME.get_or_init(|| {
        RuntimeBuilder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("async runtime init failed: {e}"))
    });
    match rt {
        Ok(runtime) => Ok(runtime.block_on(future)),
        Err(msg) => Err(InstallerError::Io(msg.clone())),
    }
}

#[derive(Debug, Default)]
pub struct HttpTransport;

impl HttpTransport {
    fn build_client(&self) -> Result<Client, InstallerError> {
        let tls = build_tls_config()?;
        Client::builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(redirect::Policy::none())
            .tls_backend_preconfigured(tls)
            .build()
            .map_err(|e| InstallerError::Network(e.to_string()))
    }
}

impl Transport for HttpTransport {
    fn fetch_manifest(&self, url: &Url) -> Result<ManifestHttpResponse, InstallerError> {
        let expected_path = url.path().to_string();
        validate_manifest_url(url.as_str(), &expected_path)?;

        let client = self.build_client()?;
        let url_clone = url.clone();

        run_on_shared_runtime(async move {
            tokio::time::timeout(MANIFEST_WALL_TIMEOUT, async move {
                let mut resp = client
                    .get(url_clone)
                    .send()
                    .await
                    .map_err(|e| InstallerError::Network(e.to_string()))?;

                validate_manifest_url(resp.url().as_str(), &expected_path)?;

                let status = resp.status().as_u16();
                if (300..=399).contains(&status) {
                    return Err(InstallerError::RedirectRejected(format!(
                        "HTTP {status} redirect refused"
                    )));
                }
                if status == 404 {
                    return Ok(ManifestHttpResponse::NotFound);
                }
                if status != 200 {
                    return Ok(ManifestHttpResponse::Status(status));
                }
                if let Some(len) = resp.content_length()
                    && len > MAX_MANIFEST_BYTES as u64
                {
                    return Err(InstallerError::ManifestTooLarge {
                        limit: MAX_MANIFEST_BYTES,
                    });
                }

                let mut body = Vec::new();
                while let Some(chunk) = resp
                    .chunk()
                    .await
                    .map_err(|e| InstallerError::Network(e.to_string()))?
                {
                    if body.len().saturating_add(chunk.len()) > MAX_MANIFEST_BYTES {
                        return Err(InstallerError::ManifestTooLarge {
                            limit: MAX_MANIFEST_BYTES,
                        });
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(ManifestHttpResponse::Ok(body))
            })
            .await
            .map_err(|_| InstallerError::Timeout("manifest request exceeded 20s deadline".into()))?
        })?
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

        let client = self.build_client()?;
        let url_clone = url.clone();

        run_on_shared_runtime(async move {
            let mut resp = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(InstallerError::Cancelled),
                res = tokio::time::timeout(DOWNLOAD_IDLE_TIMEOUT, client.get(url_clone).send()) => {
                    match res {
                        Ok(Ok(r)) => r,
                        Ok(Err(e)) => return Err(InstallerError::Network(e.to_string())),
                        Err(_) => return Err(InstallerError::Timeout("download connection timed out".into())),
                    }
                }
            };

            validate_download_url(resp.url().as_str(), channel, version, edition)?;

            let status = resp.status().as_u16();
            if (300..=399).contains(&status) {
                return Err(InstallerError::RedirectRejected(format!(
                    "HTTP {status} redirect refused"
                )));
            }
            if status != 200 {
                return Err(InstallerError::HttpStatus {
                    status,
                    url: resp.url().to_string(),
                });
            }

            let content_length = resp.content_length();
            if let Some(len) = content_length
                && len > MAX_INSTALLER_BYTES
            {
                return Err(InstallerError::DownloadTooLarge {
                    limit: MAX_INSTALLER_BYTES,
                });
            }

            let mut downloaded: u64 = 0;
            loop {
                let maybe_chunk = tokio::select! {
                    biased;
                    _ = cancel.cancelled() => return Err(InstallerError::Cancelled),
                    res = tokio::time::timeout(DOWNLOAD_IDLE_TIMEOUT, resp.chunk()) => {
                        match res {
                            Ok(Ok(c)) => c,
                            Ok(Err(e)) => return Err(InstallerError::Network(e.to_string())),
                            Err(_) => return Err(InstallerError::Timeout("download stalled for 30s".into())),
                        }
                    }
                };
                let Some(chunk) = maybe_chunk else {
                    break;
                };
                downloaded = downloaded.saturating_add(chunk.len() as u64);
                if downloaded > MAX_INSTALLER_BYTES {
                    return Err(InstallerError::DownloadTooLarge {
                        limit: MAX_INSTALLER_BYTES,
                    });
                }
                writer
                    .write_all(&chunk)
                    .map_err(|e| InstallerError::Io(e.to_string()))?;
                on_progress(downloaded, content_length);
            }

            Ok(downloaded)
        })?
    }
}
