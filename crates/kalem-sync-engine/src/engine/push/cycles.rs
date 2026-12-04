use super::*;

impl Engine {
    pub(in crate::engine) fn start_cycle_probe(
        &mut self,
        now: Millis,
        gov: &Governor,
        push: Push,
        in_cycle: &BTreeSet<Key>,
    ) -> Step {
        let mut fellows: Vec<Push> = Vec::new();
        self.queue.retain(|queued| {
            if queued.key != push.key && in_cycle.contains(&queued.key) {
                fellows.push(queued.clone());
                return false;
            }
            true
        });
        let mut members: Vec<ProbeMember> = Vec::with_capacity(fellows.len() + 1);
        members.push(ProbeMember {
            push,
            local_path: None,
        });
        for fellow in fellows {
            members.push(ProbeMember {
                push: fellow,
                local_path: None,
            });
        }
        let Some(view) = self.local_view.clone() else {
            return self.poll_push(now, gov);
        };
        let holder_map = plan::scope::holders(&view, &self.state, &self.keys);
        let verdicts = plan::scope::judge(&view, &self.state);
        for index in 0..members.len() {
            if self.noresend_skip.contains(&members[index].push.key) {
                let path = members[index].push.path.clone();
                self.push_suppressed_epoch.insert(path, self.change_epoch);
                self.drop_cycle(now, &members);
                return self.poll_push(now, gov);
            }
            if members[index].push.blake3.is_none() {
                continue;
            }
            let Some(path) = plan::scope::local_for_key(
                &members[index].push.key,
                &view,
                &self.state,
                &self.keys,
                &holder_map,
                &verdicts,
            ) else {
                self.drop_cycle(now, &members);
                return self.poll_push(now, gov);
            };
            members[index].local_path = Some(path);
        }
        let paths: Vec<String> = members
            .iter()
            .filter_map(|member| member.local_path.clone())
            .collect();
        if paths.is_empty() {
            self.stage_cycle(now, members, &[]);
            return self.poll_push(now, gov);
        }
        self.cycle_probe = Some(CycleProbe { members });
        self.outstanding = Some(Outstanding::ReadCycle);
        Step::Io(Io::Local(LocalOp::Read(paths)))
    }

    pub(in crate::engine) fn drop_cycle(&mut self, now: Millis, members: &[ProbeMember]) {
        for member in members {
            self.note_push_again(now, &member.push);
        }
    }

    pub(in crate::engine) fn stage_cycle(
        &mut self,
        now: Millis,
        members: Vec<ProbeMember>,
        files: &[crate::local::ReadFile],
    ) {
        let mut staged = VecDeque::with_capacity(members.len());
        for member in &members {
            let bytes = if member.push.blake3.is_none() {
                Vec::new()
            } else if let Some(path) = member.local_path.as_ref()
                && let Some(bytes) = files
                    .iter()
                    .find(|file| file.path == *path)
                    .and_then(|file| file.bytes.as_ref().map(|body| body.bytes().to_vec()))
            {
                bytes
            } else {
                self.drop_cycle(now, &members);
                return;
            };
            self.sending = Some(Sending {
                epoch: self.proof_epoch.clone(),
                push: member.push.clone(),
                local_path: member.local_path.clone().unwrap_or_default(),
                observed_change: self.scan_change_epoch,
                bytes,
                read: true,
                sent_path: String::new(),
                blob_bid: None,
                blob_done: member.push.blake3.is_none(),
                sealed: None,
                sealed_is_blob: false,
                stamp: None,
                commit_emitted: false,
                after_412: None,
                upload: None,
            });
            self.seal_now(now);
            match self.sending.take() {
                Some(sealed) => staged.push_back(sealed),
                None => {
                    self.drop_cycle(now, &members);
                    return;
                }
            }
        }
        self.cycle_staged = staged;
    }

    pub(in crate::engine) fn complete_read_cycle(
        &mut self,
        now: Millis,
        files: Vec<crate::local::ReadFile>,
    ) {
        let Some(probe) = self.cycle_probe.take() else {
            return;
        };
        self.stage_cycle(now, probe.members, &files);
    }
}
