use std::cmp::Ordering;

use crate::crypto::encoding::{from_b64url, to_b64url};
use crate::crypto::ids::{decode_id, is_ident};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub struct DeviceId(String);

impl DeviceId {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let ok = text.len() == 8
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b));
        ok.then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Stamp {
    pub counter: u64,
    pub device: DeviceId,
}

impl PartialOrd for Stamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Stamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.counter
            .cmp(&other.counter)
            .then_with(|| self.device.cmp(&other.device))
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub struct Key(String);

impl Key {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 28
            || bytes[1] != b'/'
            || (bytes[0] != b'f' && bytes[0] != b'b')
            || decode_id(&text[2..]).is_none()
        {
            return None;
        }
        Some(Self(text.to_owned()))
    }

    #[must_use]
    pub fn parse_remote(text: &str) -> Option<Self> {
        let (kind, ids) = text.split_once('/')?;
        if matches!(kind, "f" | "b") {
            return Self::parse(text);
        }
        let mut ids = ids.split('/');
        let valid_id = |id: &str| {
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        };
        ((1..=8).contains(&kind.len())
            && kind.bytes().all(|b| b.is_ascii_lowercase())
            && ids.next().is_some_and(valid_id)
            && ids.next().is_none_or(valid_id)
            && ids.next().is_none())
        .then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.0[2..]
    }

    #[must_use]
    pub fn is_blob(&self) -> bool {
        self.0.starts_with("b/")
    }

    #[must_use]
    pub fn is_file(&self) -> bool {
        self.0.starts_with("f/")
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ProofEpoch(String);

impl ProofEpoch {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        ((1..=128).contains(&text.len())
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
        .then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub const VERSION_MAX: usize = 64;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Version(String);

impl Version {
    #[must_use]
    pub fn new(text: String) -> Self {
        Self(text)
    }

    #[must_use]
    pub fn from_wire(text: &str) -> Option<Self> {
        ((1..=VERSION_MAX).contains(&text.len())
            && text.bytes().all(|byte| matches!(byte, 0x21 | 0x23..=0x7e)))
        .then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Cursor(String);

impl Cursor {
    #[must_use]
    pub fn new(text: String) -> Self {
        Self(text)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub struct B3([u8; 32]);

impl B3 {
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }

    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    #[must_use]
    pub fn to_b64url(&self) -> String {
        to_b64url(&self.0)
    }

    #[must_use]
    pub fn parse_b64url(text: &str) -> Option<Self> {
        let bytes = from_b64url(text)?;
        if bytes.len() != 32 {
            return None;
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(&bytes);
        Some(Self(out))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Millis(u64);

impl Millis {
    #[must_use]
    pub fn from_u64(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WallMillis(u64);

impl WallMillis {
    #[must_use]
    pub fn from_unix_ms(ms: u64) -> Self {
        Self(ms)
    }

    #[must_use]
    pub fn unix_ms(self) -> u64 {
        self.0
    }

    #[must_use]
    pub fn utc_day(self) -> u64 {
        self.0 / 86_400_000
    }

    #[must_use]
    pub fn from_utc_day(day: u64) -> Self {
        Self(day.saturating_mul(86_400_000))
    }

    #[must_use]
    pub fn unix_secs(self) -> u64 {
        self.0 / 1_000
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallSample {
    pub elapsed: Millis,
    pub wall: WallMillis,
}

impl WallSample {
    #[must_use]
    pub fn wall_at(sample: Option<Self>, now: Millis) -> WallMillis {
        let Some(sample) = sample else {
            return WallMillis(now.as_u64());
        };
        let moved = i128::from(now.as_u64()) - i128::from(sample.elapsed.as_u64());
        let at = (i128::from(sample.wall.0) + moved).clamp(0, i128::from(u64::MAX));
        WallMillis(u64::try_from(at).unwrap_or(u64::MAX))
    }

    #[must_use]
    pub fn elapsed_until(
        sample: Option<Self>,
        now: Millis,
        wall: WallMillis,
        bound: u64,
    ) -> Millis {
        let left = wall
            .0
            .saturating_sub(Self::wall_at(sample, now).0)
            .min(bound);
        Millis::from_u64(now.as_u64().saturating_add(left))
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(Debug))]
pub struct Ident(String);

impl Ident {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        is_ident(text).then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum IdentOf {
    Out,
    Id(Ident),
    NoId,
    Unparseable { ident: Option<Ident> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Kalem,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    Writes,
    Reads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    C0,
    C1,
    C2,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(text: &str) -> DeviceId {
        DeviceId::parse(text).expect("a test device")
    }

    #[test]
    fn device_ids_have_one_spelling() {
        assert_eq!(device("abcdefgh").as_str(), "abcdefgh");
        assert_eq!(device("23456722").as_str(), "23456722");
        for bad in [
            "",
            "abcdefg",
            "abcdefghi",
            "ABCDEFGH",
            "abcd-efg",
            "abcd efg",
        ] {
            assert_eq!(DeviceId::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn stamp_order_is_pinned() {
        let low = Stamp {
            counter: 1,
            device: device("zzzzzzzz"),
        };
        let high = Stamp {
            counter: 2,
            device: device("22222222"),
        };
        assert!(low < high);
        let digits = Stamp {
            counter: 1,
            device: device("22222222"),
        };
        let letters = Stamp {
            counter: 1,
            device: device("aaaaaaaa"),
        };
        assert!(digits < letters);
        assert_eq!(digits, digits.clone());
        assert!(letters > digits);
    }

    #[test]
    fn keys_have_one_spelling() {
        let id = "a".repeat(26);
        let file = Key::parse(&format!("f/{id}")).expect("an f/ key");
        assert!(file.is_file());
        assert_eq!(file.id(), id);
        assert_eq!(file.as_str(), format!("f/{id}"));
        let blob = Key::parse(&format!("b/{id}")).expect("a b/ key");
        assert!(!blob.is_file());
        let bad_id = "a".repeat(25);
        let long_id = "a".repeat(27);
        let upper_id = format!("{}A", "a".repeat(25));
        let spare_id = format!("{}b", "a".repeat(25));
        let space_id = format!("{} ", "a".repeat(25));
        for bad in [
            String::new(),
            format!("f/{bad_id}"),
            format!("f/{long_id}"),
            format!("k/{id}"),
            format!("f/{upper_id}"),
            format!("f/{spare_id}"),
            format!("ff{id}"),
            format!("f/{space_id}"),
        ] {
            assert_eq!(Key::parse(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_wire_version_is_1_to_64_visible_characters_without_a_quote() {
        let every: String = (0x21u8..=0x7e)
            .filter(|byte| *byte != b'"')
            .map(char::from)
            .collect();
        for good in [
            "1",
            "1043",
            "a-7",
            &"9".repeat(VERSION_MAX),
            &every[..64],
            &every[30..],
        ] {
            assert_eq!(
                Version::from_wire(good).map(|version| version.as_str().to_owned()),
                Some(good.to_owned()),
                "{good:?}"
            );
        }
        for bad in [
            String::new(),
            "9".repeat(VERSION_MAX + 1),
            "10\"43".to_owned(),
            "\"".to_owned(),
            "10 43".to_owned(),
            "10\t43".to_owned(),
            "10\u{7f}".to_owned(),
            "v\u{e9}".to_owned(),
        ] {
            assert_eq!(Version::from_wire(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn versions_and_cursors_are_opaque() {
        assert_eq!(Version::new(String::new()).as_str(), "");
        assert_eq!(Version::new("1043".to_owned()).as_str(), "1043");
        assert_eq!(Cursor::new("opaque;=".to_owned()).as_str(), "opaque;=");
        assert_ne!(Version::new("1".to_owned()), Version::new("2".to_owned()));
    }

    #[test]
    fn b3_roundtrip() {
        let hash = B3::of(b"hello");
        assert_eq!(hash.to_b64url().len(), 43);
        assert_eq!(B3::parse_b64url(&hash.to_b64url()), Some(hash));
        assert_eq!(B3::from_bytes([7u8; 32]).as_bytes(), &[7u8; 32]);
        assert_eq!(B3::parse_b64url(&"A".repeat(42)), None);
        assert_eq!(B3::parse_b64url(&"A".repeat(44)), None);
        assert_eq!(B3::parse_b64url("not base64url at all !!"), None);
    }

    #[test]
    fn millis_roundtrip() {
        assert_eq!(
            Millis::from_u64(1_793_500_000_000).as_u64(),
            1_793_500_000_000
        );
        assert!(Millis::from_u64(1) < Millis::from_u64(2));
    }

    #[test]
    fn idents_follow_the_grammar() {
        assert_eq!(
            Ident::parse("k7f3q2xd").expect("an ident").as_str(),
            "k7f3q2xd"
        );
        assert!(Ident::parse(&"a".repeat(64)).is_some());
        let long = "a".repeat(65);
        for bad in ["", long.as_str(), "ch1/scene", "a b", "a.b", "é"] {
            assert_eq!(Ident::parse(bad), None, "{bad:?}");
        }
        let id = Ident::parse("x").expect("an ident");
        assert_eq!(IdentOf::Id(id.clone()), IdentOf::Id(id));
        assert_eq!(
            IdentOf::Unparseable { ident: None },
            IdentOf::Unparseable { ident: None }
        );
        assert_ne!(IdentOf::Out, IdentOf::NoId);
    }

    #[test]
    fn enums_cover_their_values() {
        assert_ne!(Origin::Kalem, Origin::Other);
        assert_ne!(Lane::Writes, Lane::Reads);
        assert!(Class::C0 < Class::C1);
        assert!(Class::C1 < Class::C2);
    }
}
