use crate::config::{Channel, EditionConfig};
use crate::error::InstallerError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub const fn from_win32_lang_id(lang_id: u16) -> Self {
        if (lang_id & 0x03ff) == 0x21 {
            Self::Id
        } else {
            Self::En
        }
    }

    pub fn from_locale_tag(tag: &str) -> Self {
        let lower = tag.trim().to_ascii_lowercase();
        if lower == "id" || lower.starts_with("id-") || lower.starts_with("id_") {
            Self::Id
        } else {
            Self::En
        }
    }

    #[cfg(target_os = "windows")]
    pub fn detect_system() -> Self {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
        // SAFETY: GetUserDefaultUILanguage takes no arguments and returns the current user's UI LANGID.
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        Self::from_win32_lang_id(lang_id)
    }

    #[cfg(not(target_os = "windows"))]
    pub fn detect_system() -> Self {
        std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LANG"))
            .map(|v| Self::from_locale_tag(&v))
            .unwrap_or(Self::En)
    }
}

pub struct Strings {
    pub window_title: &'static str,
    pub heading: &'static str,
    pub subtitle: &'static str,
    pub checking: &'static str,
    pub choose_channel: &'static str,
    pub stable_error_hint: &'static str,
    pub stable_coming_soon: &'static str,
    pub stable_unavailable: &'static str,
    pub early_access_unavailable: &'static str,
    pub install_btn: &'static str,
    pub install_stable_btn: &'static str,
    pub install_early_btn: &'static str,
    pub retry_btn: &'static str,
    pub cancel_btn: &'static str,
    pub close_btn: &'static str,
    pub cancelling: &'static str,
    pub verifying: &'static str,
    pub launching: &'static str,
    pub cancelled: &'static str,
    pub error_title: &'static str,
    pub no_channels: &'static str,
    pub lang: Lang,
}

#[cfg(not(feature = "ai"))]
const EN_TITLE: &str = "Kalem Installer";
#[cfg(not(feature = "ai"))]
const EN_HEADING: &str = "Install Kalem";
#[cfg(not(feature = "ai"))]
const ID_TITLE: &str = "Pemasang Kalem";
#[cfg(not(feature = "ai"))]
const ID_HEADING: &str = "Pasang Kalem";

#[cfg(feature = "ai")]
const EN_TITLE: &str = "Kalem AI Installer";
#[cfg(feature = "ai")]
const EN_HEADING: &str = "Install Kalem AI";
#[cfg(feature = "ai")]
const ID_TITLE: &str = "Pemasang Kalem AI";
#[cfg(feature = "ai")]
const ID_HEADING: &str = "Pasang Kalem AI";

impl Strings {
    pub const fn for_lang(lang: Lang) -> Self {
        match lang {
            Lang::En => Self {
                window_title: EN_TITLE,
                heading: EN_HEADING,
                subtitle: "Downloads the latest signed release directly from kalem.ink.",
                checking: "Checking available releases...",
                choose_channel: "Select a release channel and click Install.",
                stable_error_hint: "Could not check Stable. Click Retry, or choose Early Access manually.",
                stable_coming_soon: "Stable \u{2014} coming soon",
                stable_unavailable: "Stable \u{2014} unavailable",
                early_access_unavailable: "Early Access \u{2014} unavailable",
                install_btn: "Install",
                install_stable_btn: "Install Stable",
                install_early_btn: "Install Early Access",
                retry_btn: "Retry",
                cancel_btn: "Cancel",
                close_btn: "Close",
                cancelling: "Cancelling...",
                verifying: "Verifying cryptographic signature...",
                launching: "Starting installer...",
                cancelled: "Installation cancelled.",
                error_title: "Installation Error",
                no_channels: "No installable release channel is currently available.",
                lang: Lang::En,
            },
            Lang::Id => Self {
                window_title: ID_TITLE,
                heading: ID_HEADING,
                subtitle: "Mengunduh rilis bertanda tangan terbaru langsung dari kalem.ink.",
                checking: "Memeriksa rilis yang tersedia...",
                choose_channel: "Pilih saluran rilis lalu klik Pasang.",
                stable_error_hint: "Tidak dapat memeriksa Stabil. Klik Coba lagi, atau pilih Akses Awal secara manual.",
                stable_coming_soon: "Stabil \u{2014} segera hadir",
                stable_unavailable: "Stabil \u{2014} tidak tersedia",
                early_access_unavailable: "Akses Awal \u{2014} tidak tersedia",
                install_btn: "Pasang",
                install_stable_btn: "Pasang Stabil",
                install_early_btn: "Pasang Akses Awal",
                retry_btn: "Coba lagi",
                cancel_btn: "Batal",
                close_btn: "Tutup",
                cancelling: "Membatalkan...",
                verifying: "Memverifikasi tanda tangan kriptografis...",
                launching: "Menjalankan pemasang...",
                cancelled: "Pemasangan dibatalkan.",
                error_title: "Kesalahan Pemasangan",
                no_channels: "Tidak ada saluran rilis yang dapat dipasang saat ini.",
                lang: Lang::Id,
            },
        }
    }

    pub fn install_label_for(&self, channel: Option<Channel>) -> &'static str {
        match channel {
            Some(Channel::Stable) => self.install_stable_btn,
            Some(Channel::EarlyAccess) => self.install_early_btn,
            None => self.install_btn,
        }
    }

    pub fn channel_available_label(&self, channel: Channel, version: &str) -> String {
        match (self.lang, channel) {
            (Lang::En, Channel::Stable) => format!("Stable \u{2014} {version}"),
            (Lang::En, Channel::EarlyAccess) => format!("Early Access \u{2014} {version}"),
            (Lang::Id, Channel::Stable) => format!("Stabil \u{2014} {version}"),
            (Lang::Id, Channel::EarlyAccess) => format!("Akses Awal \u{2014} {version}"),
        }
    }

    pub fn downloading_status(&self, version: &str, downloaded: u64, total: Option<u64>) -> String {
        let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
        match (self.lang, total) {
            (Lang::En, Some(t)) if t > 0 => {
                let pct = ((downloaded.saturating_mul(100)) / t).min(100);
                let tot_mb = t as f64 / (1024.0 * 1024.0);
                format!("Downloading {version}... {pct}% ({dl_mb:.1} / {tot_mb:.1} MB)")
            }
            (Lang::En, _) => format!("Downloading {version}... ({dl_mb:.1} MB)"),
            (Lang::Id, Some(t)) if t > 0 => {
                let pct = ((downloaded.saturating_mul(100)) / t).min(100);
                let tot_mb = t as f64 / (1024.0 * 1024.0);
                format!("Mengunduh {version}... {pct}% ({dl_mb:.1} / {tot_mb:.1} MB)")
            }
            (Lang::Id, _) => format!("Mengunduh {version}... ({dl_mb:.1} MB)"),
        }
    }

    pub fn stable_coming_soon_cli(&self, edition: &EditionConfig) -> String {
        match self.lang {
            Lang::En => format!(
                "{} Stable is not yet published (coming soon). Re-run with --channel early-access to install Early Access.",
                edition.edition_name
            ),
            Lang::Id => format!(
                "{} Stabil belum dirilis (segera hadir). Jalankan ulang dengan --channel early-access untuk memasang Akses Awal.",
                edition.edition_name
            ),
        }
    }

    pub fn format_error(&self, err: &InstallerError) -> String {
        match (self.lang, err) {
            (Lang::Id, InstallerError::SignatureMismatch) => {
                "Verifikasi tanda tangan kriptografis gagal. Berkas tidak akan dijalankan.".into()
            }
            (Lang::Id, InstallerError::Network(detail)) => {
                format!("Kesalahan jaringan: {detail}")
            }
            (Lang::Id, InstallerError::Timeout(detail)) => {
                format!("Waktu koneksi habis: {detail}")
            }
            (Lang::Id, InstallerError::Cancelled) => self.cancelled.into(),
            (Lang::Id, InstallerError::LaunchFailed(detail)) => {
                format!("Tidak dapat menjalankan pemasang: {detail}")
            }
            (_, other) => other.to_string(),
        }
    }
}
