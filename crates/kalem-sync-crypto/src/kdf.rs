use std::fmt;

use argon2::{Algorithm, Argon2, ParamsBuilder, Version};
use zeroize::Zeroizing;

use super::secret::MasterKey;

pub const SALT_LEN: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub m: u32,
    pub t: u32,
    pub p: u32,
}

impl KdfParams {
    pub fn new(alg: &str, v: u32, m: u32, t: u32, p: u32) -> Result<Self, KdfError> {
        if alg != "argon2id" || v != 19 {
            return Err(KdfError::Invalid);
        }
        let params = Self { m, t, p };
        check_floor(&params)?;
        Ok(params)
    }
}

pub const KDF_FLOOR: KdfParams = KdfParams {
    m: 65_536,
    t: 3,
    p: 4,
};

pub const KDF_CEILING: KdfParams = KdfParams {
    m: 262_144,
    t: 10,
    p: 4,
};

#[derive(Debug)]
pub enum KdfError {
    TooWeak,
    Invalid,
    Decreased,
    Argon2(argon2::Error),
}

impl fmt::Display for KdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooWeak => write!(f, "KDF settings below the floor"),
            Self::Invalid => write!(f, "KDF settings invalid for this client"),
            Self::Decreased => write!(f, "KDF settings decreased from pinned"),
            Self::Argon2(e) => write!(f, "Argon2 failed: {e}"),
        }
    }
}

impl std::error::Error for KdfError {}

pub fn salt_from_slice(bytes: &[u8]) -> Result<[u8; SALT_LEN], KdfError> {
    bytes.try_into().map_err(|_| KdfError::Invalid)
}

pub fn check_floor(params: &KdfParams) -> Result<(), KdfError> {
    if params.m < KDF_FLOOR.m || params.t < KDF_FLOOR.t || params.p != KDF_FLOOR.p {
        return Err(KdfError::TooWeak);
    }
    if params.m > KDF_CEILING.m || params.t > KDF_CEILING.t {
        return Err(KdfError::Invalid);
    }
    Ok(())
}

pub fn check_pinned(params: &KdfParams, pinned: Option<&KdfParams>) -> Result<(), KdfError> {
    check_floor(params)?;
    if let Some(pinned) = pinned
        && (params.m < pinned.m || params.t < pinned.t)
    {
        return Err(KdfError::Decreased);
    }
    Ok(())
}

pub fn argon2id(
    password: &[u8],
    salt: &[u8; SALT_LEN],
    params: &KdfParams,
) -> Result<MasterKey, KdfError> {
    check_floor(params)?;
    let mut builder = ParamsBuilder::new();
    builder
        .m_cost(params.m)
        .t_cost(params.t)
        .p_cost(params.p)
        .output_len(32);
    let params = argon2::Params::try_from(builder).map_err(KdfError::Argon2)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut tag = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password, salt, &mut tag[..])
        .map_err(KdfError::Argon2)?;
    Ok(MasterKey::from_bytes(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor() {
        assert!(check_floor(&KDF_FLOOR).is_ok());
        assert!(
            check_floor(&KdfParams {
                m: 65_535,
                t: 3,
                p: 4
            })
            .is_err()
        );
        assert!(
            check_floor(&KdfParams {
                m: 65_536,
                t: 2,
                p: 4
            })
            .is_err()
        );
        assert!(
            check_floor(&KdfParams {
                m: 65_536,
                t: 3,
                p: 3
            })
            .is_err()
        );
        assert!(
            check_floor(&KdfParams {
                m: 65_536,
                t: 3,
                p: 5
            })
            .is_err()
        );
        assert!(
            check_floor(&KdfParams {
                m: 131_072,
                t: 4,
                p: 4
            })
            .is_ok()
        );
    }

    #[test]
    fn pinning_never_decreases() {
        let pinned = KdfParams {
            m: 131_072,
            t: 4,
            p: 4,
        };
        assert!(check_pinned(&KDF_FLOOR, None).is_ok());
        assert!(check_pinned(&pinned, Some(&pinned)).is_ok());
        assert!(check_pinned(&KDF_FLOOR, Some(&pinned)).is_err());
        assert!(
            check_pinned(
                &KdfParams {
                    m: 131_072,
                    t: 3,
                    p: 4
                },
                Some(&pinned)
            )
            .is_err()
        );
        assert!(
            check_pinned(
                &KdfParams {
                    m: 262_144,
                    t: 4,
                    p: 4
                },
                Some(&pinned)
            )
            .is_ok()
        );
    }

    #[test]
    fn ceiling() {
        assert_eq!(
            (KDF_CEILING.m, KDF_CEILING.t, KDF_CEILING.p),
            (262_144, 10, 4)
        );
        assert!(check_floor(&KDF_CEILING).is_ok());
        for params in [
            KdfParams {
                m: 262_145,
                t: 3,
                p: 4,
            },
            KdfParams {
                m: 65_536,
                t: 11,
                p: 4,
            },
            KdfParams {
                m: u32::MAX,
                t: u32::MAX,
                p: 4,
            },
        ] {
            assert!(
                matches!(check_floor(&params), Err(KdfError::Invalid)),
                "{params:?} must be refused, never attempted"
            );
            assert!(
                matches!(
                    argon2id(&[0u8; 8], &[0u8; SALT_LEN], &params),
                    Err(KdfError::Invalid)
                ),
                "{params:?} must not reach Argon2"
            );
        }
        for p in [3, 5] {
            assert!(
                matches!(
                    check_floor(&KdfParams { m: 65_536, t: 3, p }),
                    Err(KdfError::TooWeak)
                ),
                "p = {p} must fail"
            );
        }
    }

    #[test]
    fn over_ceiling_is_invalid_never_pinned() {
        let pinned = KdfParams {
            m: 131_072,
            t: 4,
            p: 4,
        };
        let over = KdfParams {
            m: 262_145,
            t: 10,
            p: 4,
        };
        assert!(matches!(
            check_pinned(&over, Some(&pinned)),
            Err(KdfError::Invalid)
        ));
        assert!(matches!(
            check_pinned(&over, Some(&KDF_CEILING)),
            Err(KdfError::Invalid)
        ));
        assert!(check_pinned(&pinned, Some(&pinned)).is_ok());
    }

    #[test]
    fn salt_is_exactly_16_bytes() {
        assert!(salt_from_slice(&[0u8; 16]).is_ok());
        assert!(matches!(
            salt_from_slice(&[0u8; 15]),
            Err(KdfError::Invalid)
        ));
        assert!(matches!(
            salt_from_slice(&[0u8; 17]),
            Err(KdfError::Invalid)
        ));
        assert!(matches!(salt_from_slice(&[]), Err(KdfError::Invalid)));
    }

    #[test]
    fn params_parse_refuses_not_argon2id_v19() {
        assert!(KdfParams::new("argon2id", 19, 65_536, 3, 4).is_ok());
        for (alg, v) in [
            ("argon2i", 19),
            ("argon2d", 19),
            ("bcrypt", 19),
            ("", 19),
            ("argon2id", 16),
            ("argon2id", 18),
            ("argon2id", 20),
            ("argon2id", 0),
        ] {
            assert!(
                matches!(KdfParams::new(alg, v, 65_536, 3, 4), Err(KdfError::Invalid)),
                "alg {alg:?} v {v} must be refused"
            );
        }
        assert!(matches!(
            KdfParams::new("argon2id", 19, 65_535, 3, 4),
            Err(KdfError::TooWeak)
        ));
    }
}
