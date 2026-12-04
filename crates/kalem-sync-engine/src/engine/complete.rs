use super::*;

mod activity;
mod blob;
mod confirm;
#[path = "epoch.rs"]
mod epoch;
mod get;
mod precondition;
mod put;
mod view;

impl Engine {
    pub fn finish(&mut self, now: Millis, done: Done) {
        self.forget_held_push();
        if let Done::Remote(result) = &done {
            self.prune_file_holds(now);
            match result {
                Ok(_) => {
                    self.clear_notice(SYNC_PAUSED);
                    if let Some(key) = self.outstanding_key() {
                        self.budget.reset_key_misses(&key);
                    }
                }
                Err(Fault::Edge) => self.notice_once(RoundKind::EdgePaused, SYNC_PAUSED),
                _ => {}
            }
        }
        let Some(out) = self.outstanding.take() else {
            return;
        };
        if let Done::Remote(result) = &done {
            self.observe_reply(&out, result);
        }
        match (out, done) {
            (Outstanding::Scan, Done::Local(Ok(LocalReply::Scanned(view)))) => {
                self.complete_scan(now, view);
            }
            (Outstanding::ReadAll, Done::Local(Ok(LocalReply::Read(files)))) => {
                self.complete_read_all(now, files);
            }
            (Outstanding::ReadPush, Done::Local(Ok(LocalReply::Read(files)))) => {
                self.complete_read_push(files);
            }
            (
                Outstanding::StageFirstSync { replacement, .. },
                Done::Local(Ok(LocalReply::FirstSyncStaged(staged))),
            ) => {
                self.complete_first_sync_stage(now, replacement, staged);
            }
            (
                Outstanding::CleanFirstSync(files),
                Done::Local(Ok(LocalReply::FirstSyncCleaned(cleaned))),
            ) => {
                for (file, removed) in files.into_iter().zip(cleaned) {
                    if removed {
                        self.state.first_sync_cleanup.remove(&file);
                        self.dirty();
                        self.owe_park_persist();
                    }
                }
                self.first_cleanup_blocked = !self.state.first_sync_cleanup.is_empty();
            }
            (Outstanding::ReadCycle, Done::Local(Ok(LocalReply::Read(files)))) => {
                self.complete_read_cycle(now, files);
            }
            (Outstanding::Apply, Done::Local(Ok(LocalReply::Applied(outcomes)))) => {
                self.count_downloads(now, &outcomes);
                self.complete_apply(now, outcomes);
            }
            (Outstanding::Apply, Done::Local(Err(_))) => {
                self.complete_apply_error();
            }
            (Outstanding::List, Done::Remote(result)) => self.complete_page(now, result, true),
            (Outstanding::Changes, Done::Remote(result)) => self.complete_page(now, result, false),
            (Outstanding::Get(slot), Done::Remote(result)) => {
                self.complete_get(now, slot, result);
            }
            (Outstanding::HistoryWrite(op), Done::Remote(result)) => {
                self.complete_history_write(now, op, result);
            }
            (Outstanding::HistoryGet(_), Done::Remote(result)) => {
                self.complete_history_get(now, result);
            }
            (Outstanding::HistoryLocal(op), Done::Local(result)) => {
                self.complete_history_local(now, op, result);
            }
            (Outstanding::Put { slot, .. }, Done::Remote(result)) => {
                self.complete_put(now, slot, result);
            }
            (Outstanding::Persist(slot), Done::Persisted(result)) => {
                self.complete_persist(now, slot, result);
            }
            (out, done) => {
                self.outstanding = Some(out);
                let _ = done;
            }
        }
    }
}
