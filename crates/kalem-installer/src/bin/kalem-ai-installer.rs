#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    kalem_installer::run_main()
}
