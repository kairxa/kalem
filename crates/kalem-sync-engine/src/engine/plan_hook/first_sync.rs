use super::*;

impl Engine {
    pub(super) fn resume_first_sync_replacements(
        &self,
        plan: &mut Plan,
        local: &crate::local::LocalView,
    ) {
        let Some(decision) = self.state.first_sync.as_ref() else {
            return;
        };
        for row in &decision.compared {
            if !self.first_sync_has_our_tomb(row) {
                continue;
            }
            let Some(key) = Key::parse(&row.local_key) else {
                continue;
            };
            let Some(hash) = row.local_hash.as_deref().and_then(B3::parse_b64url) else {
                continue;
            };
            let Some(staged) = decision.replacements.get(&row.remote_key) else {
                continue;
            };
            if self.remote_view.objects.contains_key(&key) {
                continue;
            }
            if let Some(found) = local.files.get(&row.local_path)
                && found.blake3 != Some(hash)
            {
                continue;
            }
            plan.push.retain(|push| push.key != key);
            plan.push.push(Push {
                key,
                reason: PushReason::Create,
                cond: Cond::IfNoneMatchAny,
                path: staged.path.clone(),
                blake3: Some(hash),
                size: Some(staged.size),
                ident: staged.ident.as_deref().and_then(crate::model::Ident::parse),
                base: None,
            });
        }
    }

    pub(super) fn first_sync_row_matches(
        &self,
        previous: &BTreeSet<crate::state::FirstSyncRow>,
        row: &crate::state::FirstSyncRow,
    ) -> bool {
        if previous.contains(row)
            || previous.iter().any(|old| old.same_comparison(row))
            || previous.iter().any(|old| {
                if !self.first_sync_has_our_tomb(old) {
                    return false;
                }
                let mut tombed = old.clone();
                tombed.tomb = true;
                tombed.remote_hash = None;
                tombed.same_comparison(row)
            })
        {
            return true;
        }
        let Some(record) =
            Key::parse(&row.remote_key).and_then(|key| self.state.applying.get(&key))
        else {
            return false;
        };
        if record.version.as_str() != row.remote_version
            || !record.states.iter().any(|(path, hash)| {
                path == &row.local_path && hash.map(|hash| hash.to_b64url()) == row.local_hash
            })
        {
            return false;
        }
        previous.iter().any(|old| {
            let mut relocated = old.clone();
            relocated.local_path.clone_from(&row.local_path);
            relocated.same_comparison(row)
        })
    }

    pub(in crate::engine) fn clear_resolved_first_sync_pause(
        &mut self,
        plan: &Plan,
        local: &crate::local::LocalView,
    ) {
        if self.first_choice.is_none()
            && !self.first_sync_comparison_unfetched(local)
            && plan.pause.is_none()
            && plan.ask.is_none()
        {
            self.clear_first_sync_pause();
        }
    }

    pub(super) fn clear_first_sync_pause(&mut self) {
        if matches!(self.state.pause, Some(Pause::FirstSync { .. })) {
            self.state.pause = None;
            self.asked = None;
            self.pending_ask = None;
            self.dirty();
            self.owe_park_persist();
        }
    }

    fn first_sync_comparison_unfetched(&self, local: &crate::local::LocalView) -> bool {
        if self.unfetched.is_empty() {
            return false;
        }
        self.unfetched.iter().any(|key| {
            self.state.first_sync.as_ref().is_some_and(|decision| {
                decision
                    .compared
                    .iter()
                    .any(|row| row.remote_key == key.as_str())
            }) || local
                .files
                .iter()
                .any(|(path, found)| self.keys.key_of(path, &found.ident) == *key)
        })
    }

    pub(super) fn first_sync_has_unopened_key(&self) -> bool {
        self.remote_view.objects.iter().any(|(key, object)| {
            matches!(object, RemoteObject::Unknown { .. }) && !self.state.entries.contains_key(key)
        })
    }
}
