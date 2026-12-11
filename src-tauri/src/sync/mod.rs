pub use kalem_sync_shell::*;

#[cfg(all(test, feature = "sync-test-hooks"))]
pub(crate) mod command_timing_tests;
#[cfg(all(test, feature = "sync-test-hooks"))]
#[path = "history_capture/timing_tests.rs"]
mod history_capture_timing_tests;
