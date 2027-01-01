use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use semver::Version;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::UpdaterExt;
use url::Url;

use crate::core::log;
use crate::core::update::{self, DOWNLOAD_CAP, Found, Source, TARGET, USER_AGENT, UpdateFailure};

pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

pub struct PluginSource<R: Runtime> {
    pub app: AppHandle<R>,
    pub read_timeout: Duration,
    pub no_proxy: bool,
}

impl<R: Runtime> PluginSource<R> {
    pub fn new(app: AppHandle<R>) -> Self {
        Self {
            app,
            read_timeout: READ_TIMEOUT,
            no_proxy: false,
        }
    }

    pub fn updater(&self) -> Result<tauri_plugin_updater::Updater, UpdateFailure> {
        crate::core::research::net::install_crypto_provider();
        let builder = self
            .app
            .updater_builder()
            .target(TARGET)
            .timeout(Duration::from_secs(30))
            .version_comparator(|current, release| update::is_eligible(&current, &release.version))
            .configure_client({
                let read = self.read_timeout;
                move |c| {
                    c.user_agent(USER_AGENT)
                        .connect_timeout(Duration::from_secs(15))
                        .read_timeout(read)
                }
            })
            .on_before_exit({
                let app = self.app.clone();
                move || {
                    EXITING.store(true, Ordering::SeqCst);
                    log("update: handing over to the installer");
                    app.cleanup_before_exit();
                }
            });
        let builder = if self.no_proxy {
            builder.no_proxy()
        } else {
            builder
        };
        builder.build().map_err(|e| failure_of(&e))
    }
}

pub static EXITING: AtomicBool = AtomicBool::new(false);

pub static LAST: std::sync::Mutex<Option<tauri_plugin_updater::Update>> =
    std::sync::Mutex::new(None);

impl<R: Runtime> Source for PluginSource<R> {
    fn check(&self, _running: &Version) -> Result<Option<Found>, UpdateFailure> {
        let updater = self.updater()?;
        let found = tauri::async_runtime::block_on(updater.check()).map_err(|e| failure_of(&e))?;
        let Some(u) = found else { return Ok(None) };
        let version = Version::parse(&u.version).map_err(|_| UpdateFailure::BadManifest)?;
        let out = Found {
            version,
            notes: u.body.clone(),
            pub_date: u
                .date
                .and_then(|d| chrono::DateTime::from_timestamp(d.unix_timestamp(), 0))
                .map(|d| d.to_rfc3339()),
            url: u.download_url.clone(),
            signature: u.signature.clone(),
        };
        *LAST.lock().unwrap_or_else(|p| p.into_inner()) = Some(u);
        Ok(Some(out))
    }

    fn download(
        &self,
        found: &Found,
        progress: &mut dyn FnMut(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, UpdateFailure> {
        let update = LAST
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .filter(|u| u.download_url == found.url)
            .ok_or(UpdateFailure::Io)?;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel::<(u64, Option<u64>)>();
        let stop_in = stop.clone();
        let task = tauri::async_runtime::spawn(async move {
            let mut got: u64 = 0;
            update
                .download(
                    |n, total| {
                        got += n as u64;
                        if got > DOWNLOAD_CAP || total.is_some_and(|t| t > DOWNLOAD_CAP) {
                            stop_in.store(true, Ordering::SeqCst);
                        }
                        let _ = tx.send((got, total));
                    },
                    || {},
                )
                .await
        });
        let mut last: Option<(u64, Option<u64>)> = None;
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(p) => {
                    progress(p.0, p.1);
                    last = Some(p);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if stop.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
                task.abort();
                return Err(UpdateFailure::Download);
            }
        }
        let result = tauri::async_runtime::block_on(task).map_err(|_| UpdateFailure::Download)?;
        match result {
            Ok(bytes) => Ok(bytes),
            Err(e) => {
                let short = last.is_some_and(|(got, total)| total.is_some_and(|t| got < t));
                Err(if short {
                    UpdateFailure::Download
                } else {
                    download_failure_of(&e)
                })
            }
        }
    }

    fn endpoint(&self) -> Url {
        self.app
            .config()
            .plugins
            .0
            .get("updater")
            .and_then(|u| u.get("endpoints"))
            .and_then(|e| e.get(0))
            .and_then(|e| e.as_str())
            .and_then(|e| Url::parse(e).ok())
            .unwrap_or_else(|| Url::parse("https://updates.kalem.ink/").expect("a valid url"))
    }
}

pub fn failure_of(e: &tauri_plugin_updater::Error) -> UpdateFailure {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => UpdateFailure::BadSignature,
        E::ReleaseNotFound => UpdateFailure::Server,
        E::Serialization(_)
        | E::Semver(_)
        | E::UrlParse(_)
        | E::TargetNotFound(_)
        | E::TargetsNotFound(_)
        | E::InvalidUpdaterFormat => UpdateFailure::BadManifest,
        E::Reqwest(r) if r.is_decode() => UpdateFailure::BadManifest,
        E::Reqwest(r) if r.is_connect() || r.is_timeout() => UpdateFailure::Offline,
        E::Reqwest(_) | E::Network(_) => UpdateFailure::Download,
        E::Io(_) => UpdateFailure::Io,
        _ => UpdateFailure::Server,
    }
}

pub fn download_failure_of(e: &tauri_plugin_updater::Error) -> UpdateFailure {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(r) if r.is_connect() || r.is_timeout() => UpdateFailure::Offline,
        E::Reqwest(_) | E::Network(_) => UpdateFailure::Download,
        other => failure_of(other),
    }
}
