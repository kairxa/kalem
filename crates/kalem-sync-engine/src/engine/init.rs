use super::*;

impl Engine {
    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 195 lines"
    )]
    pub fn new(
        mut state: SyncState,
        floor: u64,
        keys: VaultKeys,
        mut bind: Binding,
        caps: Caps,
        cfg: Config,
    ) -> Result<Self, Refused> {
        if !matches!(caps.conditions, crate::remote::Conditions::Honoured) {
            return Err(Refused::ConditionsIgnored);
        }
        if caps.part_size == 0 {
            return Err(Refused::NoPartSize);
        }
        let floor = floor.max(state.lease).max(state.history.clock_bound());
        if state.cursor.is_none() && state.entries.is_empty() {
            state.activity.note_enrollment(floor);
        }
        let clamped = state.lamport < floor || state.lease < floor;
        state.lamport = state.lamport.max(floor);
        state.lease = state.lease.max(floor);
        let lifted =
            matches!(&state.pause, Some(Pause::NoResend { app, .. }) if app != &cfg.app_version);
        if lifted {
            state.pause = None;
            state.parked.clear();
        }
        let parks = state.parked.len();
        state.parked.retain(|_, park| park.app == cfg.app_version);
        let released = state.parked.len() != parks;
        state.history.rebuild_view |= lifted || released;
        let eol_forms = state.eol_forms.clone();
        let pending_ask = match &state.pause {
            Some(Pause::BulkDelete { keys }) => Some(Ask::BulkDelete {
                n: keys.len() as u64,
            }),
            Some(Pause::FirstSync { n }) => Some(Ask::FirstSync { n: *n }),
            Some(Pause::DifferentBook | Pause::NoResend { .. }) | None => None,
        };
        let first_choice = state
            .first_sync
            .as_ref()
            .and_then(|decision| decision.answer);
        bind.first_sync |= state.first_sync.is_some();
        let lease_persisted = state.lease;
        let proof_epoch = state.history.live_epoch.clone();
        let history_read = history_read::HistoryRead::resume(
            caps.needs_write_epoch,
            &mut state.history,
            &keys.rpid,
        );
        let relist_owed = history_read::history_relist_reason(&state.history);
        Ok(Self {
            state,
            floor,
            lease_persisted,
            persist_lease: lease_persisted,
            persist_generations: (0, 0),
            keys,
            bind,
            caps,
            cfg,
            sched: Scheduler::new(),
            stage: Stage::Idle,
            sub: ExecSub::Pre,
            outstanding: None,
            proof_epoch,
            epoch_reconciling: false,
            epoch_confirmed: false,
            live_save_owed: lifted || released,
            live_save_gen: 0,
            blob_proofs: blob_proof::BlobProofs::default(),
            history_read,
            epoch_held: false,
            stale_upload: None,
            thinning_until: None,
            history_write: Default::default(),
            thin_recheck_owed: false,
            verify_blob: None,
            booted: false,
            fetch: None,
            index: BTreeMap::new(),
            blob_cache: BTreeMap::new(),
            uploaded_blobs: BTreeSet::new(),
            pointer_bids: BTreeMap::new(),
            remote_view: RemoteView {
                objects: BTreeMap::new(),
                complete: true,
            },
            view_ready: false,
            fetch_start: 0,
            view_time: 0,
            unfetched: BTreeSet::new(),
            local_view: None,
            scanned: false,
            local_bytes: BTreeMap::new(),
            local_ready: false,
            prev_files: BTreeMap::new(),
            prev_unknown: BTreeSet::new(),
            prev_absent: BTreeSet::new(),
            hook_events: BTreeMap::new(),
            change_origins: BTreeMap::new(),
            catch_up: false,
            scanned_once: false,
            collisions: BTreeMap::new(),
            scan_index: 0,
            unknown_seen: BTreeMap::new(),
            vanish_seen: BTreeMap::new(),
            vanish_bare: BTreeSet::new(),
            vacated_entries: BTreeMap::new(),
            eol_forms,
            vanish_candidates: BTreeSet::new(),
            repeating: BTreeSet::new(),
            resend_info: None,
            replanned_412: BTreeSet::new(),
            doubts: BTreeMap::new(),
            doubt_versions: BTreeMap::new(),
            passed: BTreeMap::new(),
            stale_doubts: BTreeSet::new(),
            stale_rechecks: BTreeMap::new(),
            contradicted_creates: BTreeMap::new(),
            missing_seen: BTreeMap::new(),
            missing_confirmed: BTreeSet::new(),
            opaque_seen: BTreeSet::new(),
            opaque_next: BTreeSet::new(),
            opaque_after: BTreeMap::new(),
            doubt_checked: BTreeMap::new(),
            post_apply_scan: false,
            plan: None,
            queue: VecDeque::new(),
            sending: None,
            cycle_probe: None,
            cycle_staged: VecDeque::new(),
            cycle_held: BTreeSet::new(),
            resend: None,
            retry_get_412: false,
            retry_blob_412: None,
            first_choice,
            first_done: false,
            guarded_offer: false,
            first_sync_settled: BTreeSet::new(),
            #[cfg(test)]
            settled_ended: Vec::new(),
            bulk_approved: BTreeSet::new(),
            missing_reupload: BTreeSet::new(),
            dismissed_missing: BTreeSet::new(),
            older_consent: BTreeMap::new(),
            dismissed_older: BTreeMap::new(),
            rollback_reread_confirmed: BTreeSet::new(),
            view_complete_cut: false,
            remote_live_keys: BTreeSet::new(),
            hidden_rows: 0,
            asked: pending_ask.clone(),
            pending_ask,
            retry_open: false,
            retry_pending: false,
            fetch_forced: first_choice.is_some(),
            page_retry_after: None,
            round_fetched: false,
            noresend_skip: BTreeSet::new(),
            change_epoch: 0,
            path_changes: BTreeMap::new(),
            unobserved_changes: BTreeMap::new(),
            scan_change_epoch: 0,
            needs_reconciliation: true,
            push_suppressed_epoch: BTreeMap::new(),
            apply_failed_cooldown: BTreeMap::new(),
            failed_keys: BTreeMap::new(),
            blocked_sources: BTreeSet::new(),
            unstash_owed: false,
            first_recheck: false,
            first_cleanup_blocked: false,
            round_first_recheck: false,
            first_round_progress: false,
            state_dirty: clamped || lifted || released,
            dirty_gen: 0,
            park_owed: false,
            persist_blocked: false,
            persist_error: None,
            persist_delay: 0,
            persist_until: None,
            notices: Vec::new(),
            key_notices: Vec::new(),
            calendar: calendar::Calendar::default(),
            first_sync_paths: Vec::new(),
            budget: budget::BudgetHolds::default(),
            range: None,
            hash_retries: BTreeMap::new(),
            upload_recreated: BTreeSet::new(),
            range_restarted: BTreeSet::new(),
            range_forced: BTreeSet::new(),
            account_notice: None,
            gov_hosted: false,
            cursor_relist_at: None,
            bulk_grant_owed: false,
            relist_owed,
            relist_paused: false,
            quota_held: BTreeSet::new(),
            nearcap_held: BTreeSet::new(),
            fetched_sealed: BTreeMap::new(),
            quota_delete: false,
            #[cfg(any(test, feature = "sim"))]
            recheck_apply_aborts: 0,
            #[cfg(any(test, feature = "sim"))]
            recheck_write_drops: 0,
            #[cfg(any(test, feature = "sim"))]
            recheck_adopt_rejects: 0,
            #[cfg(test)]
            mutant_skip_head_floor_join: false,
            #[cfg(test)]
            publication_mutation: PublicationMutation::Clean,
        })
    }

    pub fn offer_guarded_install(&mut self) {
        self.guarded_offer = true;
    }

    #[cfg(test)]
    pub(crate) fn eol_forms_for_test(&self) -> &BTreeMap<B3, [B3; 2]> {
        &self.eol_forms
    }
}
