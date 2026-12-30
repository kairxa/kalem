#[cfg(feature = "ai")]
pub use kalem_ai::ai;
pub mod export;
pub mod guide;

pub use kalem_core::{
    Error, IpcError, Result, assets, busy, calendar, codex, conflicts, counts, critic, cuttings,
    diff, error, events, fonts, fs, furigana, git, import, lifecycle, log, model, names, ooxml,
    packs, project, publish_model, quote_card, recent, report, research, revision, safe_io, search,
    series, shown, stats, store, storyboard, style, sync_model, themes, thesaurus, timeline,
    update, warm, watch, window,
};

#[cfg(test)]
pub use kalem_core::{captured_log, volatile_fs, write_generated_ts};

#[cfg(all(test, feature = "sync"))]
pub use kalem_core::{captured_log_for, captured_log_position, timing_hooks};

#[cfg(test)]
mod tests;
