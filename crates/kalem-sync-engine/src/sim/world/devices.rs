use super::*;

impl World {
    pub fn advance(&mut self, ms: u64) {
        let before = self.now;
        self.now += ms;
        self.roll_hosted_budget(before);
        for dev in 0..self.devices.len() {
            if self.devices[dev].joined {
                self.poll(dev);
            }
        }
    }

    pub fn crash(&mut self, dev: usize) {
        self.clock_restart(dev);
        self.reset_read_path_fetch(dev);
        self.reset_hosted_relist(dev);
        self.history_proof_crash(dev);
        let (bytes, floor) = self.devices[dev].saved.clone();
        let state = if bytes.is_empty() {
            fresh_state_for(&self.devices[dev].engine.state().device)
        } else {
            SyncState::parse(&bytes).expect("the saved state parses")
        };
        let start_floor = floor;
        let caps = self.remote.caps();
        let first_sync = self.devices[dev].first_sync;
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync,
        };
        let app = self.devices[dev].app.clone();
        let config = Config::new(
            1,
            app.clone(),
            sim_scope,
            sim_id_line,
            BLOB_THRESHOLD,
            self.devices[dev].object_max,
        );
        let engine = Engine::new(state, start_floor, self.vault_keys(), bind, caps, config)
            .expect("the sim caps honour conditions");
        let local = std::mem::replace(
            &mut self.devices[dev].local,
            MemLocal::new(MemLocalConfig {
                seed: 0,
                case_insensitive: false,
                history: true,
                project_id: Some("p1".to_owned()),
            }),
        );
        self.devices[dev].local = local.reopen();
        let retired = self.devices[dev].engine.recheck_gate_counts();
        self.recheck_gates_retired.0 += retired.0;
        self.recheck_gates_retired.1 += retired.1;
        self.recheck_gates_retired.2 += retired.2;
        self.devices[dev].engine = engine;
        let max = self.devices[dev].object_max;
        let at = self.dev_at(dev);
        self.devices[dev]
            .engine
            .event(at, Event::ObjectMaxChanged { max });
        self.crashes.push(CrashSeen {
            op: self.op,
            dev,
            lost_state: false,
        });
        self.deferrals.retain(|seen| seen.dev != dev);
        self.vanish_first[dev].clear();
        self.collision_first[dev].clear();
        self.dirsplit_first[dev].clear();
    }

    pub fn lose_state(&mut self, dev: usize) {
        self.reset_read_path_fetch(dev);
        self.reset_hosted_relist(dev);
        self.history_proof_lose_state(dev);
        let floor = self.devices[dev].saved.1;
        self.devices[dev].saved = (Vec::new(), floor);
        let state = fresh_state_for(&self.devices[dev].engine.state().device);
        let caps = self.remote.caps();
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        };
        let app = self.devices[dev].app.clone();
        let config = Config::new(
            1,
            app,
            sim_scope,
            sim_id_line,
            BLOB_THRESHOLD,
            self.devices[dev].object_max,
        );
        let engine = Engine::new(state, floor, self.vault_keys(), bind, caps, config)
            .expect("the sim caps honour conditions");
        self.devices[dev].first_sync = true;
        let retired = self.devices[dev].engine.recheck_gate_counts();
        self.recheck_gates_retired.0 += retired.0;
        self.recheck_gates_retired.1 += retired.1;
        self.recheck_gates_retired.2 += retired.2;
        self.devices[dev].engine = engine;
        let max = self.devices[dev].object_max;
        let at = self.dev_at(dev);
        self.devices[dev]
            .engine
            .event(at, Event::ObjectMaxChanged { max });
        self.crashes.push(CrashSeen {
            op: self.op,
            dev,
            lost_state: true,
        });
        self.deferrals.retain(|seen| seen.dev != dev);
        self.vanish_first[dev].clear();
        self.collision_first[dev].clear();
        self.dirsplit_first[dev].clear();
    }

    pub fn join(&mut self) {
        if self.devices[2].joined {
            return;
        }
        let caps = self.remote.caps();
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        };
        let app = self.devices[2].app.clone();
        let config = Config::new(
            1,
            app,
            sim_scope,
            sim_id_line,
            BLOB_THRESHOLD,
            self.devices[2].object_max,
        );
        let state = fresh_state_for(&self.devices[2].engine.state().device);
        let engine = Engine::new(state, 0, self.vault_keys(), bind, caps, config)
            .expect("the sim caps honour conditions");
        self.devices[2].engine = engine;
        self.devices[2].joined = true;
        self.devices[2].first_sync = true;
        self.start_hosted_first_sync(2);
    }

    pub fn answer(&mut self, kind: AskKind, choice: Choice) -> bool {
        for dev in 0..self.devices.len() {
            if !self.devices[dev].joined {
                continue;
            }
            self.poll(dev);
            if let Step::Ask(ask) = self.drive(dev) {
                let ask_kind = match &ask {
                    Ask::BulkDelete { .. } => AskKind::Bulk,
                    Ask::FirstSync { .. } => AskKind::FirstSync,
                    Ask::RemoteMissing { .. } => AskKind::Missing,
                    Ask::OlderCopy { .. } => AskKind::OlderCopy,
                };
                if ask_kind == kind {
                    let id = match &ask {
                        Ask::BulkDelete { .. } => AskId::BulkDelete,
                        Ask::FirstSync { .. } => AskId::FirstSync,
                        Ask::RemoteMissing { key } => AskId::RemoteMissing(key.clone()),
                        Ask::OlderCopy { key, .. } => AskId::OlderCopy(key.clone()),
                    };
                    let keys = match &ask {
                        Ask::BulkDelete { .. } => match &self.devices[dev].engine.state().pause {
                            Some(Pause::BulkDelete { keys }) => {
                                keys.iter().map(|key| key.as_str().to_owned()).collect()
                            }
                            _ => Vec::new(),
                        },
                        Ask::RemoteMissing { key } | Ask::OlderCopy { key, .. } => {
                            vec![key.as_str().to_owned()]
                        }
                        Ask::FirstSync { .. } => Vec::new(),
                    };
                    if self.apply_answer_with_drops(dev, id, choice, kind, keys) {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn answer_first_sync(&mut self, answer: FirstSyncAnswer) -> bool {
        let choice = match answer {
            FirstSyncAnswer::KeepBoth => Choice::KeepBoth,
            FirstSyncAnswer::UseSynced => Choice::UseSynced,
            FirstSyncAnswer::UseThis => Choice::UseThis,
        };
        for dev in 0..self.devices.len() {
            if !self.devices[dev].joined {
                continue;
            }
            self.poll(dev);
            self.drive(dev);
            if matches!(
                self.devices[dev].engine.state().pause,
                Some(Pause::FirstSync { .. })
            ) && self.apply_answer_with_drops(
                dev,
                AskId::FirstSync,
                choice,
                AskKind::FirstSync,
                Vec::new(),
            ) {
                return true;
            }
        }
        false
    }

    fn apply_answer_with_drops(
        &mut self,
        dev: usize,
        id: AskId,
        choice: Choice,
        kind: AskKind,
        keys: Vec<String>,
    ) -> bool {
        let before = self.live_markers(dev);
        let remote_before = self.remote_markers();
        if !self.record_answer(dev, id, choice, kind, keys) {
            return false;
        }
        self.settle();
        let after = self.live_markers(dev);
        let remote_after = self.remote_markers();
        let (markers, cause) = match (kind, choice) {
            (AskKind::Bulk, Choice::DeleteThem) => (
                before.difference(&after).copied().collect(),
                DropCause::DeleteThem,
            ),
            (AskKind::FirstSync, Choice::UseSynced) => (
                before.difference(&after).copied().collect(),
                DropCause::UseSynced,
            ),
            (AskKind::FirstSync, Choice::UseThis) => (
                remote_before.difference(&remote_after).copied().collect(),
                DropCause::UseThis,
            ),
            _ => (BTreeSet::new(), DropCause::DeleteThem),
        };
        if !markers.is_empty() {
            self.drops.push(ExemptDrop {
                op: self.op,
                dev,
                markers,
                cause,
            });
        }
        true
    }
}
