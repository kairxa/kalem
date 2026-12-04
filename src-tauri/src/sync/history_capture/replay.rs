use git2::Oid;
use serde::{Deserialize, Serialize};

use super::reader::Park;

pub(in crate::sync) const QUEUE_LIMIT: usize = 16;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(in crate::sync) struct Replay {
    pub(in crate::sync) replay_cursor: Option<Anchor>,
    pub(super) replay_end: Option<Anchor>,
    #[serde(deserialize_with = "bounded_queue")]
    pub(in crate::sync) queue: Vec<Queued>,
    pub(in crate::sync) parked: Option<Parked>,
    pub(in crate::sync) unreadable: Option<Unverified>,
    gap: Option<Gap>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::sync) struct Anchor(#[serde(with = "oid")] pub(in crate::sync) Oid);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::sync) struct Gap {
    pub(in crate::sync) first: Anchor,
    pub(in crate::sync) last: Anchor,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::sync) struct Queued {
    pub(in crate::sync) oid: Anchor,
    pub(in crate::sync) gap: Option<Gap>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::sync) struct Unverified {
    pub(in crate::sync) after: Option<Anchor>,
    pub(in crate::sync) through: Option<Anchor>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::sync) struct Parked {
    pub(in crate::sync) oid: Anchor,
    reason: ParkReason,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum ParkReason {
    Unreadable,
    Proof,
    Path,
    Boundary,
}

impl From<&Park> for ParkReason {
    fn from(park: &Park) -> Self {
        match park {
            Park::Unreadable => Self::Unreadable,
            Park::Proof(_) => Self::Proof,
            Park::Name(_) | Park::CaseTwin(_) => Self::Path,
            Park::Binding | Park::OutsideInterval => Self::Boundary,
        }
    }
}

impl Replay {
    pub(in crate::sync) fn has_gap(&self) -> bool {
        self.gap.is_some()
            || self.unreadable.is_some()
            || self.queue.iter().any(|entry| entry.gap.is_some())
    }

    pub(in crate::sync) fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub(in crate::sync) fn confirm_first(&mut self, oid: Oid) -> bool {
        if !self.queue.first().is_some_and(|item| item.oid.0 == oid) {
            return false;
        }
        self.queue.remove(0);
        true
    }

    pub(super) fn is_full(&self) -> bool {
        self.queue.len() >= QUEUE_LIMIT
    }

    pub(super) fn record_ready(&mut self, oid: Anchor) {
        if self.is_full() {
            return;
        }
        self.queue.push(Queued {
            oid,
            gap: self.gap.take(),
        });
        self.replay_cursor = Some(oid);
        self.parked = None;
    }

    pub(super) fn record_parked(
        &mut self,
        oid: Anchor,
        reason: &Park,
        has_successor: bool,
    ) -> bool {
        if self.parked.is_some_and(|parked| parked.oid == oid) && has_successor && !self.is_full() {
            self.gap = Some(Gap {
                first: self.gap.map_or(oid, |gap| gap.first),
                last: oid,
            });
            self.replay_cursor = Some(oid);
            self.parked = None;
            return true;
        }
        self.parked = Some(Parked {
            oid,
            reason: reason.into(),
        });
        false
    }
}

fn bounded_queue<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<Queued>, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = Vec<Queued>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "at most {QUEUE_LIMIT} queued checkpoints")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut queue = Vec::new();
            while let Some(item) = seq.next_element()? {
                if queue.len() == QUEUE_LIMIT {
                    return Err(serde::de::Error::custom(
                        "History replay queue exceeds capacity",
                    ));
                }
                queue.push(item);
            }
            Ok(queue)
        }
    }
    de.deserialize_seq(Visitor)
}

mod oid {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};

    pub(super) fn serialize<S: Serializer>(value: &Oid, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Oid, D::Error> {
        let hex = String::deserialize(de)?;
        if hex.len() != 40 {
            return Err(D::Error::custom("expected a full Git object ID"));
        }
        hex.parse().map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(value: u8) -> Anchor {
        Anchor(Oid::from_bytes(&[value; 20]).unwrap())
    }

    #[test]
    fn l3_c2c_gap_survives_detailed_budget_and_queue_capacity() {
        let mut state = Replay::default();
        for n in 1..=120 {
            state.record_parked(anchor(n), &Park::Unreadable, true);
            state.record_parked(anchor(n), &Park::Unreadable, true);
        }
        state.record_ready(anchor(121));
        for n in 122..=150 {
            state.record_ready(anchor(n));
        }
        let saved = serde_json::to_vec(&state).unwrap();
        assert!(saved.len() <= 3_584);
        let state: Replay = serde_json::from_slice(&saved).unwrap();
        assert_eq!(state.queue.len(), QUEUE_LIMIT);
        assert_eq!(state.replay_cursor, Some(anchor(136)));
        assert_eq!(
            state.queue[0].gap,
            Some(Gap {
                first: anchor(1),
                last: anchor(120)
            })
        );
    }

    #[test]
    fn l3_c2c_largest_replay_image_stays_bounded() {
        let mut state = Replay::default();
        for n in 1..=QUEUE_LIMIT as u8 {
            let missing = anchor(2 * n - 1);
            state.record_parked(missing, &Park::Unreadable, true);
            state.record_parked(missing, &Park::Unreadable, true);
            state.record_ready(anchor(2 * n));
        }
        let final_oid = anchor(100);
        state.replay_end = Some(final_oid);
        state.parked = Some(Parked {
            oid: final_oid,
            reason: ParkReason::Unreadable,
        });
        state.gap = Some(Gap {
            first: final_oid,
            last: final_oid,
        });
        state.unreadable = Some(Unverified {
            after: state.replay_cursor,
            through: state.replay_end,
        });
        let saved = serde_json::to_vec(&state).unwrap();
        println!("History maximum modeled replay JSON: {} bytes", saved.len());
        assert!(saved.len() <= 3_584);
        assert_eq!(serde_json::from_slice::<Replay>(&saved).unwrap(), state);
        state.queue.push(state.queue[0]);
        let oversized = serde_json::to_vec(&state).unwrap();
        assert!(serde_json::from_slice::<Replay>(&oversized).is_err());
    }

    #[test]
    fn l3_c2c_parked_is_retried_before_a_later_version_gets_an_explicit_gap() {
        let mut state = Replay::default();
        state.record_parked(anchor(1), &Park::Unreadable, true);
        assert_eq!(state.parked.unwrap().oid, anchor(1));
        assert_eq!(state.replay_cursor, None);
        state = serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        state.record_parked(anchor(1), &Park::Unreadable, false);
        assert_eq!(state.parked.unwrap().oid, anchor(1));
        assert_eq!(state.replay_cursor, None);
        state.record_parked(anchor(1), &Park::Unreadable, true);
        state.record_ready(anchor(2));
        assert_eq!(
            state.queue,
            [Queued {
                oid: anchor(2),
                gap: Some(Gap {
                    first: anchor(1),
                    last: anchor(1)
                }),
            }]
        );
        assert_eq!(state.parked, None);
    }
}
