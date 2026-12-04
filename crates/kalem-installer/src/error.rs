use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallerError {
    InvalidChannelVersion {
        channel: &'static str,
        version: String,
    },
    VersionBelowFloor {
        version: String,
        minimum: String,
    },
    InvalidUrl(String),
    RedirectRejected(String),
    HttpStatus {
        status: u16,
        url: String,
    },
    Network(String),
    Timeout(String),
    ManifestTooLarge {
        limit: usize,
    },
    InvalidManifest(String),
    PlatformMismatch,
    MissingPlatform,
    DownloadTooLarge {
        limit: u64,
    },
    PayloadTooSmall {
        size: u64,
    },
    InvalidExecutableHeader,
    InvalidPublicKey(String),
    InvalidSignature(String),
    SignatureMismatch,
    TrustedCommentInvalid(String),
    TrustedFileMismatch {
        expected: String,
        actual: String,
    },
    TrustedVersionMismatch {
        expected: String,
        actual: String,
    },
    TrustedChannelMismatch {
        expected: &'static str,
        actual: String,
    },
    ChannelUnavailable {
        channel: &'static str,
        reason: String,
    },
    Cancelled,
    FileSecurityViolation(String),
    Io(String),
    LaunchFailed(String),
    InstallerExited {
        code: u32,
    },
}

impl fmt::Display for InstallerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidChannelVersion { channel, version } => {
                write!(f, "invalid version '{version}' for {channel} channel")
            }
            Self::VersionBelowFloor { version, minimum } => {
                write!(
                    f,
                    "release version '{version}' is below minimum supported version '{minimum}'"
                )
            }
            Self::InvalidUrl(msg) => write!(f, "invalid URL: {msg}"),
            Self::RedirectRejected(msg) => write!(f, "redirect rejected: {msg}"),
            Self::HttpStatus { status, url } => write!(f, "HTTP {status} from {url}"),
            Self::Network(msg) => write!(f, "network error: {msg}"),
            Self::Timeout(msg) => write!(f, "connection timed out: {msg}"),
            Self::ManifestTooLarge { limit } => {
                write!(f, "manifest exceeds maximum size of {limit} bytes")
            }
            Self::InvalidManifest(msg) => write!(f, "invalid manifest: {msg}"),
            Self::PlatformMismatch => {
                write!(
                    f,
                    "manifest windows-x86_64-nsis and windows-x86_64 entries disagree"
                )
            }
            Self::MissingPlatform => {
                write!(f, "manifest has no Windows x86_64 installer entry")
            }
            Self::DownloadTooLarge { limit } => {
                write!(f, "installer exceeds maximum size of {limit} bytes")
            }
            Self::PayloadTooSmall { size } => {
                write!(f, "downloaded file is too small ({size} bytes)")
            }
            Self::InvalidExecutableHeader => {
                write!(f, "downloaded file is not a valid Windows executable")
            }
            Self::InvalidPublicKey(msg) => write!(f, "invalid public key: {msg}"),
            Self::InvalidSignature(msg) => write!(f, "invalid signature: {msg}"),
            Self::SignatureMismatch => write!(f, "cryptographic signature verification failed"),
            Self::TrustedCommentInvalid(msg) => write!(f, "invalid trusted comment: {msg}"),
            Self::TrustedFileMismatch { expected, actual } => {
                write!(
                    f,
                    "signed filename '{actual}' does not match expected '{expected}'"
                )
            }
            Self::TrustedVersionMismatch { expected, actual } => {
                write!(
                    f,
                    "signed version '{actual}' does not match manifest version '{expected}'"
                )
            }
            Self::TrustedChannelMismatch { expected, actual } => {
                write!(
                    f,
                    "signed channel '{actual}' does not match expected '{expected}'"
                )
            }
            Self::ChannelUnavailable { channel, reason } => {
                write!(f, "{channel} channel is unavailable: {reason}")
            }
            Self::Cancelled => write!(f, "installation cancelled"),
            Self::FileSecurityViolation(msg) => write!(f, "file security check failed: {msg}"),
            Self::Io(msg) => write!(f, "I/O error: {msg}"),
            Self::LaunchFailed(msg) => write!(f, "could not start installer: {msg}"),
            Self::InstallerExited { code } => {
                write!(f, "installer exited with status code {code}")
            }
        }
    }
}

impl std::error::Error for InstallerError {}
