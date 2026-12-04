use std::time::Duration;

pub const RELEASE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkzNURGQ0E4RTNFRDIxQjEKUldTeEllM2pxUHhkazQwWnhMeXJ1OE5HMzFueVVrRDNPRzQwc3hLZDhjU3BLSURDSkhYU1ZiTFgK";
pub const MIN_RELEASE_VERSION: &str = "0.1.0-alpha.5";

pub const MANIFEST_HOST: &str = "updates.kalem.ink";
pub const DOWNLOAD_HOST: &str = "dl.kalem.ink";
pub const DOWNLOAD_ORIGIN: &str = "https://dl.kalem.ink";
pub const USER_AGENT: &str = "kalem-stub-installer/0.1";

pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
pub const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;
pub const MIN_INSTALLER_BYTES: u64 = 64;
pub const MAX_SIGNATURE_BYTES: usize = 4096;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const MANIFEST_WALL_TIMEOUT: Duration = Duration::from_secs(20);
pub const DOWNLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(not(feature = "ai"))]
pub const IS_AI_EDITION: bool = false;
#[cfg(not(feature = "ai"))]
pub const EDITION_NAME: &str = "Kalem";
#[cfg(not(feature = "ai"))]
pub const INSTALLER_TITLE: &str = "Kalem Installer";
#[cfg(not(feature = "ai"))]
pub const BIN_NAME: &str = "kalem-installer.exe";
#[cfg(not(feature = "ai"))]
pub const SETUP_PREFIX: &str = "kalem_";
#[cfg(not(feature = "ai"))]
pub const STABLE_MANIFEST_PATH: &str = "/stable.json";
#[cfg(not(feature = "ai"))]
pub const EARLY_ACCESS_MANIFEST_PATH: &str = "/alpha.json";
#[cfg(not(feature = "ai"))]
pub const STABLE_MANIFEST_URL: &str = "https://updates.kalem.ink/stable.json";
#[cfg(not(feature = "ai"))]
pub const EARLY_ACCESS_MANIFEST_URL: &str = "https://updates.kalem.ink/alpha.json";

#[cfg(feature = "ai")]
pub const IS_AI_EDITION: bool = true;
#[cfg(feature = "ai")]
pub const EDITION_NAME: &str = "Kalem AI";
#[cfg(feature = "ai")]
pub const INSTALLER_TITLE: &str = "Kalem AI Installer";
#[cfg(feature = "ai")]
pub const BIN_NAME: &str = "kalem-ai-installer.exe";
#[cfg(feature = "ai")]
pub const SETUP_PREFIX: &str = "kalem-ai_";
#[cfg(feature = "ai")]
pub const STABLE_MANIFEST_PATH: &str = "/stable-ai.json";
#[cfg(feature = "ai")]
pub const EARLY_ACCESS_MANIFEST_PATH: &str = "/alpha-ai.json";
#[cfg(feature = "ai")]
pub const STABLE_MANIFEST_URL: &str = "https://updates.kalem.ink/stable-ai.json";
#[cfg(feature = "ai")]
pub const EARLY_ACCESS_MANIFEST_URL: &str = "https://updates.kalem.ink/alpha-ai.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    EarlyAccess,
}

impl Channel {
    pub const fn path_segment(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::EarlyAccess => "alpha",
        }
    }

    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::EarlyAccess => "early-access",
        }
    }

    pub const fn manifest_path(self, edition: &EditionConfig) -> &'static str {
        match self {
            Self::Stable => edition.stable_manifest_path,
            Self::EarlyAccess => edition.early_access_manifest_path,
        }
    }

    pub const fn manifest_url(self, edition: &EditionConfig) -> &'static str {
        match self {
            Self::Stable => edition.stable_manifest_url,
            Self::EarlyAccess => edition.early_access_manifest_url,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditionConfig {
    pub is_ai: bool,
    pub edition_name: &'static str,
    pub installer_title: &'static str,
    pub bin_name: &'static str,
    pub setup_prefix: &'static str,
    pub stable_manifest_path: &'static str,
    pub early_access_manifest_path: &'static str,
    pub stable_manifest_url: &'static str,
    pub early_access_manifest_url: &'static str,
    pub pubkey: &'static str,
    pub min_version: &'static str,
}

impl EditionConfig {
    pub const fn compiled() -> Self {
        Self {
            is_ai: IS_AI_EDITION,
            edition_name: EDITION_NAME,
            installer_title: INSTALLER_TITLE,
            bin_name: BIN_NAME,
            setup_prefix: SETUP_PREFIX,
            stable_manifest_path: STABLE_MANIFEST_PATH,
            early_access_manifest_path: EARLY_ACCESS_MANIFEST_PATH,
            stable_manifest_url: STABLE_MANIFEST_URL,
            early_access_manifest_url: EARLY_ACCESS_MANIFEST_URL,
            pubkey: RELEASE_PUBKEY,
            min_version: MIN_RELEASE_VERSION,
        }
    }

    pub fn expected_filename(&self, version: &str) -> String {
        format!("{}{version}_x64-setup.exe", self.setup_prefix)
    }
}
