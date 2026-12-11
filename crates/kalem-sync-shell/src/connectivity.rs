use std::sync::{Arc, Mutex, Weak};

use super::worker::{Msg, Slot};

pub(super) struct Edges {
    slot: Weak<Slot>,
    last: Mutex<Option<bool>>,
}

impl Edges {
    pub(super) fn new(slot: &Arc<Slot>) -> Self {
        Self {
            slot: Arc::downgrade(slot),
            last: Mutex::new(None),
        }
    }

    pub(super) fn note(&self, available: bool, level: &'static str) {
        let Ok(mut last) = self.last.lock() else {
            return;
        };
        match last.replace(available) {
            None => super::log_timing(format_args!("OS connectivity initial level={level}")),
            Some(previous) if previous != available => {
                let edge = if available { "up" } else { "down" };
                super::log_timing(format_args!("OS connectivity edge={edge} level={level}"));
                if let Some(worker) = self.slot.upgrade().and_then(|slot| slot.get()) {
                    worker.send(if available {
                        Msg::NetworkRestored
                    } else {
                        Msg::NetworkDown
                    });
                }
            }
            Some(_) => {}
        }
    }

    #[cfg(target_os = "linux")]
    fn note_linux(&self, available: bool) {
        self.note(
            available,
            if available {
                "available"
            } else {
                "unavailable"
            },
        );
    }
}

pub struct ConnectivityGuard {
    #[cfg(windows)]
    _subscription: windows::Subscription,
}

pub fn install(
    slot: &Arc<Slot>,
    #[cfg(target_os = "android")] start_monitor: fn() -> bool,
) -> Option<ConnectivityGuard> {
    let edges = Edges::new(slot);
    #[cfg(target_os = "linux")]
    {
        use gio::prelude::NetworkMonitorExt;
        let monitor = gio::NetworkMonitor::default();
        edges.note_linux(monitor.is_network_available());
        monitor.connect_network_changed(move |_, available| edges.note_linux(available));
        None
    }
    #[cfg(windows)]
    {
        windows::Subscription::new(edges).map(|_subscription| ConnectivityGuard { _subscription })
    }
    #[cfg(target_os = "android")]
    {
        let _ = install_android_with_monitor(edges, start_monitor);
        None
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "android")))]
    {
        let _ = edges;
        None
    }
}

#[cfg(target_os = "android")]
pub fn note_android(available: bool) {
    android::note(available);
}

#[cfg(any(test, target_os = "android"))]
pub(crate) fn install_android_with_monitor(edges: Edges, start_monitor: fn() -> bool) -> bool {
    android::install_with(edges, start_monitor)
}

#[cfg(any(test, target_os = "android"))]
mod android {
    use super::Edges;
    use std::sync::OnceLock;

    static EDGES: OnceLock<Edges> = OnceLock::new();

    pub(super) fn install_with(edges: Edges, start_monitor: fn() -> bool) -> bool {
        let _ = EDGES.set(edges);
        let ok = start_monitor();
        if !ok {
            super::super::log_timing(format_args!(
                "OS connectivity registration unavailable: android"
            ));
        }
        ok
    }

    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(super) fn note(available: bool) {
        if let Some(edges) = EDGES.get() {
            edges.note(available, if available { "validated" } else { "lost" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static MONITOR_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn fake_start_monitor() -> bool {
        MONITOR_CALLS.fetch_add(1, Ordering::SeqCst);
        true
    }

    #[test]
    fn android_monitor_hook_invoked() {
        let before = MONITOR_CALLS.load(Ordering::SeqCst);
        let slot = Arc::new(Slot::default());
        assert!(install_android_with_monitor(
            Edges::new(&slot),
            fake_start_monitor
        ));
        assert_eq!(MONITOR_CALLS.load(Ordering::SeqCst), before + 1);
    }
}

#[cfg(windows)]
mod windows {
    use super::Edges;
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE, WIN32_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        CancelMibChangeNotify2, PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK,
    };
    use windows_sys::Win32::Networking::WinSock::{
        NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess,
        NetworkConnectivityLevelHintInternetAccess, NetworkConnectivityLevelHintLocalAccess,
        NetworkConnectivityLevelHintNone,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };

    type Register = unsafe extern "system" fn(
        PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK,
        *const c_void,
        u8,
        *mut HANDLE,
    ) -> WIN32_ERROR;

    pub(super) struct Subscription {
        registration: HANDLE,
        library: HMODULE,
        edges: Box<Edges>,
    }

    // SAFETY: opaque Win32 handles can be cancelled from any thread except the callback, which only uses synchronized Edges.
    unsafe impl Send for Subscription {}
    unsafe impl Sync for Subscription {}

    impl Subscription {
        pub(super) fn new(edges: Edges) -> Option<Self> {
            let mut name: Vec<u16> = "iphlpapi.dll".encode_utf16().collect();
            name.push(0);
            // SAFETY: system-only load, NUL-terminated UTF-16 filename.
            let library = unsafe {
                LoadLibraryExW(name.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
            };
            if library.is_null() {
                super::super::log_timing(format_args!(
                    "OS connectivity registration unavailable: DLL"
                ));
                return None;
            }
            let mut subscription = Self {
                registration: ptr::null_mut(),
                library,
                edges: Box::new(edges),
            };
            // SAFETY: library remains loaded for the lifetime of the registration.
            let Some(function) = (unsafe {
                GetProcAddress(
                    library,
                    c"NotifyNetworkConnectivityHintChange".as_ptr().cast(),
                )
            }) else {
                super::super::log_timing(format_args!(
                    "OS connectivity registration unavailable: entry point"
                ));
                return None;
            };
            // SAFETY: the optional Win32 entry point has the Register signature.
            let register: Register = unsafe { std::mem::transmute(function) };
            // SAFETY: the boxed context is stable, and Drop cancels the registration before freeing it.
            let status = unsafe {
                register(
                    Some(changed),
                    ptr::from_ref(subscription.edges.as_ref()).cast(),
                    1,
                    &mut subscription.registration,
                )
            };
            super::super::log_timing(format_args!("OS connectivity registration status={status}"));
            (status == 0).then_some(subscription)
        }
    }

    impl Drop for Subscription {
        fn drop(&mut self) {
            // SAFETY: this runs outside the callback, and cancellation drains callbacks.
            unsafe {
                if !self.registration.is_null() {
                    CancelMibChangeNotify2(self.registration);
                }
                FreeLibrary(self.library);
            }
        }
    }

    unsafe extern "system" fn changed(context: *const c_void, hint: NL_NETWORK_CONNECTIVITY_HINT) {
        #[allow(non_upper_case_globals)]
        let (available, level) = match hint.ConnectivityLevel {
            NetworkConnectivityLevelHintNone => (false, "none"),
            NetworkConnectivityLevelHintLocalAccess => (false, "local"),
            NetworkConnectivityLevelHintInternetAccess => (true, "internet"),
            NetworkConnectivityLevelHintConstrainedInternetAccess => (true, "constrained"),
            _ => return,
        };
        // SAFETY: the successful registration keeps this boxed context alive.
        unsafe { &*context.cast::<Edges>() }.note(available, level);
    }
}
