use sha2::{Digest, Sha256};

#[must_use]
pub fn part_hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[must_use]
pub fn multipart_hash(parts: &[[u8; 32]]) -> Option<[u8; 32]> {
    let (first, rest) = parts.split_first()?;
    if rest.is_empty() {
        return Some(*first);
    }
    let mut hasher = Sha256::new();
    hasher.update(first);
    for digest in rest {
        hasher.update(digest);
    }
    Some(hasher.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_part_is_plain_sha256() {
        let digest = part_hash(b"hello");
        assert_eq!(multipart_hash(&[digest]), Some(digest));
        assert_eq!(multipart_hash(&[]), None);
    }
}
