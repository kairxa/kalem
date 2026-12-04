use super::super::*;
use crate::local::{CopyOrigin, Outcome};
use crate::plan::types::OpOwners;

impl Engine {
    pub(in crate::engine) fn count_upload(&mut self, now: Millis, key: &Key, entry: &Entry) {
        let own_live = entry.stamp.device == self.state.device
            && matches!(entry.base, Base::Live { .. })
            && self.state.activity.issued_here(&entry.stamp);
        let newly_stamped = self
            .state
            .entries
            .get(key)
            .is_none_or(|stored| stored.stamp != entry.stamp);
        if own_live && newly_stamped {
            self.state
                .activity
                .note_transfer(self.calendar.wall_at(now), key, &entry.path);
        }
    }

    pub(in crate::engine) fn count_downloads(&mut self, now: Millis, outcomes: &[Outcome]) {
        let Some(plan) = &self.plan else {
            return;
        };
        let ran = plan.apply.ops.iter().zip(&plan.owners).zip(outcomes);
        for ((op, owners), outcome) in ran {
            if !matches!(outcome, Outcome::Done(_)) {
                continue;
            }
            let (key, path) = match (op, owners) {
                (ApplyOp::Write { path, .. }, OpOwners::File(keys)) => (&keys.owner, path),
                (
                    ApplyOp::Copy {
                        original,
                        bytes,
                        origin: CopyOrigin::OtherClash | CopyOrigin::OtherPreserved,
                        ..
                    },
                    OpOwners::Copy(keys),
                ) => {
                    let copied = B3::of(bytes.bytes());
                    let producer = keys.iter().find(|key| {
                        matches!(
                            self.remote_view.objects.get(*key),
                            Some(RemoteObject::File { meta, .. }) if meta.blake3 == copied
                        )
                    });
                    match producer.or_else(|| keys.first()) {
                        Some(key) => (key, original),
                        None => continue,
                    }
                }
                _ => continue,
            };
            self.state
                .activity
                .note_transfer(self.calendar.wall_at(now), key, path);
        }
    }
}
