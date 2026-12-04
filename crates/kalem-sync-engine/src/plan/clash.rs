use crate::model::{B3, Key, Stamp, Version};
use crate::remote::Current;
#[cfg(test)]
use crate::remote::Listed;
use crate::state::Entry;

use super::types::Resend;
use super::verify::descends;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clash {
    FastForward,
    Adopt,
    KeepOurs,
    TakeTheirs,
}

#[must_use]
pub fn plan_clash(
    remote_base: &Option<Stamp>,
    remote_blake3: &B3,
    local_blake3: &B3,
    resend: &Option<Resend>,
    held: bool,
) -> Clash {
    if held {
        return Clash::TakeTheirs;
    }
    if let Some(out) = resend
        && remote_base == &Some(out.stamp.clone())
    {
        if out.blake3.as_ref() == Some(local_blake3) {
            return Clash::FastForward;
        }
        return Clash::KeepOurs;
    }
    if remote_blake3 == local_blake3 {
        return Clash::Adopt;
    }
    Clash::KeepOurs
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum After412 {
    Adopted { version: Version },
    DropDoubt,
    Missing,
    Get,
}

#[must_use]
pub fn after_412(
    current: &Current,
    resend: &Option<Resend>,
    entry_version: Option<&Version>,
) -> After412 {
    match current {
        Current::Known(Some(listed)) => {
            if let Some(out) = resend
                && out.matches_descriptor(listed.hash, listed.size, listed.parts)
            {
                return After412::Adopted {
                    version: listed.version.clone(),
                };
            }
            if let Some(wanted) = entry_version
                && &listed.version == wanted
            {
                return After412::DropDoubt;
            }
            After412::Get
        }
        Current::Known(None) => After412::Missing,
        Current::Unknown => After412::Get,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterGet {
    Stale,
    Plan,
}

#[must_use]
pub fn after_get(
    fetched_version: &Version,
    if_match_named: &Version,
    fetched_stamp: &Stamp,
    fetched_base: &Option<Stamp>,
    rebased_on: Option<&Stamp>,
    require_base: bool,
) -> AfterGet {
    if fetched_version == if_match_named {
        return AfterGet::Stale;
    }
    match rebased_on {
        Some(base) => {
            if descends(fetched_stamp, fetched_base, base, require_base) {
                AfterGet::Plan
            } else {
                AfterGet::Stale
            }
        }
        None => AfterGet::Plan,
    }
}

#[must_use]
pub fn may_replan(key: &Key, replanned: &std::collections::BTreeSet<Key>) -> bool {
    !replanned.contains(key)
}

#[must_use]
pub fn own_write(
    fetched_stamp: &Stamp,
    entry: Option<&Entry>,
    resend: &Option<Resend>,
    ours: &crate::model::DeviceId,
    lease: u64,
) -> bool {
    if let Some(out) = resend
        && fetched_stamp == &out.stamp
    {
        return true;
    }
    entry.is_some_and(|entry| {
        fetched_stamp.device == *ours
            && fetched_stamp.counter > entry.stamp.counter
            && fetched_stamp.counter <= lease
    })
}

#[must_use]
#[cfg(test)]
pub fn listed(key: Key, version: &str, hash: Option<[u8; 32]>) -> Listed {
    Listed {
        key,
        version: Version::new(version.to_owned()),
        size: 10,
        hash,
        parts: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{B3, DeviceId};

    fn device(text: &str) -> DeviceId {
        DeviceId::parse(text).expect("a device")
    }

    fn stamp(counter: u64) -> Stamp {
        Stamp {
            counter,
            device: device("abcdefgh"),
        }
    }

    fn resend() -> Resend {
        Resend {
            stamp: stamp(7),
            blake3: Some(B3::of(b"ours")),
            sha256: [9u8; 32],
            size: 10,
            parts: 1,
        }
    }

    fn key() -> Key {
        Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key")
    }

    #[test]
    fn clashes_follow_the_three_steps() {
        let out = resend();
        assert_eq!(
            plan_clash(
                &Some(stamp(7)),
                &B3::of(b"theirs"),
                &B3::of(b"ours"),
                &Some(out.clone()),
                false
            ),
            Clash::FastForward
        );
        assert_eq!(
            plan_clash(
                &Some(stamp(7)),
                &B3::of(b"theirs"),
                &B3::of(b"edited"),
                &Some(out),
                false
            ),
            Clash::KeepOurs
        );
        assert_eq!(
            plan_clash(
                &Some(stamp(3)),
                &B3::of(b"same"),
                &B3::of(b"same"),
                &None,
                false
            ),
            Clash::Adopt
        );
        assert_eq!(
            plan_clash(
                &Some(stamp(3)),
                &B3::of(b"theirs"),
                &B3::of(b"ours"),
                &None,
                true
            ),
            Clash::TakeTheirs
        );
    }

    #[test]
    fn a_412_adopts_drops_or_gets() {
        let out = resend();
        let current = Current::Known(Some(listed(key(), "12", Some([9u8; 32]))));
        assert!(matches!(
            after_412(&current, &Some(out), Some(&Version::new("11".to_owned())),),
            After412::Adopted { .. }
        ));
        let current = Current::Known(Some(listed(key(), "11", None)));
        assert_eq!(
            after_412(&current, &None, Some(&Version::new("11".to_owned()))),
            After412::DropDoubt
        );
        assert_eq!(
            after_412(&Current::Known(None), &None, None),
            After412::Missing
        );
        assert_eq!(after_412(&Current::Unknown, &None, None), After412::Get);
        let current = Current::Known(Some(listed(key(), "12", None)));
        assert_eq!(
            after_412(&current, &None, Some(&Version::new("11".to_owned()))),
            After412::Get
        );
    }

    #[test]
    fn row_match_needs_hash_size_and_parts() {
        let out = resend();
        for (hash, size, parts, landed) in [
            (Some([9; 32]), 10, 1, true),
            (None, 10, 1, false),
            (Some([8; 32]), 10, 1, false),
            (Some([9; 32]), 11, 1, false),
            (Some([9; 32]), 10, 2, false),
        ] {
            let mut row = listed(key(), "12", hash);
            row.size = size;
            row.parts = parts;
            let current = Current::Known(Some(row));
            assert_eq!(
                matches!(
                    after_412(&current, &Some(out.clone()), None),
                    After412::Adopted { .. }
                ),
                landed,
                "hash={hash:?}, size={size}, parts={parts}"
            );
        }
    }

    #[test]
    fn a_stale_get_sends_no_put_and_a_newer_write_is_planned() {
        let named = Version::new("11".to_owned());
        assert_eq!(
            after_get(
                &Version::new("11".to_owned()),
                &named,
                &stamp(9),
                &Some(stamp(8)),
                Some(&stamp(8)),
                false,
            ),
            AfterGet::Stale
        );
        assert_eq!(
            after_get(
                &Version::new("12".to_owned()),
                &named,
                &stamp(9),
                &Some(stamp(1)),
                Some(&stamp(8)),
                false,
            ),
            AfterGet::Stale
        );
        assert_eq!(
            after_get(
                &Version::new("12".to_owned()),
                &named,
                &stamp(9),
                &None,
                Some(&stamp(8)),
                true,
            ),
            AfterGet::Stale
        );
        assert_eq!(
            after_get(
                &Version::new("12".to_owned()),
                &named,
                &stamp(9),
                &Some(stamp(8)),
                Some(&stamp(8)),
                true,
            ),
            AfterGet::Plan
        );
    }

    #[test]
    fn one_412_replan_per_key_per_fetch() {
        let k = key();
        let empty = std::collections::BTreeSet::new();
        assert!(may_replan(&k, &empty));
        let done = std::collections::BTreeSet::from([k.clone()]);
        assert!(!may_replan(&k, &done));
    }
}
