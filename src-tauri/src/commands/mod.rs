#[cfg(feature = "ai")]
mod ai;
mod assets;
mod backup;
mod binder;
mod boards;
mod codex;
mod collections;
mod compile;
mod conflicts;
mod cuttings;
mod docs;
mod docx_review;
#[cfg(all(test, feature = "sync-test-hooks"))]
pub(crate) use docs::test_editor_handler;
#[cfg(all(test, feature = "sync-test-hooks"))]
pub(crate) use docs::{doc_read, doc_write};
mod family;
mod fonts;
mod guide;
mod history;
mod import;
mod names;
mod packs;
mod plot;
mod project;
pub(crate) mod project_delete;
#[cfg(all(feature = "publish", not(target_os = "android")))]
mod publish;
mod quote_card;
pub(crate) mod report;
mod research;
mod revision;
mod scene_ops;
mod search;
mod series;
mod stats;
mod storyboard;
mod style;
#[cfg(feature = "sync")]
mod sync;
#[cfg(feature = "sync")]
mod sync_history;
mod themes;
mod timeline;
mod update;
pub(crate) mod window;

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::core::project::Project;
use crate::core::{Error, IpcError};

// adr:e4-2b-2-lanes-snapshot
macro_rules! commands {
    (
        core: [$($module:ident :: $name:ident),* $(,)?],
        ai: [$($aimodule:ident :: $ainame:ident),* $(,)?],
        sync: [$($syncmodule:ident :: $syncname:ident),* $(,)?],
        publish: [$($pubmodule:ident :: $pubname:ident),* $(,)?] $(,)?
    ) => {
        #[cfg_attr(not(test), allow(dead_code))]
        pub const COMMANDS: &[&str] = &[$(stringify!($name)),*];

        #[cfg(feature = "ai")]
        #[cfg_attr(not(test), allow(dead_code))]
        pub const AI_COMMANDS: &[&str] = &[$(stringify!($ainame)),*];

        #[cfg_attr(not(test), allow(dead_code))]
        pub const SYNC_COMMANDS: &[&str] = &[$(stringify!($syncname)),*];

        #[cfg_attr(not(test), allow(dead_code))]
        pub const PUBLISH_COMMANDS: &[&str] = &[$(stringify!($pubname)),*];

        fn as_handler<F: Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static>(f: F) -> F {
            f
        }

        pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
            let core_handler = as_handler(tauri::generate_handler![$($module::$name),*]);
            #[cfg(feature = "ai")]
            let ai_handler = as_handler(tauri::generate_handler![$($aimodule::$ainame),*]);
            #[cfg(feature = "sync")]
            let sync_handler = as_handler(tauri::generate_handler![$($syncmodule::$syncname),*]);
            #[cfg(all(feature = "publish", not(target_os = "android")))]
            let publish_handler = as_handler(tauri::generate_handler![$($pubmodule::$pubname),*]);

            move |invoke: tauri::ipc::Invoke| {
                let cmd = invoke.message.command();
                #[cfg(feature = "ai")]
                if AI_COMMANDS.contains(&cmd) {
                    return ai_handler(invoke);
                }
                #[cfg(feature = "sync")]
                if SYNC_COMMANDS.contains(&cmd) {
                    return sync_handler(invoke);
                }
                #[cfg(all(feature = "publish", not(target_os = "android")))]
                if PUBLISH_COMMANDS.contains(&cmd) {
                    return publish_handler(invoke);
                }
                let _ = cmd;
                core_handler(invoke)
            }
        }
    };
}

commands![
  core: [
    project::project_create,
    project::project_open,
    project::project_close,
    project::project_flush,
    project::project_regenerate_id,
    series::series_list,
    series::series_overview,
    series::series_codex,
    series::series_codex_read,
    series::series_timeline,
    series::series_create,
    series::series_rename,
    series::series_delete,
    series::series_link_book,
    series::series_unlink_book,
    series::series_reorder_books,
    series::series_relocate_book,
    series::series_sync_open_book_meta,
    series::series_pull_codex_entry,
    series::series_create_book,
    backup::project_export_backup,
    backup::project_import_backup,
    project::recent_projects,
    project_delete::recent_remove,
    project_delete::project_delete_preflight,
    project_delete::project_delete_local,
    project::app_capabilities,
    project::project_startup,
    project::project_startup_done,
    guide::guide_open,
    binder::binder_tree,
    binder::node_create,
    binder::node_move,
    binder::node_rename,
    binder::node_rename_file,
    binder::node_trash,
    binder::node_restore,
    scene_ops::scene_split,
    scene_ops::scenes_merge_preview,
    scene_ops::scenes_merge,
    scene_ops::scene_undo_last,
    cuttings::cuttings_list,
    cuttings::cutting_read,
    cuttings::cutting_create,
    cuttings::cutting_rename,
    cuttings::cutting_delete,
    cuttings::cutting_restore,
    docs::doc_read,
    docs::doc_write,
    docs::doc_set_meta,
    docs::recovery_save,
    stats::targets_set,
    stats::session_status,
    collections::collections_list,
    collections::collection_save,
    collections::collection_delete,
    collections::collection_eval,
    collections::collection_preview,
    collections::fields_set,
    history::history_status,
    history::history_list,
    history::history_changes,
    history::history_checkpoint,
    history::history_snapshot,
    history::history_compare,
    history::history_restore,
    stats::stats_series,
    search::regex_check,
    search::search,
    search::replace_preview,
    search::replace_apply,
    conflicts::conflicts_list,
    conflicts::conflict_read,
    conflicts::conflict_resolve,
    conflicts::conflicts_open,
    conflicts::conflict_compare,
    conflicts::conflict_acknowledge,
    conflicts::conflict_choose,
    conflicts::conflict_discard,
    fonts::fonts_list,
    codex::codex_list,
    codex::codex_create,
    codex::codex_kind_create,
    codex::codex_kind_set,
    codex::codex_kind_delete,
    codex::codex_set,
    codex::codex_from_name,
    codex::codex_patterns,
    codex::mentions,
    codex::templates_list,
    codex::template_save,
    names::names_info,
    names::names_generate,
    names::names_shortlist,
    names::names_shortlist_set,
    names::names_shortlist_toggle,
    compile::compile_config,
    compile::compile_config_set,
    compile::compile,
    compile::compile_reveal,
    compile::compile_pdf_preview,
    docx_review::docx_review_inspect,
    docx_review::docx_review_apply,
    docx_review::docx_review_discard,
    docx_review::web_copy_render,
    assets::assets_list,
    assets::asset_add,
    assets::asset_import,
    binder::trash_delete,
    binder::trash_empty,
    import::import_project,
    themes::themes_list,
    themes::theme_import,
    themes::theme_remove,
    window::window_vibrancy_set,
    revision::revision_status,
    revision::revision_start,
    revision::revision_end,
    revision::revision_marks,
    revision::revision_compare,
    research::research_list,
    research::research_import,
    research::research_add,
    research::research_note_create,
    research::research_remove,
    research::research_open,
    research::research_reveal,
    research::web_clip,
    research::web_clip_cancel,
    research::web_clip_text,
    window::pointer_show,
    plot::plotlines_set,
    plot::plot_set,
    plot::book_set,
    timeline::timeline_snapshot,
    timeline::timeline_compose,
    timeline::timeline_parse,
    timeline::timeline_format,
    timeline::timeline_presets,
    timeline::timeline_calendar_set,
    timeline::timeline_event_create,
    timeline::timeline_event_update,
    timeline::timeline_event_delete,
    timeline::timeline_event_restore,
    timeline::timeline_scene_set,
    timeline::timeline_codex_set,
    style::style_read,
    style::style_write,
    family::family_suggest,
    family::family_create,
    family::codex_family_link,
    family::codex_family_unlink,
    boards::board_list,
    boards::board_read,
    boards::board_create,
    boards::board_save,
    boards::board_rename,
    boards::board_delete,
    update::update_status,
    update::update_settings_set,
    update::update_check,
    update::update_install,
    update::update_take_restart,
    report::report_details,
    report::report_send,
    packs::packs_status,
    packs::pack_download,
    packs::pack_cancel,
    packs::pack_import,
    packs::pack_remove,
    packs::pack_wasm_bytes,
    packs::pack_grammar_json,
    packs::pack_dict_add,
    packs::pack_dict_remove,
    packs::pack_rule_ignore,
    packs::pack_rule_restore,
    packs::thesaurus_lookup,
    storyboard::project_storyboard_set,
    storyboard::storyboard_prev_chapter_end,
    storyboard::storyboard_roughs_list,
    storyboard::storyboard_attach_rough,
    storyboard::storyboard_linked_folder_get,
    storyboard::storyboard_pick_linked_folder,
    storyboard::storyboard_clear_linked_folder,
    storyboard::storyboard_scan_linked_folder,
    storyboard::storyboard_scan_cancel,
    storyboard::storyboard_apply_refresh,
    storyboard::storyboard_commit_refresh,
    storyboard::storyboard_unused_roughs,
    storyboard::storyboard_prune_unused_roughs,
    storyboard::storyboard_sheet_save,
    storyboard::comic_export_pdf,
    storyboard::storyboard_sketch_read,
    storyboard::storyboard_sketch_create,
    storyboard::storyboard_sketch_save,
    storyboard::storyboard_sketch_keep_recovery,
    storyboard::storyboard_sketch_combine,
    storyboard::storyboard_sketch_resolve_live,
    storyboard::storyboard_sketch_combine_recovery,
    storyboard::storyboard_export_drawing_folder,
    storyboard::storyboard_export_drawing_page,
    storyboard::storyboard_share_drawing_page,
    quote_card::quote_card_save,
    quote_card::quote_card_share,
  ],
  ai: [
    ai::ai_overview,
    ai::ai_settings_set,
    ai::ai_key_set,
    ai::ai_key_clear,
    ai::ai_signin,
    ai::ai_signin_cancel,
    ai::ai_signout,
    ai::ai_models,
    ai::ai_openrouter_hosts,
    ai::ai_test,
    ai::ai_consent,
    ai::ai_consent_grant,
    ai::ai_consent_revoke,
    ai::ai_memory_status,
    ai::ai_memory_estimate,
    ai::ai_memory_build,
    ai::ai_memory_cancel,
    ai::ai_memory_read,
    ai::ai_memory_clear,
    ai::ai_mcp_info,
    ai::ai_task_estimate,
    ai::ai_task_run,
    ai::ai_task_cancel,
    ai::ai_place,
    ai::ai_resolve,
    ai::ai_commit,
    ai::ai_unmark,
    ai::ai_codex_candidates,
    ai::ai_codex_dismiss,
  ],
  sync: [
    sync::sync_status,
    sync::sync_hint,
    sync::sync_focus,
    sync::sync_retry,
    sync::sync_answer,
    sync::sync_root_check,
    sync::sync_root_warning,
    sync::sync_enable,
    sync::sync_disable,
    sync::sync_history_consent,
    sync::sync_restart_history,
    sync::sync_fetch_book,
    sync::sync_account,
    sync::sync_devices,
    sync::sync_device_label,
    sync::sync_device_remove,
    sync::sync_redeem,
    sync::sync_billing,
    sync::sync_signout,
    sync::sync_signup_start,
    sync::sync_challenge_poll,
    sync::sync_signup_finish,
    sync::sync_signin,
    sync::sync_signin_replace,
    sync::sync_recover_begin,
    sync::sync_recover_finish,
    sync::sync_password_change,
    sync::sync_recovery_rotate,
    sync::sync_account_delete,
    sync::sync_kit,
    sync::sync_kit_done,
    sync::sync_kit_save,
    sync::sync_strength,
    sync::sync_keys_retry,
    sync::sync_passphrase,
    sync::sync_challenge_open,
    sync::sync_legal_open,
    sync::sync_portal_open,
    sync::sync_checkout_open,
    sync::sync_notice_open,
    sync::sync_books,
    sync::sync_book_remove,
    sync::sync_notices,
    sync::sync_notice_dismiss,
    sync::sync_sizes,
    sync::sync_most_synced,
    sync::sync_report_context,
    sync_history::sync_history_list,
    sync_history::sync_history_inspect,
    sync_history::sync_history_compare,
    sync_history::sync_history_restore_scene,
  ],
  publish: [
    publish::publish_status,
    publish::publish_account,
    publish::publish_sign_in_sync,
    publish::publish_sign_in_browser,
    publish::publish_sign_out,
    publish::publish_create_site,
    publish::publish_update_metadata,
    publish::publish_plan,
    publish::publish_run,
    publish::publish_rollback,
    publish::publish_unpublish,
    publish::publish_delete_site,
    publish::publish_unlink_site,
    publish::publish_refresh_snapshot,
    publish::publish_studio_handoff,
    publish::publish_open_live_url,
    publish::publish_create_quote_link,
    publish::publish_list_quote_links,
    publish::publish_delete_quote_link,
  ],
];

#[derive(Default)]
pub(super) struct StoryboardRuntime {
    pub(super) open_gen: u64,
    pub(super) scan_seq: u64,
    pub(super) scans:
        std::collections::HashMap<String, (u64, crate::core::storyboard::scan::HeldScan)>,
    pub(super) active_cancels:
        std::collections::HashMap<String, Arc<std::sync::atomic::AtomicBool>>,
}

#[derive(Default)]
pub(super) struct DocxReviewSlot {
    pub(super) inspect_gen: u64,
    pub(super) in_flight: bool,
    pub(super) open_gen: u64,
    pub(super) session: Option<crate::core::project::docx_review::DocxReviewSession>,
}

#[derive(Default)]
pub struct AppState {
    project: Mutex<Option<Project>>,
    pub(super) closes: Arc<Closes>,
    pub(crate) lifecycle: Arc<crate::core::lifecycle::ProjectLifecycle>,
    pub(super) storyboard: Arc<Mutex<StoryboardRuntime>>,
    pub(super) storyboard_store_io: Arc<Mutex<()>>,
    pub(super) open_gen_atomic: Arc<std::sync::atomic::AtomicU64>,
    pub(super) docx_review: Arc<Mutex<DocxReviewSlot>>,
    pub(super) pdf_preview: Arc<compile::PreviewCoordinator>,
    pub(super) series_io: Arc<Mutex<()>>,
    pub(super) series_cache: Arc<Mutex<crate::core::series::scan::ScanCache>>,
    #[cfg(feature = "sync")]
    pub(crate) sync: Arc<crate::sync::worker::Slot>,
    #[cfg(all(test, feature = "sync"))]
    pub(crate) write_timing:
        Mutex<Option<std::sync::mpsc::Sender<crate::core::timing_hooks::waits::Breakdown>>>,
}

pub(super) const PENDING_CLOSE_WAIT: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(crate) struct Closes {
    count: Mutex<usize>,
    idle: Condvar,
}

pub(crate) struct CloseTicket(Arc<Closes>);

impl Closes {
    fn count(&self) -> MutexGuard<'_, usize> {
        self.count.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub(crate) fn begin(self: &Arc<Self>) -> CloseTicket {
        *self.count() += 1;
        CloseTicket(Arc::clone(self))
    }

    pub(super) fn wait_idle(&self, bound: Duration) -> bool {
        let deadline = Instant::now() + bound;
        let mut count = self.count();
        while *count > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            count = self
                .idle
                .wait_timeout(count, left)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        true
    }
}

impl Drop for CloseTicket {
    fn drop(&mut self) {
        let mut count = self.0.count();
        *count = count.saturating_sub(1);
        drop(count);
        self.0.idle.notify_all();
    }
}

impl AppState {
    #[cfg(all(test, feature = "sync-test-hooks"))]
    pub(crate) fn test_with_project(project: Project) -> Self {
        Self {
            project: Mutex::new(Some(project)),
            ..Self::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Project>> {
        #[cfg(all(test, feature = "sync"))]
        let _wait = crate::core::timing_hooks::waits::Wait::AppLock.measure();
        self.project
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn bump_open_gen_and_clear_storyboard(&self, old_project: Option<&Project>) {
        if let Some(old) = old_project {
            old.shared().storyboard_clear_tokens();
        }
        {
            let mut rt = self.storyboard.lock().unwrap_or_else(|p| p.into_inner());
            rt.open_gen = rt.open_gen.wrapping_add(1);
            self.open_gen_atomic
                .store(rt.open_gen, std::sync::atomic::Ordering::SeqCst);
            for flag in rt.active_cancels.values() {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            rt.active_cancels.clear();
            rt.scans.clear();
        }
        {
            let mut rev = self.docx_review.lock().unwrap_or_else(|p| p.into_inner());
            rev.inspect_gen = rev.inspect_gen.wrapping_add(1);
            rev.session = None;
        }
        self.pdf_preview.bump();
        self.series_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }

    pub(super) fn open_gen_now(&self) -> u64 {
        self.open_gen_atomic
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(super) fn capture_open_gen(&self) -> u64 {
        let _guard = self.lock();
        self.storyboard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .open_gen
    }

    pub(super) fn replace_open_guarded(
        &self,
        project: Project,
        expected_gen: Option<u64>,
    ) -> Result<(Option<Project>, Option<CloseTicket>), Project> {
        let mut guard = self.lock();
        if let Some(exp) = expected_gen {
            let cur = self
                .storyboard
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .open_gen;
            if cur != exp {
                return Err(project);
            }
        }
        let ticket = guard.as_ref().map(|_| self.close_begun());
        if let Some(old) = guard.as_ref() {
            old.retire_conflicts();
        }
        let taken = guard.replace(project);
        self.bump_open_gen_and_clear_storyboard(taken.as_ref());
        Ok((taken, ticket))
    }

    pub(super) fn shared_with_gen(
        &self,
    ) -> Result<(Arc<crate::core::project::Shared>, u64), IpcError> {
        let guard = self.lock();
        let shared = guard.as_ref().ok_or(Error::NoProject)?.shared();
        let open_gen = self
            .storyboard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .open_gen;
        Ok((shared, open_gen))
    }

    pub fn close_project(&self) {
        let ticket = self.closes.begin();
        let project = {
            let mut guard = self.lock();
            let taken = guard.take();
            self.bump_open_gen_and_clear_storyboard(taken.as_ref());
            taken
        };
        #[cfg(feature = "sync")]
        self.sync.shutdown();
        if let Some(project) = project
            && let Err(e) = project.close()
        {
            crate::core::log(&format!("project not closed cleanly: {e}"));
        }
        drop(ticket);
        if !self.closes.wait_idle(PENDING_CLOSE_WAIT) {
            crate::core::log("a project close still runs; exiting without it");
        }
    }

    fn close_begun(&self) -> CloseTicket {
        self.closes.begin()
    }

    pub fn root(&self) -> Option<std::path::PathBuf> {
        self.lock().as_ref().map(Project::root)
    }

    fn shared(&self) -> Result<std::sync::Arc<crate::core::project::Shared>, IpcError> {
        Ok(self.lock().as_ref().ok_or(Error::NoProject)?.shared())
    }

    fn with_project<T>(
        &self,
        f: impl FnOnce(&mut Project) -> crate::core::Result<T>,
    ) -> Result<T, IpcError> {
        let mut guard = self.lock();
        let project = guard.as_mut().ok_or(Error::NoProject)?;
        Ok(f(project)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_names_are_unique() {
        let mut names = COMMANDS.to_vec();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), COMMANDS.len());
    }

    #[test]
    fn export_commands_ts() {
        let mut ts = String::from(
            "// Generated by `cargo test` from src-tauri/src/commands/mod.rs. Do not edit.\n\n",
        );
        ts.push_str("export const COMMANDS = [\n");
        for name in COMMANDS {
            ts.push_str(&format!("  \"{name}\",\n"));
        }
        ts.push_str("] as const;\n\nexport type CommandName = (typeof COMMANDS)[number];\n");
        crate::core::write_generated_ts("commands.ts", &ts);
    }

    #[cfg(feature = "ai")]
    #[test]
    fn export_ai_commands_ts() {
        let mut all: Vec<&str> = COMMANDS.to_vec();
        all.extend(AI_COMMANDS);
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "AI command names clash with the others");
        assert!(AI_COMMANDS.iter().all(|c| c.starts_with("ai_")));
        let mut ts = String::from(
            "// Generated by `cargo test --features ai` from src-tauri/src/commands/mod.rs. Do not edit.\n\n",
        );
        ts.push_str("export const AI_COMMANDS = [\n");
        for name in AI_COMMANDS {
            ts.push_str(&format!("  \"{name}\",\n"));
        }
        ts.push_str("] as const;\n\nexport type AiCommandName = (typeof AI_COMMANDS)[number];\n");
        crate::core::write_generated_ts("ai-commands.ts", &ts);
    }

    #[test]
    fn export_sync_commands_ts() {
        #[allow(unused_mut)]
        let mut others: Vec<&str> = COMMANDS.to_vec();
        #[cfg(feature = "ai")]
        others.extend(AI_COMMANDS);
        assert!(!SYNC_COMMANDS.is_empty());
        assert!(SYNC_COMMANDS.iter().all(|c| c.starts_with("sync_")));
        assert!(
            others.iter().all(|c| !c.starts_with("sync_")),
            "a base or AI command is named sync_"
        );
        let mut all = others;
        all.extend(SYNC_COMMANDS);
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "sync command names clash with the others");
        let mut ts = String::from(
            "// Generated by `cargo test` from src-tauri/src/commands/mod.rs. Do not edit.\n\n",
        );
        ts.push_str("export const SYNC_COMMANDS = [\n");
        for name in SYNC_COMMANDS {
            ts.push_str(&format!("  \"{name}\",\n"));
        }
        ts.push_str(
            "] as const;\n\nexport type SyncCommandName = (typeof SYNC_COMMANDS)[number];\n",
        );
        crate::core::write_generated_ts("sync-commands.ts", &ts);
    }

    #[test]
    fn export_publish_commands_ts() {
        #[allow(unused_mut)]
        let mut others: Vec<&str> = COMMANDS.to_vec();
        #[cfg(feature = "ai")]
        others.extend(AI_COMMANDS);
        others.extend(SYNC_COMMANDS);
        assert!(!PUBLISH_COMMANDS.is_empty());
        assert!(PUBLISH_COMMANDS.iter().all(|c| c.starts_with("publish_")));
        assert!(
            others.iter().all(|c| !c.starts_with("publish_")),
            "a non-publish command is named publish_"
        );
        let mut all = others;
        all.extend(PUBLISH_COMMANDS);
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "publish command names clash with the others");
        let mut ts = String::from(
            "// Generated by `cargo test` from src-tauri/src/commands/mod.rs. Do not edit.\n\n",
        );
        ts.push_str("export const PUBLISH_COMMANDS = [\n");
        for name in PUBLISH_COMMANDS {
            ts.push_str(&format!("  \"{name}\",\n"));
        }
        ts.push_str(
            "] as const;\n\nexport type PublishCommandName = (typeof PUBLISH_COMMANDS)[number];\n",
        );
        crate::core::write_generated_ts("publish-commands.ts", &ts);
    }

    #[test]
    fn no_project_is_an_error() {
        let state = AppState::default();
        let err = state.with_project(|p| p.binder_tree()).unwrap_err();
        assert_eq!(err.kind, crate::core::error::ErrorKind::NoProject);
    }
}
