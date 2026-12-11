use rand::RngExt;
use unicode_normalization::UnicodeNormalization;

const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
const LETTERS: &[u8] = b"abcdefghjkmnpqrstvwxyz";
pub const ID_LEN: usize = 8;

#[cfg(any(test, feature = "test-hooks"))]
thread_local! {
    static SEEDED: std::cell::RefCell<Option<u64>> = const { std::cell::RefCell::new(None) };
}

#[cfg(any(test, feature = "test-hooks"))]
pub fn seed_ids_for_test(seed: u64) {
    SEEDED.with(|s| *s.borrow_mut() = Some(seed));
}

#[cfg(any(test, feature = "test-hooks"))]
pub fn clear_seeded_ids() {
    SEEDED.with(|s| *s.borrow_mut() = None);
}

#[cfg(any(test, feature = "test-hooks"))]
fn splitmix_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(any(test, feature = "test-hooks"))]
fn seeded_candidate() -> String {
    SEEDED.with(|s| {
        let mut borrowed = s.borrow_mut();
        let state = borrowed.as_mut().expect("seeded while set");
        let mut id = String::with_capacity(ID_LEN);
        id.push(LETTERS[splitmix_next(state) as usize % LETTERS.len()] as char);
        for _ in 1..ID_LEN {
            id.push(ALPHABET[splitmix_next(state) as usize % ALPHABET.len()] as char);
        }
        id
    })
}

#[cfg(any(test, feature = "test-hooks"))]
fn seeded_on() -> bool {
    SEEDED.with(|s| s.borrow().is_some())
}

pub fn new_id(taken: impl Fn(&str) -> bool) -> String {
    #[cfg(any(test, feature = "test-hooks"))]
    if seeded_on() {
        loop {
            let id = seeded_candidate();
            if !taken(&id) {
                return id;
            }
        }
    }
    let mut rng = rand::rng();
    loop {
        let mut id = String::with_capacity(ID_LEN);
        id.push(LETTERS[rng.random_range(0..LETTERS.len())] as char);
        for _ in 1..ID_LEN {
            id.push(ALPHABET[rng.random_range(0..ALPHABET.len())] as char);
        }
        if !taken(&id) {
            return id;
        }
    }
}

pub fn folder_id_for_path(path: &str, taken: impl Fn(&str) -> bool) -> String {
    let folded: String = path.nfc().collect::<String>().to_lowercase();
    let mut n = 0u32;
    loop {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"kalem folder id 1\n");
        hasher.update(folded.as_bytes());
        if n > 0 {
            hasher.update(b"\n");
            hasher.update(&n.to_le_bytes());
        }
        let bytes = hasher.finalize();
        let bytes = bytes.as_bytes();
        let mut id = String::with_capacity(ID_LEN);
        id.push(LETTERS[bytes[0] as usize % LETTERS.len()] as char);
        for i in 1..ID_LEN {
            id.push(ALPHABET[bytes[i] as usize % ALPHABET.len()] as char);
        }
        if !taken(&id) {
            return id;
        }
        n += 1;
    }
}

pub fn is_id(s: &str) -> bool {
    s.len() == ID_LEN && s.bytes().all(|b| ALPHABET.contains(&b))
}

pub const MAX_DISK_ID: usize = 64;

pub fn is_valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_DISK_ID
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn ids_are_8_base32_chars_starting_with_a_letter() {
        for _ in 0..1000 {
            let id = new_id(|_| false);
            assert!(is_id(&id), "{id}");
            assert!(id.as_bytes()[0].is_ascii_lowercase());
        }
    }

    #[test]
    fn disk_ids_must_be_filename_safe() {
        for ok in ["k7f3q2xd", "Scene_01", "a-b"] {
            assert!(is_valid(ok), "{ok}");
        }
        for bad in [
            "",
            "ch1/scene",
            "2024-01-01T10:00",
            "x/../../evil",
            "a b",
            "é",
        ] {
            assert!(!is_valid(bad), "{bad}");
        }
        assert!(!is_valid(&"a".repeat(MAX_DISK_ID + 1)));
    }

    #[test]
    fn taken_ids_are_skipped() {
        let mut seen = HashSet::new();
        for _ in 0..2000 {
            let id = new_id(|s| seen.contains(s));
            assert!(seen.insert(id));
        }
    }

    #[test]
    fn folder_ids_derive_from_the_folded_path() {
        let a = folder_id_for_path("manuscript/Epilog", |_| false);
        assert!(is_id(&a), "{a}");
        assert_eq!(a, folder_id_for_path("manuscript/Epilog", |_| false));
        assert_eq!(
            a,
            folder_id_for_path("manuscript/EPILOG", |_| false),
            "case folds",
        );
        assert_eq!(
            folder_id_for_path("manuscript/Caf\u{e9}", |_| false),
            folder_id_for_path("manuscript/Cafe\u{301}", |_| false),
            "NFC folds",
        );
        assert_ne!(
            a,
            folder_id_for_path("manuscript/Prolog", |_| false),
            "distinct per path",
        );
        let b = folder_id_for_path("manuscript/Epilog", |s| s == a);
        assert!(is_id(&b), "{b}");
        assert_ne!(b, a, "a collision rehashes");
        assert_eq!(
            b,
            folder_id_for_path("manuscript/Epilog", |s| s == a),
            "the rehash is stable",
        );
    }

    #[test]
    fn example_ids_from_the_docs_are_valid() {
        for id in ["k7f3q2xd", "m4ta8ke1", "r8w1n0te", "c2m9v4pa", "p3x8c1qe"] {
            assert!(is_id(id), "{id}");
        }
        assert!(!is_id("K7F3Q2XD"));
        assert!(!is_id("short"));
    }
}
