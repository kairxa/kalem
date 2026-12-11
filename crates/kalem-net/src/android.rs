use std::sync::OnceLock;
use zeroize::Zeroizing;

pub type KeystoreGetFn = fn(&str, &str) -> Result<Option<Zeroizing<String>>, String>;

pub struct AndroidNetBridge {
    pub keystore_get: KeystoreGetFn,
    pub keystore_set: fn(&str, &str, &str) -> Result<(), String>,
    pub keystore_delete: fn(&str, &str) -> Result<(), String>,
    pub open_in_browser: fn(&str) -> Result<(), String>,
}

static BRIDGE: OnceLock<AndroidNetBridge> = OnceLock::new();

pub fn register_bridge(bridge: AndroidNetBridge) {
    let _ = BRIDGE.set(bridge);
}

#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
pub(crate) fn bridge() -> Result<&'static AndroidNetBridge, String> {
    BRIDGE
        .get()
        .ok_or_else(|| "Android network bridge is not registered".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unregistered_bridge_returns_explicit_error() {
        let cell: OnceLock<AndroidNetBridge> = OnceLock::new();
        assert!(cell.get().is_none());
        assert!(bridge().is_err());
    }
}
