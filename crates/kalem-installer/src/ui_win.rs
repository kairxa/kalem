use std::collections::VecDeque;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::ExitCode;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, CreateFontIndirectW, DeleteObject, GetDC, GetDeviceCaps, GetSysColorBrush,
    HFONT, LOGFONTW, LOGPIXELSX, ReleaseDC, SetBkMode, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
    InitCommonControlsEx, PBM_SETMARQUEE, PBM_SETPOS, PBM_SETRANGE32, PBS_MARQUEE, PBS_SMOOTH,
    PROGRESS_CLASSW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BM_GETCHECK, BM_SETCHECK, BS_AUTORADIOBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT,
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, GetWindowLongW, HMENU, IDC_ARROW, IsDialogMessageW, LoadCursorW, LoadIconW,
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW, NONCLIENTMETRICSW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SPI_GETNONCLIENTMETRICS, SPI_GETWORKAREA, SW_HIDE, SW_SHOW,
    SW_SHOWNORMAL, SendMessageW, SetWindowLongPtrW, SetWindowLongW, SetWindowTextW, ShowWindow,
    SystemParametersInfoW, TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC,
    WM_DESTROY, WM_SETFONT, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_GROUP, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::config::{Channel, EditionConfig};
use crate::error::InstallerError;
use crate::finish::{FinishStep, after_finish};
use crate::i18n::Strings;
use crate::staging::{CancelGate, StageEvent, download_and_verify};
use crate::transport::{ChannelProbe, ChannelStatus, HttpTransport, probe_all_channels};

const WM_APP_EVENT: u32 = WM_APP + 1;
const ID_RADIO_STABLE: isize = 101;
const ID_RADIO_EARLY: isize = 102;
const ID_STATUS: isize = 103;
const ID_PROGRESS: isize = 104;
const ID_INSTALL: isize = 105;
const ID_CANCEL: isize = 106;
const ID_RETRY: isize = 107;
const PROGRESS_MAX: isize = 1000;
const GWL_STYLE_INDEX: i32 = -16;

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn show_message_box(title: &str, body: &str, is_error: bool) {
    let title_w = wide_null(title);
    let body_w = wide_null(body);
    let flags = MB_OK
        | if is_error {
            MB_ICONERROR
        } else {
            MB_ICONINFORMATION
        };
    // SAFETY: `body_w` and `title_w` are NUL-terminated UTF-16 buffers valid for MessageBoxW.
    unsafe {
        MessageBoxW(null_mut(), body_w.as_ptr(), title_w.as_ptr(), flags);
    }
}

fn show_owned_error(hwnd: HWND, title: &str, body: &str) {
    let title_w = wide_null(title);
    let body_w = wide_null(body);
    // SAFETY: `hwnd` is a valid parent window handle and `body_w`/`title_w` are NUL-terminated UTF-16 buffers.
    unsafe {
        MessageBoxW(
            hwnd,
            body_w.as_ptr(),
            title_w.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

enum WindowAction {
    None,
    Destroy,
    ShowError { title: String, body: String },
}

enum UiEvent {
    ProbeDone {
        generation: u64,
        probe: Box<ChannelProbe>,
    },
    Progress {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Verifying,
    Launching,
    Finished(Result<(), InstallerError>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Probing,
    Ready,
    Busy,
}

struct Controls {
    radio_stable: HWND,
    radio_early: HWND,
    status: HWND,
    progress: HWND,
    retry_btn: HWND,
    install_btn: HWND,
    cancel_btn: HWND,
    font_regular: HFONT,
    font_bold: HFONT,
}

struct AppState {
    edition: EditionConfig,
    strings: Strings,
    controls: Controls,
    phase: Phase,
    probe: Option<ChannelProbe>,
    probe_generation: u64,
    cancel_gate: Arc<CancelGate>,
    events: Arc<Mutex<VecDeque<UiEvent>>>,
    close_on_finish: bool,
    exit_ok: bool,
    hwnd: HWND,
}

impl AppState {
    fn set_text(hwnd: HWND, text: &str) {
        let wide = wide_null(text);
        // SAFETY: `hwnd` is a live child window handle and `wide` is a NUL-terminated UTF-16 string.
        unsafe {
            SetWindowTextW(hwnd, wide.as_ptr());
        }
    }

    fn set_enabled(hwnd: HWND, enabled: bool) {
        // SAFETY: `hwnd` is a live child window handle.
        unsafe {
            EnableWindow(hwnd, i32::from(enabled));
        }
    }

    fn set_visible(hwnd: HWND, visible: bool) {
        // SAFETY: `hwnd` is a live child window handle.
        unsafe {
            ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }

    fn set_checked(hwnd: HWND, checked: bool) {
        let state = if checked { BST_CHECKED } else { BST_UNCHECKED };
        // SAFETY: `hwnd` is a radio button control handle.
        unsafe {
            SendMessageW(hwnd, BM_SETCHECK, state as WPARAM, 0);
        }
    }

    fn is_checked(hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is a radio button control handle.
        unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED }
    }

    fn selected_channel(&self) -> Option<Channel> {
        if Self::is_checked(self.controls.radio_stable) {
            Some(Channel::Stable)
        } else if Self::is_checked(self.controls.radio_early) {
            Some(Channel::EarlyAccess)
        } else {
            None
        }
    }

    fn sync_install_button(&self) {
        let selected = self.selected_channel();
        let can_install = self.phase == Phase::Ready
            && selected.is_some_and(|ch| {
                self.probe
                    .as_ref()
                    .and_then(|p| p.manifest_for(ch))
                    .is_some()
            });
        Self::set_text(
            self.controls.install_btn,
            self.strings.install_label_for(selected),
        );
        Self::set_enabled(self.controls.install_btn, can_install);
    }

    fn set_marquee(&self, active: bool) {
        // SAFETY: `self.controls.progress` is a live msctls_progress32 control handle.
        unsafe {
            let style = GetWindowLongW(self.controls.progress, GWL_STYLE_INDEX) as u32;
            let next_style = if active {
                style | PBS_MARQUEE
            } else {
                style & !PBS_MARQUEE
            };
            SetWindowLongW(self.controls.progress, GWL_STYLE_INDEX, next_style as i32);
            SendMessageW(
                self.controls.progress,
                PBM_SETMARQUEE,
                usize::from(active),
                30,
            );
            if !active {
                SendMessageW(self.controls.progress, PBM_SETPOS, 0, 0);
            }
        }
    }

    fn set_progress(&self, downloaded: u64, total: Option<u64>) {
        match total {
            Some(t) if t > 0 => {
                self.set_marquee(false);
                let pos = ((downloaded.saturating_mul(PROGRESS_MAX as u64)) / t)
                    .min(PROGRESS_MAX as u64) as WPARAM;
                // SAFETY: `self.controls.progress` is a live msctls_progress32 control handle.
                unsafe {
                    SendMessageW(self.controls.progress, PBM_SETPOS, pos, 0);
                }
            }
            _ => self.set_marquee(true),
        }
    }

    fn post_event(events: &Arc<Mutex<VecDeque<UiEvent>>>, hwnd_addr: usize, event: UiEvent) {
        if let Ok(mut queue) = events.lock() {
            queue.push_back(event);
        }
        // SAFETY: `PostMessageW` safely ignores an already-destroyed HWND and posts a wakeup to the UI thread.
        unsafe {
            PostMessageW(hwnd_addr as HWND, WM_APP_EVENT, 0, 0);
        }
    }

    fn start_probe(&mut self) {
        self.phase = Phase::Probing;
        self.probe = None;
        self.probe_generation = self.probe_generation.wrapping_add(1);
        let generation = self.probe_generation;

        Self::set_enabled(self.controls.radio_stable, false);
        Self::set_enabled(self.controls.radio_early, false);
        Self::set_checked(self.controls.radio_stable, false);
        Self::set_checked(self.controls.radio_early, false);
        Self::set_enabled(self.controls.install_btn, false);
        Self::set_text(self.controls.install_btn, self.strings.install_btn);
        Self::set_visible(self.controls.retry_btn, false);
        Self::set_enabled(self.controls.retry_btn, false);
        Self::set_text(self.controls.cancel_btn, self.strings.cancel_btn);
        Self::set_enabled(self.controls.cancel_btn, true);
        Self::set_text(self.controls.status, self.strings.checking);
        self.set_marquee(true);

        let events = Arc::clone(&self.events);
        let edition = self.edition;
        let hwnd_addr = self.hwnd as usize;
        std::thread::spawn(move || {
            let transport = HttpTransport;
            let probe = probe_all_channels(&transport, &edition);
            Self::post_event(
                &events,
                hwnd_addr,
                UiEvent::ProbeDone {
                    generation,
                    probe: Box::new(probe),
                },
            );
        });
    }

    fn apply_probe(&mut self, probe: ChannelProbe) {
        self.phase = Phase::Ready;
        self.set_marquee(false);

        let stable_label = match &probe.stable {
            ChannelStatus::Available(m) => self
                .strings
                .channel_available_label(Channel::Stable, &m.version),
            ChannelStatus::ComingSoon => self.strings.stable_coming_soon.to_string(),
            ChannelStatus::Unavailable(_) => self.strings.stable_unavailable.to_string(),
        };
        let early_label = match &probe.early_access {
            ChannelStatus::Available(m) => self
                .strings
                .channel_available_label(Channel::EarlyAccess, &m.version),
            ChannelStatus::ComingSoon | ChannelStatus::Unavailable(_) => {
                self.strings.early_access_unavailable.to_string()
            }
        };

        Self::set_text(self.controls.radio_stable, &stable_label);
        Self::set_text(self.controls.radio_early, &early_label);

        let stable_ok = matches!(probe.stable, ChannelStatus::Available(_));
        let early_ok = matches!(probe.early_access, ChannelStatus::Available(_));
        Self::set_enabled(self.controls.radio_stable, stable_ok);
        Self::set_enabled(self.controls.radio_early, early_ok);

        let default_ch = probe.default_selection();
        Self::set_checked(
            self.controls.radio_stable,
            default_ch == Some(Channel::Stable),
        );
        Self::set_checked(
            self.controls.radio_early,
            default_ch == Some(Channel::EarlyAccess),
        );

        let show_retry = probe.stable_errored() || !probe.has_any_available();
        Self::set_visible(self.controls.retry_btn, show_retry);
        Self::set_enabled(self.controls.retry_btn, show_retry);

        if !probe.has_any_available() {
            Self::set_text(self.controls.cancel_btn, self.strings.close_btn);
            Self::set_text(self.controls.status, self.strings.no_channels);
        } else if probe.stable_errored() {
            Self::set_text(self.controls.cancel_btn, self.strings.cancel_btn);
            Self::set_text(self.controls.status, self.strings.stable_error_hint);
        } else {
            Self::set_text(self.controls.cancel_btn, self.strings.cancel_btn);
            Self::set_text(self.controls.status, self.strings.choose_channel);
        }
        Self::set_enabled(self.controls.cancel_btn, true);

        self.probe = Some(probe);
        self.sync_install_button();
    }

    fn start_install(&mut self) {
        if self.phase != Phase::Ready {
            return;
        }
        let Some(selected) = self.selected_channel() else {
            return;
        };
        let Some(manifest) = self
            .probe
            .as_ref()
            .and_then(|p| p.manifest_for(selected))
            .cloned()
        else {
            return;
        };

        self.phase = Phase::Busy;
        self.close_on_finish = false;
        self.cancel_gate = Arc::new(CancelGate::new());
        Self::set_enabled(self.controls.radio_stable, false);
        Self::set_enabled(self.controls.radio_early, false);
        Self::set_enabled(self.controls.install_btn, false);
        Self::set_enabled(self.controls.retry_btn, false);
        Self::set_enabled(self.controls.cancel_btn, true);
        Self::set_text(self.controls.cancel_btn, self.strings.cancel_btn);
        Self::set_text(
            self.controls.status,
            &self.strings.downloading_status(&manifest.version, 0, None),
        );
        self.set_marquee(true);

        let events = Arc::clone(&self.events);
        let cancel = Arc::clone(&self.cancel_gate);
        let edition = self.edition;
        let hwnd_addr = self.hwnd as usize;

        std::thread::spawn(move || {
            let transport = HttpTransport;
            let version = manifest.version.clone();
            let mut last_emit = Instant::now() - Duration::from_secs(1);

            let result =
                download_and_verify(
                    &transport,
                    &manifest,
                    &edition,
                    &cancel,
                    |event| match event {
                        StageEvent::Downloading { downloaded, total } => {
                            let now = Instant::now();
                            if now.duration_since(last_emit) >= Duration::from_millis(80)
                                || total.is_some_and(|t| downloaded >= t)
                            {
                                last_emit = now;
                                Self::post_event(
                                    &events,
                                    hwnd_addr,
                                    UiEvent::Progress {
                                        version: version.clone(),
                                        downloaded,
                                        total,
                                    },
                                );
                            }
                        }
                        StageEvent::Verifying => {
                            Self::post_event(&events, hwnd_addr, UiEvent::Verifying);
                        }
                    },
                );

            let final_res = match result {
                Ok(staged) => staged.launch_and_wait_with(&cancel, || {
                    Self::post_event(&events, hwnd_addr, UiEvent::Launching);
                }),
                Err(e) => Err(e),
            };
            Self::post_event(&events, hwnd_addr, UiEvent::Finished(final_res));
        });
    }

    fn handle_cancel_or_close(&mut self) -> WindowAction {
        if self.phase == Phase::Busy {
            if self.cancel_gate.request_cancel() {
                self.close_on_finish = true;
                Self::set_enabled(self.controls.cancel_btn, false);
                Self::set_text(self.controls.status, self.strings.cancelling);
            }
            WindowAction::None
        } else {
            WindowAction::Destroy
        }
    }

    fn handle_command(&mut self, control_id: isize) -> WindowAction {
        if control_id == ID_INSTALL {
            self.start_install();
            WindowAction::None
        } else if control_id == ID_CANCEL {
            self.handle_cancel_or_close()
        } else if control_id == ID_RETRY {
            if self.phase == Phase::Ready {
                self.start_probe();
            }
            WindowAction::None
        } else if control_id == ID_RADIO_STABLE || control_id == ID_RADIO_EARLY {
            self.sync_install_button();
            WindowAction::None
        } else {
            WindowAction::None
        }
    }

    fn drain_events(&mut self) -> WindowAction {
        let pending: Vec<UiEvent> = match self.events.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => return WindowAction::None,
        };
        let mut action = WindowAction::None;
        for event in pending {
            match event {
                UiEvent::ProbeDone { generation, probe } => {
                    if generation == self.probe_generation && self.phase == Phase::Probing {
                        self.apply_probe(*probe);
                    }
                }
                UiEvent::Progress {
                    version,
                    downloaded,
                    total,
                } => {
                    if self.phase == Phase::Busy && !self.cancel_gate.is_cancelled() {
                        Self::set_text(
                            self.controls.status,
                            &self.strings.downloading_status(&version, downloaded, total),
                        );
                        self.set_progress(downloaded, total);
                    }
                }
                UiEvent::Verifying => {
                    if self.phase == Phase::Busy && !self.cancel_gate.is_cancelled() {
                        Self::set_text(self.controls.status, self.strings.verifying);
                        self.set_marquee(true);
                    }
                }
                UiEvent::Launching => {
                    Self::set_enabled(self.controls.cancel_btn, false);
                    Self::set_text(self.controls.status, self.strings.launching);
                    self.set_marquee(true);
                }
                UiEvent::Finished(result) => match after_finish(&result, self.close_on_finish) {
                    FinishStep::Close => {
                        self.exit_ok = result.is_ok();
                        self.set_marquee(false);
                        return WindowAction::Destroy;
                    }
                    FinishStep::ShowCancelled => {
                        self.set_marquee(false);
                        if let Some(probe) = self.probe.clone() {
                            self.apply_probe(probe);
                            Self::set_text(self.controls.status, self.strings.cancelled);
                        }
                    }
                    FinishStep::ShowError => {
                        let Err(err) = result else {
                            continue;
                        };
                        self.set_marquee(false);
                        let msg = self.strings.format_error(&err);
                        if let Some(probe) = self.probe.clone() {
                            self.apply_probe(probe);
                        } else {
                            self.phase = Phase::Ready;
                            Self::set_enabled(self.controls.cancel_btn, true);
                        }
                        Self::set_text(self.controls.status, &msg);
                        action = WindowAction::ShowError {
                            title: self.strings.error_title.to_string(),
                            body: msg,
                        };
                    }
                },
            }
        }
        action
    }
}

fn create_ui_fonts(dpi: i32) -> (HFONT, HFONT) {
    // SAFETY: NONCLIENTMETRICSW is a plain Win32 struct zero-initialized before querying system message font.
    let mut ncm: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
    ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    // SAFETY: `ncm` has valid cbSize and pointer for SPI_GETNONCLIENTMETRICS.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            ncm.cbSize,
            (&mut ncm as *mut NONCLIENTMETRICSW).cast(),
            0,
        )
    };
    let mut regular_lf: LOGFONTW = if ok != 0 {
        ncm.lfMessageFont
    } else {
        // SAFETY: LOGFONTW is a plain Win32 struct zero-initialized as fallback.
        let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
        lf.lfHeight = -(9 * dpi / 72);
        lf
    };
    regular_lf.lfHeight = -(9 * dpi / 72);
    // SAFETY: `regular_lf` is an initialized LOGFONTW structure.
    let regular = unsafe { CreateFontIndirectW(&regular_lf) };

    let mut bold_lf = regular_lf;
    bold_lf.lfHeight = -(11 * dpi / 72);
    bold_lf.lfWeight = 600;
    // SAFETY: `bold_lf` is an initialized LOGFONTW structure.
    let bold = unsafe { CreateFontIndirectW(&bold_lf) };

    (regular, bold)
}

fn scale(px: i32, dpi: i32) -> i32 {
    (px * dpi + 48) / 96
}

#[derive(Clone, Copy)]
struct ChildHost {
    hinstance: HINSTANCE,
    parent: HWND,
}

fn make_child(
    host: ChildHost,
    class: &str,
    text: &str,
    style: u32,
    rect: (i32, i32, i32, i32),
    id: isize,
    font: HFONT,
) -> HWND {
    let class_w = wide_null(class);
    let text_w = wide_null(text);
    // SAFETY: All window class/text strings are NUL-terminated UTF-16 and `host` handles are valid.
    let child = unsafe {
        CreateWindowExW(
            0,
            class_w.as_ptr(),
            text_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            rect.0,
            rect.1,
            rect.2,
            rect.3,
            host.parent,
            id as HMENU,
            host.hinstance,
            null(),
        )
    };
    if !child.is_null() && !font.is_null() {
        // SAFETY: `child` and `font` are valid Win32 handles.
        unsafe {
            SendMessageW(child, WM_SETFONT, font as WPARAM, 1);
        }
    }
    child
}

fn build_controls(hinstance: HINSTANCE, hwnd: HWND, strings: &Strings, dpi: i32) -> Controls {
    let (font_regular, font_bold) = create_ui_fonts(dpi);
    let s = |v| scale(v, dpi);
    let host = ChildHost {
        hinstance,
        parent: hwnd,
    };

    make_child(
        host,
        "STATIC",
        strings.heading,
        0,
        (s(20), s(16), s(420), s(24)),
        0,
        font_bold,
    );
    make_child(
        host,
        "STATIC",
        strings.subtitle,
        0,
        (s(20), s(44), s(420), s(20)),
        0,
        font_regular,
    );
    let radio_stable = make_child(
        host,
        "BUTTON",
        strings.stable_coming_soon,
        (BS_AUTORADIOBUTTON as u32) | WS_GROUP | WS_TABSTOP,
        (s(28), s(76), s(404), s(24)),
        ID_RADIO_STABLE,
        font_regular,
    );
    let radio_early = make_child(
        host,
        "BUTTON",
        strings.early_access_unavailable,
        (BS_AUTORADIOBUTTON as u32) | WS_TABSTOP,
        (s(28), s(104), s(404), s(24)),
        ID_RADIO_EARLY,
        font_regular,
    );
    let status = make_child(
        host,
        "STATIC",
        strings.checking,
        0,
        (s(20), s(142), s(420), s(20)),
        ID_STATUS,
        font_regular,
    );

    // SAFETY: PROGRESS_CLASSW is a valid static NUL-terminated UTF-16 class name.
    let progress = unsafe {
        CreateWindowExW(
            0,
            PROGRESS_CLASSW,
            null(),
            WS_CHILD | WS_VISIBLE | PBS_SMOOTH | PBS_MARQUEE,
            s(20),
            s(168),
            s(420),
            s(16),
            hwnd,
            ID_PROGRESS as HMENU,
            hinstance,
            null(),
        )
    };
    if !progress.is_null() {
        // SAFETY: `progress` is a live msctls_progress32 control handle.
        unsafe {
            SendMessageW(progress, PBM_SETRANGE32, 0, PROGRESS_MAX);
            SendMessageW(progress, PBM_SETMARQUEE, 1, 30);
        }
    }

    let retry_btn = make_child(
        host,
        "BUTTON",
        strings.retry_btn,
        (BS_PUSHBUTTON as u32) | WS_TABSTOP,
        (s(20), s(202), s(88), s(28)),
        ID_RETRY,
        font_regular,
    );
    let install_btn = make_child(
        host,
        "BUTTON",
        strings.install_btn,
        (BS_PUSHBUTTON as u32) | WS_TABSTOP,
        (s(196), s(202), s(152), s(28)),
        ID_INSTALL,
        font_regular,
    );
    let cancel_btn = make_child(
        host,
        "BUTTON",
        strings.cancel_btn,
        (BS_PUSHBUTTON as u32) | WS_TABSTOP,
        (s(356), s(202), s(84), s(28)),
        ID_CANCEL,
        font_regular,
    );

    AppState::set_enabled(radio_stable, false);
    AppState::set_enabled(radio_early, false);
    AppState::set_enabled(install_btn, false);
    AppState::set_enabled(retry_btn, false);
    AppState::set_visible(retry_btn, false);

    Controls {
        radio_stable,
        radio_early,
        status,
        progress,
        retry_btn,
        install_btn,
        cancel_btn,
        font_regular,
        font_bold,
    }
}

fn execute_window_action(hwnd: HWND, action: WindowAction) {
    match action {
        WindowAction::None => {}
        WindowAction::Destroy => {
            // SAFETY: `hwnd` is the active top-level window handle and no Rust borrow of AppState is live.
            unsafe {
                DestroyWindow(hwnd);
            }
        }
        WindowAction::ShowError { title, body } => {
            show_owned_error(hwnd, &title, &body);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: GWLP_USERDATA stores the raw pointer to our heap-allocated AppState while the window is alive.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut AppState;

    match msg {
        WM_CTLCOLORSTATIC => {
            // SAFETY: `wparam` is the HDC provided by Windows for WM_CTLCOLORSTATIC.
            unsafe {
                SetBkMode(wparam as _, TRANSPARENT as i32);
                GetSysColorBrush(COLOR_BTNFACE) as LRESULT
            }
        }
        WM_APP_EVENT if !ptr.is_null() => {
            let action = {
                // SAFETY: `ptr` is exclusively accessed on the Win32 UI thread; borrow ends before any modal/destroy call.
                let state = unsafe { &mut *ptr };
                state.drain_events()
            };
            execute_window_action(hwnd, action);
            0
        }
        WM_COMMAND if !ptr.is_null() => {
            let control_id = (wparam & 0xffff) as isize;
            let action = {
                // SAFETY: `ptr` is exclusively accessed on the Win32 UI thread; borrow ends before any modal/destroy call.
                let state = unsafe { &mut *ptr };
                state.handle_command(control_id)
            };
            execute_window_action(hwnd, action);
            0
        }
        WM_CLOSE if !ptr.is_null() => {
            let action = {
                // SAFETY: `ptr` is exclusively accessed on the Win32 UI thread; borrow ends before DestroyWindow.
                let state = unsafe { &mut *ptr };
                state.handle_cancel_or_close()
            };
            execute_window_action(hwnd, action);
            0
        }
        WM_DESTROY => {
            // SAFETY: `PostQuitMessage` terminates the message loop cleanly.
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        // SAFETY: Standard Win32 default message processing.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn run_gui(edition: EditionConfig, strings: Strings) -> ExitCode {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES,
    };
    // SAFETY: `icc` has valid dwSize and flags for InitCommonControlsEx.
    unsafe {
        InitCommonControlsEx(&icc);
    }

    // SAFETY: `GetModuleHandleW(null())` returns the current executable's HINSTANCE.
    let hinstance = unsafe { GetModuleHandleW(null()) };
    let class_name = wide_null("KalemStubInstallerWindow");
    let title_w = wide_null(strings.window_title);

    // SAFETY: Loading standard arrow cursor and resource icon ID 1 from this module.
    let (hcursor, hicon) = unsafe {
        (
            LoadCursorW(null_mut(), IDC_ARROW),
            LoadIconW(hinstance, std::ptr::without_provenance::<u16>(1)),
        )
    };

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(window_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: hicon,
        hCursor: hcursor,
        hbrBackground: (COLOR_BTNFACE + 1) as _,
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: hicon,
    };
    // SAFETY: `wc` is fully initialized with valid pointers for RegisterClassExW.
    unsafe {
        RegisterClassExW(&wc);
    }

    let dpi = {
        // SAFETY: Acquiring and releasing the screen DC to read primary DPI.
        unsafe {
            let hdc = GetDC(null_mut());
            if hdc.is_null() {
                96
            } else {
                let val = GetDeviceCaps(hdc, LOGPIXELSX as i32);
                ReleaseDC(null_mut(), hdc);
                if val > 0 { val } else { 96 }
            }
        }
    };

    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scale(460, dpi),
        bottom: scale(248, dpi),
    };
    // SAFETY: `rect` is a valid stack RECT for AdjustWindowRectEx.
    unsafe {
        AdjustWindowRectEx(&mut rect, style, 0, 0);
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;

    // SAFETY: `work` is a plain Win32 RECT zero-initialized before SPI_GETWORKAREA.
    let mut work: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: `work` points to valid RECT storage for SPI_GETWORKAREA.
    let has_work = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) != 0
    };
    let (x, y) = if has_work {
        (
            work.left + ((work.right - work.left - width) / 2),
            work.top + ((work.bottom - work.top - height) / 2),
        )
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT)
    };

    // SAFETY: `class_name` and `title_w` are valid NUL-terminated UTF-16 strings.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title_w.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        return ExitCode::FAILURE;
    }

    let controls = build_controls(hinstance, hwnd, &strings, dpi);
    let events = Arc::new(Mutex::new(VecDeque::new()));
    let mut state = Box::new(AppState {
        edition,
        strings,
        controls,
        phase: Phase::Probing,
        probe: None,
        probe_generation: 0,
        cancel_gate: Arc::new(CancelGate::new()),
        events,
        close_on_finish: false,
        exit_ok: false,
        hwnd,
    });

    state.start_probe();

    let state_ptr: *mut AppState = &mut *state;
    // SAFETY: `state` stays pinned on the heap for the entire lifetime of `hwnd` and message loop.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        ShowWindow(hwnd, SW_SHOWNORMAL);
    }

    // SAFETY: `msg` is a plain Win32 struct zero-initialized for the message loop.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: Standard Win32 message loop running on the owning UI thread.
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !state.controls.font_regular.is_null() {
            DeleteObject(state.controls.font_regular);
        }
        if !state.controls.font_bold.is_null() {
            DeleteObject(state.controls.font_bold);
        }
    }

    if state.exit_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
