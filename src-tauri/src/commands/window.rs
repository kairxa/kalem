use tauri::WebviewWindow;
use tauri::window::Color;

use crate::core::IpcError;
use crate::core::model::{VibrancyApplied, VibrancyEffect, VibrancyResult};
use crate::core::window::{Material, Os, Plan, run, vibrancy_plan};

pub const OPAQUE_BG: Color = Color(15, 12, 10, 255);
const CLEAR_BG: Color = Color(0, 0, 0, 0);

#[tauri::command]
pub async fn window_vibrancy_set(
    window: WebviewWindow,
    effect: VibrancyEffect,
    dark: bool,
) -> Result<VibrancyResult, IpcError> {
    let plan = vibrancy_plan(current_os(), effect, transparency_on());
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let win = window.clone();
        window
            .run_on_main_thread(move || {
                let _ = tx.send(run(&Win(&win), plan, dark));
            })
            .map_err(|e| IpcError {
                kind: crate::core::error::ErrorKind::Io,
                message: format!("vibrancy dispatch failed: {e}"),
            })?;
        tauri::async_runtime::spawn_blocking(move || rx.recv())
            .await
            .map_err(|e| IpcError {
                kind: crate::core::error::ErrorKind::Io,
                message: format!("vibrancy task failed: {e}"),
            })?
            .map_err(|_| IpcError {
                kind: crate::core::error::ErrorKind::Io,
                message: "vibrancy main-thread reply dropped".into(),
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(run(&Win(&window), plan, dark))
    }
}

#[tauri::command]
pub fn pointer_show() -> Result<(), IpcError> {
    nudge_pointer();
    Ok(())
}

#[cfg(windows)]
fn nudge_pointer() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
    };
    let step = |dx: i32| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy: 0,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [step(1), step(-1)];
    // SAFETY: two fully initialised INPUTs, their count and size passed; SendInput only reads them.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        crate::core::log(&format!(
            "pointer_show: SendInput sent {sent} of {} ({})",
            inputs.len(),
            std::io::Error::last_os_error()
        ));
    }
    sent as usize == inputs.len()
}

#[cfg(not(windows))]
fn nudge_pointer() -> bool {
    false
}

struct Win<'a>(&'a WebviewWindow);

impl Material for Win<'_> {
    fn clear_effects(&self) {
        let window = self.0;
        #[cfg(windows)]
        {
            let _ = window_vibrancy::clear_mica(window);
            let _ = window_vibrancy::clear_acrylic(window);
        }
        #[cfg(target_os = "macos")]
        {
            let _ = window_vibrancy::clear_vibrancy(window);
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = window;
    }

    fn apply(&self, plan: &Plan, dark: bool) -> Result<VibrancyApplied, String> {
        let window = self.0;
        let applied = match plan {
            Plan::ApplyMica => {
                window_vibrancy::apply_mica(window, Some(dark)).map(|_| VibrancyApplied::Mica)
            }
            Plan::ApplyAcrylic => {
                let tint = if dark {
                    (15, 12, 10, 120)
                } else {
                    (244, 240, 232, 120)
                };
                window_vibrancy::apply_acrylic(window, Some(tint)).map(|_| VibrancyApplied::Acrylic)
            }
            Plan::ApplyVibrancy => apply_vibrancy(window),
            Plan::Clear | Plan::Refuse(_) => return Err("not an effect".into()),
        };
        applied.map_err(|e| e.to_string())
    }

    fn set_background(&self, opaque: bool) -> Result<(), String> {
        let color = if opaque { OPAQUE_BG } else { CLEAR_BG };
        self.0
            .set_background_color(Some(color))
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "macos")]
fn apply_vibrancy(window: &WebviewWindow) -> Result<VibrancyApplied, window_vibrancy::Error> {
    window_vibrancy::apply_vibrancy(
        window,
        window_vibrancy::NSVisualEffectMaterial::Sidebar,
        None,
        None,
    )
    .map(|_| VibrancyApplied::Vibrancy)
}

#[cfg(not(target_os = "macos"))]
fn apply_vibrancy(_window: &WebviewWindow) -> Result<VibrancyApplied, window_vibrancy::Error> {
    Err(window_vibrancy::Error::UnsupportedPlatform(
        "vibrancy is only supported on macOS",
    ))
}

fn current_os() -> Os {
    #[cfg(windows)]
    return Os::Windows {
        build: windows_version::OsVersion::current().build,
    };
    #[cfg(target_os = "macos")]
    return Os::Macos;
    #[cfg(not(any(windows, target_os = "macos")))]
    Os::Other
}

fn transparency_on() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
        };
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("EnableTransparency");
        let mut value: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: both strings are NUL-terminated and live across the call; `value` holds the `size` bytes a REG_DWORD needs.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        rc != 0 || value != 0
    }
    #[cfg(not(windows))]
    true
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn pointer_show_is_a_no_op_off_windows() {
        assert_eq!(pointer_show(), Ok(()));
        assert!(!nudge_pointer());
    }
}
