use super::*;
use crate::remote::BudgetWait;

impl Engine {
    pub(in crate::engine) fn complete_page(
        &mut self,
        now: Millis,
        result: Result<Reply, Fault>,
        list: bool,
    ) {
        if self.fetch.is_none() {
            return;
        }
        match result {
            Ok(Reply::Listed {
                items,
                next,
                cursor,
            }) if list => {
                let first = self
                    .fetch
                    .as_ref()
                    .is_some_and(|fetch| fetch.list_after.is_none());
                if first && (self.hosted() || self.caps.needs_write_epoch) && cursor.is_none() {
                    self.complete_page_fault(now, None, list);
                    return;
                }
                self.page_retry_after = None;
                for marker in &items {
                    if let Some(entry) = self.state.entries.get_mut(&marker.key)
                        && entry.version == marker.version
                        && entry.sealed_size.is_none()
                    {
                        entry.sealed_size = Some(marker.size);
                        self.dirty();
                    }
                }
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.page_fails = 0;
                    for marker in items {
                        fetch.take_row(marker);
                    }
                    fetch.list_after = next;
                    if first {
                        fetch.listing_cursor = cursor;
                    }
                }
                let done = self
                    .fetch
                    .as_ref()
                    .is_some_and(|fetch| fetch.list_after.is_none());
                if done {
                    let fetch = self.fetch.as_mut().expect("listed fetch");
                    if self.caps.needs_write_epoch {
                        fetch.mode = FetchMode::Changes;
                        fetch.feed_since.clone_from(&fetch.listing_cursor);
                    } else {
                        self.rows_done(now);
                    }
                }
            }
            Ok(Reply::Changes {
                items,
                cursor,
                more,
            }) if !list => {
                self.page_retry_after = None;
                for listed in items.iter().filter_map(|entry| match entry {
                    remote::Change::Now(listed) => Some(listed),
                    remote::Change::Gone(_) => None,
                }) {
                    if let Some(entry) = self.state.entries.get_mut(&listed.key)
                        && entry.version == listed.version
                        && entry.sealed_size.is_none()
                    {
                        entry.sealed_size = Some(listed.size);
                        self.dirty();
                    }
                }
                if let Some(fetch) = self.fetch.as_mut() {
                    fetch.page_fails = 0;
                    for entry in items {
                        match entry {
                            remote::Change::Now(listed) => fetch.take_row(listed),
                            remote::Change::Gone(key) if key.is_blob() => {
                                self.blob_cache.remove(key.id());
                                self.uploaded_blobs.remove(key.id());
                                fetch.blob_rows.remove(&key);
                                fetch.blob_gone.insert(key);
                            }
                            remote::Change::Gone(key) if key.is_file() => {
                                fetch.rows.remove(&key);
                                fetch.fetched.remove(&key);
                                fetch.skipped.remove(&key);
                                fetch.feed_gone.insert(key.clone());
                                fetch.gone.insert(key);
                            }
                            remote::Change::Gone(key) => fetch.note_history_row(key, None),
                        }
                    }
                    fetch.feed_since = Some(cursor.clone());
                    fetch.feed_cursor = Some(cursor);
                }
                if !more {
                    self.rows_done(now);
                }
            }
            Ok(_) => self.complete_page_fault(now, None, list),
            Err(fault) => self.complete_page_fault(now, Some(fault), list),
        }
    }

    fn page_fault(&mut self, now: Millis, fault: Option<Fault>, list: bool) -> PageVerdict {
        match fault {
            Some(Fault::NoResend { status, .. }) => return PageVerdict::PauseForUpdate(status),
            Some(Fault::CursorExpired) if !list => {
                if self.fetch.as_ref().is_some_and(|fetch| fetch.damage_probe) {
                    self.defer_page_retry(now);
                    return PageVerdict::Abandon;
                }
                let paced = self.gov_hosted
                    && self.cursor_relist_at.is_some_and(|at| {
                        now.as_u64() < at.saturating_add(CURSOR_RELIST_WINDOW_MS)
                    });
                return if paced {
                    PageVerdict::PauseAfterRelist
                } else {
                    PageVerdict::Restart
                };
            }
            Some(Fault::NotFound)
                if self.awaiting_write_epoch()
                    && self
                        .fetch
                        .as_ref()
                        .is_some_and(|fetch| fetch.page_fails >= 1) =>
            {
                self.defer_page_retry(now);
            }
            Some(
                Fault::NotFound
                | Fault::CursorExpired
                | Fault::Cancelled
                | Fault::Lost
                | Fault::UnusableResponse
                | Fault::Busy { .. }
                | Fault::Refused(_)
                | Fault::HashMismatch
                | Fault::Edge
                | Fault::Stop(
                    crate::hosted::StopKind::Unauthorized | crate::hosted::StopKind::ClientTooOld,
                ),
            ) => {}
            Some(Fault::Budget {
                scope: BudgetScope::Reads | BudgetScope::Download,
                wait: BudgetWait::For(_),
            }) => {}
            _ => self.defer_page_retry(now),
        }
        let fetch = self.fetch.as_mut().expect("a page answers an active fetch");
        fetch.page_fails += 1;
        if fetch.page_fails >= 2 {
            PageVerdict::Abandon
        } else {
            PageVerdict::Retry
        }
    }

    fn defer_page_retry(&mut self, now: Millis) {
        self.page_retry_after = Some(Millis::from_u64(
            now.as_u64().saturating_add(crate::gov::BACKOFF_MIN_MS),
        ));
    }

    fn complete_page_fault(&mut self, now: Millis, fault: Option<Fault>, list: bool) {
        match self.page_fault(now, fault, list) {
            PageVerdict::Retry => {}
            PageVerdict::Abandon => self.abandon_fetch(now),
            PageVerdict::Restart => {
                self.relist_owed = Some(RelistWhy::ExpiredCursor);
                let Some(fetch) = self.fetch.as_mut() else {
                    return;
                };
                if !fetch.take_restart() {
                    self.exhaust_fetch_restarts(now);
                    return;
                }
                let restarts_left = fetch.restarts_left;
                let rebuild_view = fetch.rebuild_view;
                let thin_recheck = fetch.thin_recheck;
                let damage_probe = fetch.damage_probe;
                if self.gov_hosted {
                    self.cursor_relist_at = Some(now.as_u64());
                    self.bulk_grant_owed = true;
                }
                self.fetch = Some(FetchState {
                    restarts_left,
                    rebuild_view,
                    thin_recheck,
                    damage_probe,
                    ..FetchState::new(FetchMode::List, true)
                });
            }
            PageVerdict::PauseAfterRelist => {
                self.relist_paused = true;
                self.notice_once(RoundKind::RelistPause, RELIST_PAUSED);
                self.fetch = None;
                self.stage = Stage::Idle;
            }
            PageVerdict::PauseForUpdate(status) => {
                self.state.pause = Some(Pause::NoResend {
                    status,
                    app: self.cfg.app_version.clone(),
                });
                self.dirty();
                self.owe_park_persist();
                self.notice(
                    RoundKind::ReadsParkedUpdate,
                    "reads paused until the app updates",
                );
                self.build_cached_view();
                self.plan_after_fetch(now);
            }
        }
    }

    pub(in crate::engine::fetch) fn exhaust_fetch_restarts(&mut self, now: Millis) {
        self.defer_page_retry(now);
        self.abandon_fetch(now);
    }

    fn abandon_fetch(&mut self, now: Millis) {
        self.drop_anchor_relist();
        self.drop_damage_relist();
        self.fetch_start = self.cached_view_time(now);
        self.build_cached_view();
        self.plan_after_fetch(now);
    }

    pub(in crate::engine) fn plan_after_fetch(&mut self, now: Millis) {
        self.view_ready = true;
        self.fetch = None;
        self.stage = Stage::Local;
        if self.scan_change_epoch != self.change_epoch
            || self.sched.hook_died_since_scan()
            || (self.awaiting_write_epoch() && self.sched.scan_cadence_due(now))
        {
            self.scanned = false;
            self.local_ready = false;
        }
        if self.local_ready {
            self.maybe_plan(now);
        }
    }

    pub(in crate::engine) fn rows_done(&mut self, now: Millis) {
        self.reconcile_blob_rows();
        self.drop_replaced_resend();
        self.build_get_list(now);
        let empty = self
            .fetch
            .as_ref()
            .is_some_and(|fetch| fetch.get_queue.is_empty());
        if empty {
            self.finalise_view(now);
        }
    }
}
