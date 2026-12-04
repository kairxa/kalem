use std::process::ExitCode;

use crate::cli::{CliAction, help_text, parse_args, version_text};
use crate::config::{Channel, EditionConfig};
use crate::error::InstallerError;
use crate::i18n::{Lang, Strings};
use crate::staging::{CancelGate, StageEvent, StagedInstaller, download_and_verify};
#[cfg(target_os = "windows")]
use crate::transport::HttpTransport;
use crate::transport::{ChannelStatus, Transport, probe_channel};

pub fn resolve_explicit_channel(
    transport: &dyn Transport,
    channel: Channel,
    edition: &EditionConfig,
    strings: &Strings,
) -> Result<crate::manifest::ReleaseManifest, InstallerError> {
    match probe_channel(transport, channel, edition) {
        ChannelStatus::Available(manifest) => Ok(manifest),
        ChannelStatus::ComingSoon => Err(InstallerError::ChannelUnavailable {
            channel: channel.cli_name(),
            reason: strings.stable_coming_soon_cli(edition),
        }),
        ChannelStatus::Unavailable(reason) => Err(InstallerError::ChannelUnavailable {
            channel: channel.cli_name(),
            reason,
        }),
    }
}

pub fn stage_explicit_channel<F>(
    transport: &dyn Transport,
    channel: Channel,
    edition: &EditionConfig,
    strings: &Strings,
    cancel: &CancelGate,
    on_event: F,
) -> Result<StagedInstaller, InstallerError>
where
    F: FnMut(StageEvent),
{
    let manifest = resolve_explicit_channel(transport, channel, edition, strings)?;
    download_and_verify(transport, &manifest, edition, cancel, on_event)
}

#[cfg(target_os = "windows")]
fn harden_process_dll_search() -> Result<(), InstallerError> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    // SAFETY: SetDefaultDllDirectories restricts subsequent dynamic DLL loads to System32 only.
    let ok = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if ok == 0 {
        // SAFETY: GetLastError reads the calling thread's error code immediately after failure.
        let err = unsafe { GetLastError() };
        return Err(InstallerError::LaunchFailed(format!(
            "SetDefaultDllDirectories failed with Win32 error {err}"
        )));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn harden_process_dll_search() -> Result<(), InstallerError> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn attach_parent_console() -> bool {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: AttachConsole is safe to call with ATTACH_PARENT_PROCESS and returns 0 when no parent console exists.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

#[cfg(not(target_os = "windows"))]
fn attach_parent_console() -> bool {
    true
}

#[cfg(target_os = "windows")]
fn report_cli_message(has_console: bool, title: &str, body: &str, is_error: bool) {
    if has_console {
        if is_error {
            eprintln!("{body}");
        } else {
            println!("{body}");
        }
    } else {
        crate::ui_win::show_message_box(title, body, is_error);
    }
}

#[cfg(not(target_os = "windows"))]
fn report_cli_message(_has_console: bool, _title: &str, body: &str, is_error: bool) {
    if is_error {
        eprintln!("{body}");
    } else {
        println!("{body}");
    }
}

pub fn run_main() -> ExitCode {
    let edition = EditionConfig::compiled();
    let strings = Strings::for_lang(Lang::detect_system());

    if let Err(e) = harden_process_dll_search() {
        let has_console = attach_parent_console();
        report_cli_message(
            has_console,
            strings.error_title,
            &strings.format_error(&e),
            true,
        );
        return ExitCode::FAILURE;
    }

    let action = match parse_args(std::env::args()) {
        Ok(a) => a,
        Err(e) => {
            let has_console = attach_parent_console();
            report_cli_message(
                has_console,
                strings.error_title,
                &format!("{e}\n\n{}", help_text(&edition)),
                true,
            );
            return ExitCode::from(2);
        }
    };

    match action {
        CliAction::Help => {
            let has_console = attach_parent_console();
            report_cli_message(
                has_console,
                strings.window_title,
                &help_text(&edition),
                false,
            );
            ExitCode::SUCCESS
        }
        CliAction::Version => {
            let has_console = attach_parent_console();
            report_cli_message(
                has_console,
                strings.window_title,
                &version_text(&edition),
                false,
            );
            ExitCode::SUCCESS
        }
        CliAction::InstallChannel(channel) => {
            #[cfg(not(target_os = "windows"))]
            {
                let _ = channel;
                eprintln!("Windows installer execution is only supported on Windows.");
                ExitCode::FAILURE
            }
            #[cfg(target_os = "windows")]
            {
                let has_console = attach_parent_console();
                let transport = HttpTransport;
                let cancel = CancelGate::new();
                let staged = match stage_explicit_channel(
                    &transport,
                    channel,
                    &edition,
                    &strings,
                    &cancel,
                    |event| {
                        if has_console && matches!(event, StageEvent::Verifying) {
                            eprintln!("{}", strings.verifying);
                        }
                    },
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        report_cli_message(
                            has_console,
                            strings.error_title,
                            &strings.format_error(&e),
                            true,
                        );
                        return ExitCode::FAILURE;
                    }
                };
                if has_console {
                    eprintln!("{}", strings.launching);
                }
                match staged.launch_and_wait(&cancel) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        report_cli_message(
                            has_console,
                            strings.error_title,
                            &strings.format_error(&e),
                            true,
                        );
                        ExitCode::FAILURE
                    }
                }
            }
        }
        CliAction::Interactive => run_interactive(edition, strings),
    }
}

#[cfg(target_os = "windows")]
fn run_interactive(edition: EditionConfig, strings: Strings) -> ExitCode {
    crate::ui_win::run_gui(edition, strings)
}

#[cfg(not(target_os = "windows"))]
fn run_interactive(edition: EditionConfig, strings: Strings) -> ExitCode {
    eprintln!(
        "{} interactive GUI is only available on Windows.\n\n{}",
        strings.window_title,
        help_text(&edition)
    );
    ExitCode::FAILURE
}
