use git2::Oid;

use super::Disk;
use super::frontmatter;
use crate::store::hash;
use crate::{Error, Result};

pub const MAX_GUARDED_READ_BYTES: u64 = 24 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardedOutcome {
    Written { durability_warning: bool },
    Stale,
}

pub fn head_contains_exact(store: &mut crate::git::Store, rel: &str, disk_bytes: &[u8]) -> bool {
    let Some(head) = store.head() else {
        return false;
    };
    let Ok(tree) = store.tree_of(head) else {
        return false;
    };
    let Ok(files) = store.files_at(tree) else {
        return false;
    };
    let Some((_, oid)) = files.into_iter().find(|(path, _)| path == rel) else {
        return false;
    };
    Oid::hash_object(git2::ObjectType::Blob, disk_bytes).ok() == Some(oid)
}

pub fn verify_doc_disk_target(
    disk: &Disk,
    rel: &str,
    expected_hash: &str,
    expected_id: &str,
) -> Result<Option<Vec<u8>>> {
    let Some(bytes) = disk.read_regular_max_opt(rel, MAX_GUARDED_READ_BYTES)? else {
        return Ok(None);
    };
    if hash(&bytes) != expected_hash {
        return Ok(None);
    }
    let Ok((_, front)) = frontmatter::parse(&bytes) else {
        return Ok(None);
    };
    if front.id.as_deref() != Some(expected_id) {
        return Ok(None);
    }
    Ok(Some(bytes))
}

pub fn verify_raw_disk_target(
    disk: &Disk,
    rel: &str,
    expected_hash: &str,
) -> Result<Option<Vec<u8>>> {
    let Some(bytes) = disk.read_regular_max_opt(rel, MAX_GUARDED_READ_BYTES)? else {
        return Ok(None);
    };
    if hash(&bytes) != expected_hash {
        return Ok(None);
    }
    Ok(Some(bytes))
}

pub fn replace_guarded(
    disk: &mut Disk,
    rel: &str,
    out_bytes: &[u8],
    check: &mut dyn FnMut(&Disk) -> bool,
) -> Result<GuardedOutcome> {
    let abs = disk.checked_abs(rel)?;
    let write_res = disk
        .fs
        .write_replace_strict_guarded(&abs, out_bytes, &mut || check(disk));
    match write_res {
        Ok(true) => {
            disk.record_write(rel, abs, out_bytes);
            Ok(GuardedOutcome::Written {
                durability_warning: false,
            })
        }
        Ok(false) => Ok(GuardedOutcome::Stale),
        Err(err) => {
            let recon_cap = MAX_GUARDED_READ_BYTES.max(out_bytes.len() as u64);
            let landed = disk
                .read_regular_max_opt(rel, recon_cap)
                .ok()
                .flatten()
                .is_some_and(|b| b == out_bytes);
            if landed {
                disk.record_write(rel, abs, out_bytes);
                Ok(GuardedOutcome::Written {
                    durability_warning: true,
                })
            } else {
                Err(err)
            }
        }
    }
}

pub fn create_new_guarded(
    disk: &mut Disk,
    rel: &str,
    out_bytes: &[u8],
    check: &mut dyn FnMut(&Disk) -> bool,
) -> Result<GuardedOutcome> {
    let abs = disk.checked_abs(rel)?;
    let write_res = disk
        .fs
        .write_new_strict_guarded(&abs, out_bytes, &mut || check(disk));
    match write_res {
        Ok(true) => {
            disk.record_write(rel, abs, out_bytes);
            Ok(GuardedOutcome::Written {
                durability_warning: false,
            })
        }
        Ok(false) => Ok(GuardedOutcome::Stale),
        Err(Error::AlreadyExists(_)) => Ok(GuardedOutcome::Stale),
        Err(err) => {
            let recon_cap = MAX_GUARDED_READ_BYTES.max(out_bytes.len() as u64);
            let landed = disk
                .read_regular_max_opt(rel, recon_cap)
                .ok()
                .flatten()
                .is_some_and(|b| b == out_bytes);
            if landed {
                disk.record_write(rel, abs, out_bytes);
                Ok(GuardedOutcome::Written {
                    durability_warning: true,
                })
            } else {
                Err(err)
            }
        }
    }
}
