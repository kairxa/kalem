use super::encoding::{from_b32, to_b32};
use super::secret::{BlobKey, IdentKey, NameKey, ProjectClaimKey};
use super::unicode::fold_path;

#[must_use]
pub fn oid(name_key: &NameKey, path: &str) -> String {
    let hash = blake3::keyed_hash(name_key.expose(), fold_path(path).as_bytes());
    to_b32(&hash.as_bytes()[..16])
}

#[must_use]
pub fn iid(ident_key: &IdentKey, ident: &str) -> String {
    let hash = blake3::keyed_hash(ident_key.expose(), ident.as_bytes());
    to_b32(&hash.as_bytes()[..16])
}

#[must_use]
pub fn is_ident(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[must_use]
pub fn bid(blob_key: &BlobKey, content: &[u8]) -> String {
    let hash = blake3::keyed_hash(blob_key.expose(), content);
    to_b32(&hash.as_bytes()[..16])
}

#[must_use]
pub fn project_claim(claim_key: &ProjectClaimKey, project_id: &str) -> String {
    blake3::keyed_hash(claim_key.expose(), project_id.as_bytes())
        .to_hex()
        .to_string()
}

#[must_use]
pub fn encode_id(bytes: &[u8; 16]) -> String {
    to_b32(bytes)
}

#[must_use]
pub fn decode_id(text: &str) -> Option<[u8; 16]> {
    if text.len() != 26 {
        return None;
    }
    let bytes = from_b32(text)?;
    if bytes.len() != 16 {
        return None;
    }
    let mut out = [0u8; 16];
    out.copy_from_slice(&bytes);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::derive::{ident_key, name_key};
    use crate::secret::ProjectKey;

    fn pk() -> ProjectKey {
        ProjectKey::from_bytes(zeroize::Zeroizing::new([0x5au8; 32]))
    }

    fn is_key_id(id: &str) -> bool {
        id.len() == 26
            && id[..25]
                .bytes()
                .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
            && b"aeimquy4".contains(&id.as_bytes()[25])
    }

    #[test]
    fn iid_never_folds_and_never_meets_oid() {
        let pk = pk();
        let (ik, nk) = (ident_key(&pk), name_key(&pk));
        assert_ne!(iid(&ik, "ABC"), iid(&ik, "abc"));
        assert_ne!(iid(&ik, "k7f3q2xd"), oid(&nk, "k7f3q2xd"));
        assert_eq!(iid(&ik, "k7f3q2xd"), "mo2dxysbunrssrfwhtnxvqg7ga");
        assert_eq!(iid(&ik, "ABC"), "6jvgmk3jv3s5vm46ckcoyt6pse");
        let long = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        for ident in ["k7f3q2xd", "a", long, "Scene_01", "a-b", "ABC", "abc"] {
            assert!(is_ident(ident), "{ident}");
            let id = iid(&ik, ident);
            assert!(is_key_id(&id), "{ident}: {id}");
            assert!(decode_id(&id).is_some(), "{ident}: one spelling");
        }
    }

    #[test]
    fn ident_grammar() {
        let long = "a".repeat(64);
        assert!(is_ident(&long));
        assert!(!is_ident(&format!("{long}a")), "65 characters");
        for bad in ["", "ch1/scene", "a b", "a.b", "é", "a\u{0}", "Ａ"] {
            assert!(!is_ident(bad), "{bad:?}");
        }
    }

    #[test]
    fn id_roundtrip_and_one_spelling() {
        let id = encode_id(&[0xabu8; 16]);
        assert_eq!(id.len(), 26);
        assert_eq!(decode_id(&id).as_ref(), Some(&[0xabu8; 16]));
        assert_eq!(decode_id(&id.to_ascii_uppercase()), None);
        assert_eq!(decode_id(&format!("{id}=")), None);
        assert_eq!(decode_id(&id[..25]), None);
    }

    #[test]
    fn project_claim_is_64_lowercase_hex_and_key_scoped() {
        use crate::derive::project_claim_key;
        use crate::secret::{AccountKey, Zeroizing};
        let ak1 = AccountKey::from_bytes(Zeroizing::new([0x11u8; 32]));
        let ak2 = AccountKey::from_bytes(Zeroizing::new([0x22u8; 32]));
        let k1 = project_claim_key(&ak1);
        let k2 = project_claim_key(&ak2);
        let c1 = project_claim(&k1, "k7f3q2xd");
        assert_eq!(c1.len(), 64);
        assert!(c1.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        assert_eq!(c1, project_claim(&k1, "k7f3q2xd"));
        assert_ne!(c1, project_claim(&k2, "k7f3q2xd"));
        assert_ne!(project_claim(&k1, "ABC"), project_claim(&k1, "abc"));
    }
}
