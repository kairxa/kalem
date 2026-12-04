#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

#[cfg(feature = "ai")]
compile_error!(
    "kalem-installer must be built without the ai feature; build kalem-ai-installer instead"
);

fn main() -> std::process::ExitCode {
    kalem_installer::run_main()
}
