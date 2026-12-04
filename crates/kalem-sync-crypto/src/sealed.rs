use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::envelope::{self, Context, SealError};

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(any(test, feature = "sim"), derive(Debug))]
pub struct Sealed {
    bytes: Arc<[u8]>,
    sha256: [u8; 32],
}

impl Sealed {
    pub fn seal(
        key: &[u8; 32],
        ctx: &Context,
        meta: &[u8],
        payload: &[u8],
    ) -> Result<Self, SealError> {
        let bytes = envelope::seal(key, ctx, meta, payload)?;
        let sha256 = Sha256::digest(&bytes).into();
        Ok(Self {
            bytes: Arc::from(bytes),
            sha256,
        })
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn single_descriptor(&self) -> (Option<[u8; 32]>, u64, u32) {
        (Some(self.sha256), self.bytes.len() as u64, 1)
    }

    #[must_use]
    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }
}
