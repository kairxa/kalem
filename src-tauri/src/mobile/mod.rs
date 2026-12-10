use std::ffi::{CString, c_char, c_int};

mod jni_bridge;
pub(crate) use jni_bridge::share_file;
#[cfg(feature = "sync")]
pub(crate) use jni_bridge::start_network_monitor;
#[cfg(any(feature = "sync", feature = "publish"))]
pub(crate) use jni_bridge::{keystore_delete, keystore_get, keystore_set, open_in_browser};

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

pub(crate) fn log(message: &str) {
    const ANDROID_LOG_INFO: c_int = 4;
    let message = CString::new(message.replace('\0', "\\0")).expect("nul bytes escaped");
    // SAFETY: Both C strings live for the call; liblog copies the message into its log buffer.
    unsafe { __android_log_write(ANDROID_LOG_INFO, c"kalem".as_ptr(), message.as_ptr()) };
}

pub(crate) fn tls_config() -> rustls::ClientConfig {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::ClientConfig::builder_with_provider(
        crate::core::research::net::crypto_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .expect("hybrid PQ provider supports the default TLS versions")
    .with_root_certificates(roots)
    .with_no_client_auth()
}
