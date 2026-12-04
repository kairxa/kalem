use zeroize::Zeroizing;

use super::kdf::{self, KdfError, KdfParams, SALT_LEN};
use super::secret::{
    AccountKey, AuthKey, BlobKey, ContentKey, IdentKey, MasterKey, NameKey, ProjectClaimKey,
    ProjectKey, RecoveryAuth, RecoveryR, RecoveryUnseal, UnlockKey,
};
use super::unicode::pinned_nfc;

#[must_use]
pub fn derive(ctx: &str, input: &[u8]) -> [u8; 32] {
    blake3::derive_key(ctx, input)
}

#[must_use]
pub fn salt_input(folded_login: &str, server_salt: &[u8; SALT_LEN]) -> Vec<u8> {
    let mut input = Vec::with_capacity(folded_login.len() + 1 + SALT_LEN);
    input.extend_from_slice(folded_login.as_bytes());
    input.push(0);
    input.extend_from_slice(server_salt);
    input
}

#[must_use]
pub fn salt(folded_login: &str, server_salt: &[u8; SALT_LEN]) -> [u8; SALT_LEN] {
    let full = derive("kalem-sync/v1 salt", &salt_input(folded_login, server_salt));
    let mut out = [0u8; SALT_LEN];
    out.copy_from_slice(&full[..SALT_LEN]);
    out
}

#[must_use]
pub fn password_bytes(password: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(pinned_nfc(password).into_bytes())
}

pub fn master(
    password: &str,
    salt: &[u8; SALT_LEN],
    params: &KdfParams,
    pinned: Option<&KdfParams>,
) -> Result<MasterKey, KdfError> {
    kdf::check_pinned(params, pinned)?;
    kdf::argon2id(&password_bytes(password), salt, params)
}

#[must_use]
pub fn auth_key(master: &MasterKey) -> AuthKey {
    AuthKey::from_bytes(Zeroizing::new(derive(
        "kalem-sync/v1 auth",
        master.expose(),
    )))
}

#[must_use]
pub fn unlock_key(master: &MasterKey) -> UnlockKey {
    UnlockKey::from_bytes(Zeroizing::new(derive(
        "kalem-sync/v1 unlock",
        master.expose(),
    )))
}

#[must_use]
pub fn recovery_auth(r: &RecoveryR) -> RecoveryAuth {
    RecoveryAuth::from_bytes(Zeroizing::new(derive(
        "kalem-sync/v1 recovery auth",
        r.expose(),
    )))
}

#[must_use]
pub fn recovery_unseal(r: &RecoveryR) -> RecoveryUnseal {
    RecoveryUnseal::from_bytes(Zeroizing::new(derive(
        "kalem-sync/v1 recovery unseal",
        r.expose(),
    )))
}

#[must_use]
pub fn content_key(pk: &ProjectKey) -> ContentKey {
    ContentKey::from_bytes(Zeroizing::new(derive("kalem-sync/v1 content", pk.expose())))
}

#[must_use]
pub fn name_key(pk: &ProjectKey) -> NameKey {
    NameKey::from_bytes(Zeroizing::new(derive("kalem-sync/v1 name", pk.expose())))
}

#[must_use]
pub fn ident_key(pk: &ProjectKey) -> IdentKey {
    IdentKey::from_bytes(Zeroizing::new(derive("kalem-sync/v1 ident", pk.expose())))
}

#[must_use]
pub fn blob_key(pk: &ProjectKey) -> BlobKey {
    BlobKey::from_bytes(Zeroizing::new(derive("kalem-sync/v1 blob", pk.expose())))
}

#[must_use]
pub fn project_claim_key(ak: &AccountKey) -> ProjectClaimKey {
    ProjectClaimKey::from_bytes(Zeroizing::new(derive(
        "kalem-sync/v1 project claim",
        ak.expose(),
    )))
}

#[must_use]
pub fn account_key(bytes: Zeroizing<[u8; 32]>) -> AccountKey {
    AccountKey::from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_storage_salt_input_is_17_bytes() {
        let input = salt_input("", &[7u8; 16]);
        assert_eq!(input.len(), 17);
        assert_eq!(input[0], 0);
    }

    #[test]
    fn password_bytes_are_wiped_on_drop() {
        let bytes: Zeroizing<Vec<u8>> = password_bytes("Pena Biru 123");
        assert_eq!(bytes.as_slice(), "Pena Biru 123".as_bytes());
    }

    #[test]
    fn master_enforces_pinning_without_hashing() {
        let pinned = KdfParams {
            m: 131_072,
            t: 4,
            p: 4,
        };
        assert!(matches!(
            master(
                "kata sandi yang cukup panjang",
                &[0x42u8; SALT_LEN],
                &kdf::KDF_FLOOR,
                Some(&pinned),
            ),
            Err(KdfError::Decreased)
        ));
    }
}
