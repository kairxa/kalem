#[cfg(all(feature = "plain", feature = "ai"))]
compile_error!(
    "features `plain` and `ai` are mutually exclusive; pass --no-default-features --features ai for the AI edition"
);

#[cfg(not(any(feature = "plain", feature = "ai")))]
compile_error!("select exactly one edition feature: `plain` (default) or `ai`");

pub mod cli;
pub mod config;
pub mod error;
pub mod finish;
pub mod i18n;
pub mod manifest;
pub mod policy;
pub mod runner;
pub mod staging;
pub mod transport;
#[cfg(target_os = "windows")]
pub mod ui_win;
pub mod verify;

pub use runner::run_main;
