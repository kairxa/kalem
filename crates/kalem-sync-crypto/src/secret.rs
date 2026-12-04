pub use zeroize::Zeroizing;

macro_rules! secret {
    ($name:ident, $n:expr, $doc:expr) => {
        #[doc = $doc]
        pub struct $name(Zeroizing<[u8; $n]>);

        impl $name {
            #[must_use]
            pub fn from_bytes(bytes: Zeroizing<[u8; $n]>) -> Self {
                Self(bytes)
            }

            #[must_use]
            pub fn expose(&self) -> &[u8; $n] {
                &self.0
            }
        }
    };
}

secret!(
    MasterKey,
    32,
    "Argon2id's 32-byte tag (CONTRACT §8.1 `master`). Never leaves memory."
);
secret!(
    AuthKey,
    32,
    "`authKey`: the sign-in value. Leaves the device to sign in (CONTRACT §8.1)."
);
secret!(
    UnlockKey,
    32,
    "`unlockKey`: seals `wrap-pw`. Never leaves the device."
);
secret!(
    RecoveryAuth,
    32,
    "`recoveryAuth`: the recovery-begin value. Leaves the device only to recover."
);
secret!(
    RecoveryUnseal,
    32,
    "`recoveryUnseal`: seals `wrap-rec`. Never leaves the device."
);
secret!(
    RecoveryR,
    16,
    "The recovery key R (16 bytes): the 28 displayed characters' whole content."
);

secret!(
    AccountKey,
    32,
    "The account key (AK): seals `project` and `device`. In the OS keychain.\n\n```compile_fail\n# use kalem_sync_crypto::secret::AccountKey;\nlet _ = AccountKey::from_bytes([0u8; 32]);\n```"
);
secret!(
    ProjectKey,
    32,
    "A project's key (PK): feeds the content, name, ident, and blob subkeys."
);
secret!(
    ContentKey,
    32,
    "A project's content subkey: seals `file`, `blob`, `hist`, and `lock`."
);
secret!(
    NameKey,
    32,
    "A project's name subkey: keys the `oid` hash. Never seals anything."
);
secret!(
    IdentKey,
    32,
    "A project's ident subkey: keys the `iid` hash (CONTRACT v0.6, OPEN K8). Never seals anything."
);
secret!(
    BlobKey,
    32,
    "A project's blob subkey: keys the `bid` hash. Never seals anything."
);
secret!(
    ProjectClaimKey,
    32,
    "An account's project-claim subkey: keys the blinded `projectClaim` MAC (CONTRACT v0.15 §8.1–§8.2). Never seals anything."
);

pub fn random_array<const N: usize>() -> Result<Zeroizing<[u8; N]>, getrandom::Error> {
    let mut out = Zeroizing::new([0u8; N]);
    getrandom::fill(&mut *out)?;
    Ok(out)
}

#[must_use]
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_key_from_wrapped_bytes_keeps_its_move() {
        let key = AccountKey::from_bytes(Zeroizing::new([0x77u8; 32]));
        assert_eq!(key.expose(), &[0x77u8; 32]);
    }
}
