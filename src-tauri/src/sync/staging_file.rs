use kalem_sync_engine::crypto::secret::Zeroizing;

use super::http::STAGING_BASE_URL;

pub(super) const SECRET_VAR: &str = "KALEM_SYNC_STAGING_SECRET_FILE";

#[cfg_attr(not(test), allow(dead_code))]
pub(super) enum Mode {
    SignIn {
        login: String,
        password: Zeroizing<String>,
    },
    SignUp,
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct Secrets {
    pub(super) header: (String, String),
    pub(super) mode: Mode,
    pub(super) host: String,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mode = match self.mode {
            Mode::SignIn { .. } => "SignIn",
            Mode::SignUp => "SignUp",
        };
        write!(f, "Secrets {{ mode: {mode} }}")
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum SecretError {
    BadLine,
    DuplicateKey,
    NoHeader,
    TwoHeaders,
    LoginNeedsPassword,
    PasswordNeedsLogin,
    RefusedHost,
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadLine => write!(f, "a line is not `key: value` with both sides set"),
            Self::DuplicateKey => write!(f, "a key repeats"),
            Self::NoHeader => {
                write!(
                    f,
                    "no header line (want exactly one beside login/password/host)"
                )
            }
            Self::TwoHeaders => {
                write!(
                    f,
                    "two header lines (want exactly one beside login/password/host)"
                )
            }
            Self::LoginNeedsPassword => write!(f, "a login line needs a password line"),
            Self::PasswordNeedsLogin => write!(f, "a password line needs a login line"),
            Self::RefusedHost => write!(f, "a host line names only the staging base (D6.4)"),
        }
    }
}

impl std::error::Error for SecretError {}

pub(super) fn parse_secrets(text: &str) -> Result<Secrets, SecretError> {
    let mut header: Option<(String, String)> = None;
    let mut login: Option<String> = None;
    let mut password: Option<Zeroizing<String>> = None;
    let mut host: Option<String> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let (key, value) = line.split_once(':').ok_or(SecretError::BadLine)?;
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            return Err(SecretError::BadLine);
        }
        match key {
            "login" => {
                if login.replace(value.to_owned()).is_some() {
                    return Err(SecretError::DuplicateKey);
                }
            }
            "password" => {
                if password.replace(Zeroizing::new(value.to_owned())).is_some() {
                    return Err(SecretError::DuplicateKey);
                }
            }
            "host" => {
                if host.replace(value.to_owned()).is_some() {
                    return Err(SecretError::DuplicateKey);
                }
            }
            _ => {
                if header.replace((key.to_owned(), value.to_owned())).is_some() {
                    return Err(SecretError::TwoHeaders);
                }
            }
        }
    }
    let header = header.ok_or(SecretError::NoHeader)?;
    let name = reqwest::header::HeaderName::from_bytes(header.0.as_bytes())
        .map_err(|_| SecretError::BadLine)?;
    let name = name.as_str();
    if matches!(
        name,
        "host"
            | "authorization"
            | "proxy-authorization"
            | "cookie"
            | "connection"
            | "upgrade"
            | "content-length"
            | "transfer-encoding"
            | "forwarded"
    ) || name.starts_with("sec-websocket-")
        || name.starts_with("x-forwarded-")
    {
        return Err(SecretError::BadLine);
    }
    reqwest::header::HeaderValue::from_str(&header.1).map_err(|_| SecretError::BadLine)?;
    let mode = match (login, password) {
        (Some(login), Some(password)) => Mode::SignIn { login, password },
        (None, None) => Mode::SignUp,
        (Some(_), None) => return Err(SecretError::LoginNeedsPassword),
        (None, Some(_)) => return Err(SecretError::PasswordNeedsLogin),
    };
    let host = host.unwrap_or_else(|| STAGING_BASE_URL.to_owned());
    if host != STAGING_BASE_URL {
        return Err(SecretError::RefusedHost);
    }
    Ok(Secrets { header, mode, host })
}

pub(super) fn resolve(
    var: Option<impl AsRef<std::path::Path>>,
) -> Result<Option<Secrets>, SecretError> {
    let Some(path) = var else {
        return Ok(None);
    };
    let Ok(text) = std::fs::read_to_string(path).map(Zeroizing::new) else {
        return Ok(None);
    };
    parse_secrets(&text).map(Some)
}

#[cfg(all(kalem_staging, target_os = "android"))]
static ANDROID_FALLBACK_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[cfg(all(kalem_staging, target_os = "android"))]
pub(crate) fn set_android_fallback_dir(dir: std::path::PathBuf) {
    let _ = ANDROID_FALLBACK_DIR.set(dir);
}

pub(super) fn header() -> Option<&'static (String, String)> {
    static HEADER: std::sync::OnceLock<Option<(String, String)>> = std::sync::OnceLock::new();
    HEADER
        .get_or_init(|| {
            let from_env = resolve(std::env::var_os(SECRET_VAR))
                .ok()
                .flatten()
                .map(|secrets| secrets.header);
            #[cfg(all(kalem_staging, target_os = "android"))]
            if from_env.is_none() {
                return ANDROID_FALLBACK_DIR
                    .get()
                    .and_then(|dir| resolve(Some(dir.join("staging-header"))).ok().flatten())
                    .map(|secrets| secrets.header);
            }
            from_env
        })
        .as_ref()
}
