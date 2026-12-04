use super::*;

impl World {
    pub fn quiesce(&mut self) -> bool {
        self.quiesce_inner(true)
    }

    pub fn quiesce_keep_asks(&mut self) -> bool {
        self.quiesce_inner(false)
    }

    pub(super) fn answer_standing(&mut self, dev: usize) -> bool {
        if self.floor_counts.active()
            && let Some(key) = self.devices[dev].engine.sim_older_copy_ask().cloned()
        {
            let keys = vec![key.as_str().to_owned()];
            return self.record_answer(
                dev,
                AskId::OlderCopy(key),
                Choice::UploadOlder,
                AskKind::OlderCopy,
                keys,
            );
        }
        let pending = match &self.devices[dev].engine.state().pause {
            Some(Pause::BulkDelete { .. }) => Some((
                AskId::BulkDelete,
                Choice::KeepThem,
                AskKind::Bulk,
                Vec::new(),
            )),
            Some(Pause::FirstSync { .. }) => Some((
                AskId::FirstSync,
                Choice::KeepBoth,
                AskKind::FirstSync,
                Vec::new(),
            )),
            _ => None,
        };
        let Some((id, choice, kind, mut keys)) = pending else {
            return false;
        };
        if kind == AskKind::Bulk
            && let Some(Pause::BulkDelete { keys: set }) = &self.devices[dev].engine.state().pause
        {
            keys = set.iter().map(|key| key.as_str().to_owned()).collect();
        }
        self.record_answer(dev, id, choice, kind, keys)
    }

    pub(in crate::sim) fn record_answer(
        &mut self,
        dev: usize,
        id: AskId,
        choice: Choice,
        kind: AskKind,
        keys: Vec<String>,
    ) -> bool {
        let Device {
            engine,
            saved,
            counts,
            ..
        } = &mut self.devices[dev];
        let accepted = match (&id, choice) {
            (AskId::FirstSync, Choice::KeepBoth | Choice::UseSynced | Choice::UseThis) => {
                let answer = match choice {
                    Choice::KeepBoth => FirstSyncAnswer::KeepBoth,
                    Choice::UseSynced => FirstSyncAnswer::UseSynced,
                    Choice::UseThis => FirstSyncAnswer::UseThis,
                    _ => unreachable!("only first-sync choices"),
                };
                engine.accept_first_sync(answer, &mut |state, floor| {
                    *saved = (state.to_vec(), floor);
                    counts.persists += 1;
                    Ok(())
                })
            }
            _ => engine.answer(id, choice),
        };
        if !accepted {
            return false;
        }
        self.answers.push(AnswerSeen {
            op: self.op,
            dev,
            ask: kind,
            choice,
            keys,
        });
        true
    }

    fn tap_retry_while_paused(&mut self) {
        for dev in 0..self.devices.len() {
            if !self.devices[dev].joined || self.devices[dev].engine.has_retry_tap() {
                continue;
            }
            let status = self.devices[dev].engine.status(self.gov_for(dev));
            if status.relist_paused || status.epoch_held {
                let at = self.dev_at(dev);
                self.devices[dev].engine.event(at, Event::Hint(Hint::Retry));
            }
        }
    }

    fn any_failed_park(&self) -> bool {
        self.devices
            .iter()
            .any(|device| device.joined && device.engine.has_failed_park())
    }

    #[must_use]
    pub fn recheck_gate_counts(&self) -> (u64, u64, u64) {
        let mut total = self.recheck_gates_retired;
        for device in &self.devices {
            let counts = device.engine.recheck_gate_counts();
            total.0 += counts.0;
            total.1 += counts.1;
            total.2 += counts.2;
        }
        total
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 151 lines and complexity 28"
    )]
    fn quiesce_inner(&mut self, answer: bool) -> bool {
        self.quiesce_at = Some((self.scans.len(), self.now));
        self.quiesce_op = Some(self.op);
        self.heal_read_path();
        self.heal_hosted_gov();
        self.heal_clock();
        self.heal_damaged_head();
        self.drain_delayed_history_commits();
        self.remote.heal();
        self.disarm_drop_with_receipt();
        self.remote.set_page_len(1000);
        if self.maxes.last().is_some_and(|(_, max)| max.is_some()) {
            self.maxes.push((self.op, None));
        }
        self.remote.set_object_max(None);
        for key in std::mem::take(&mut self.refused_keys) {
            self.remote.clear_key_refusal(&key);
        }
        self.remote.clear_list_refusal();
        self.remote.clear_changes_refusal();
        self.refused_list = false;
        self.refused_changes = false;
        self.drop_ping = false;
        for dev in 0..self.devices.len() {
            if !self.devices[dev].joined {
                continue;
            }
            let at = self.dev_at(dev);
            self.devices[dev].engine.event(at, Event::Hint(Hint::Retry));
            self.devices[dev].updates += 1;
            let version = format!("1.0.{}", self.devices[dev].updates);
            self.devices[dev].app = version.clone();
            self.devices[dev]
                .engine
                .event(at, Event::AppUpdated { version });
            self.devices[dev].object_max = None;
            self.devices[dev]
                .engine
                .event(at, Event::ObjectMaxChanged { max: None });
        }
        for _ in 0..8 {
            let mut asked = false;
            for dev in 0..self.devices.len() {
                if !self.devices[dev].joined {
                    continue;
                }
                self.poll(dev);
                let step = self.drive(dev);
                let pending = if !answer {
                    None
                } else if let Step::Ask(ask) = &step {
                    Some(match ask {
                        Ask::BulkDelete { .. } => (
                            AskId::BulkDelete,
                            Choice::KeepThem,
                            AskKind::Bulk,
                            Vec::new(),
                        ),
                        Ask::FirstSync { .. } => (
                            AskId::FirstSync,
                            Choice::KeepBoth,
                            AskKind::FirstSync,
                            Vec::new(),
                        ),
                        Ask::RemoteMissing { key } => (
                            AskId::RemoteMissing(key.clone()),
                            Choice::Reupload,
                            AskKind::Missing,
                            vec![key.as_str().to_owned()],
                        ),
                        Ask::OlderCopy { key, .. } => (
                            AskId::OlderCopy(key.clone()),
                            Choice::UploadOlder,
                            AskKind::OlderCopy,
                            vec![key.as_str().to_owned()],
                        ),
                    })
                } else {
                    if self.answer_standing(dev) {
                        asked = true;
                    }
                    None
                };
                if let Some((id, choice, kind, mut keys)) = pending {
                    if kind == AskKind::Bulk
                        && let Some(Pause::BulkDelete { keys: set }) =
                            &self.devices[dev].engine.state().pause
                    {
                        keys = set.iter().map(|key| key.as_str().to_owned()).collect();
                    }
                    asked |= self.record_answer(dev, id, choice, kind, keys);
                }
            }
            self.ping_pass();
            if !asked {
                break;
            }
        }
        let mut quiet = 0;
        let mut floor = 11;
        for pass in 0..50 {
            let before: Vec<OpCounts> = self.devices.iter().map(|device| device.counts).collect();
            let batches = self.batches.len();
            self.advance(61_000);
            self.settle();
            if answer {
                for dev in 0..self.devices.len() {
                    if !self.devices[dev].joined {
                        continue;
                    }
                    self.answer_standing(dev);
                }
            }
            self.tap_retry_while_paused();
            let mut loud = false;
            for (dev, device) in self.devices.iter().enumerate() {
                if !device.joined {
                    continue;
                }
                let counts = device.counts;
                let scanned = self.hosted && counts.scans != before[dev].scans;
                if counts.puts != before[dev].puts || counts.gets != before[dev].gets || scanned {
                    loud = true;
                }
            }
            for batch in &self.batches[batches..] {
                if !batch.writes.is_empty()
                    || !batch.renames.is_empty()
                    || !batch.removes.is_empty()
                {
                    loud = true;
                }
            }
            if loud {
                quiet = 0;
            } else {
                quiet += 1;
            }
            if pass == 11 {
                self.observe_read_path_stalls();
                if self.any_failed_park()
                    || (self.hosted
                        && self.devices.iter().enumerate().any(|(dev, device)| {
                            device.joined && device.engine.has_young_collision(self.dev_at(dev))
                        }))
                {
                    floor = 21;
                }
            }
            if pass >= floor && quiet >= 3 {
                self.snapshot();
                return true;
            }
        }
        self.snapshot();
        false
    }
}
