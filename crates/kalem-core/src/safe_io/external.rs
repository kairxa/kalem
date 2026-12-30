use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use super::dir_identity;
#[cfg(not(unix))]
use super::is_unsafe_link_or_junction;

pub struct VerifiedExternalDest {
    pub canon_parent: PathBuf,
    pub file_name: std::ffi::OsString,
    #[cfg(unix)]
    parent_fd: std::os::fd::OwnedFd,
    #[cfg(unix)]
    pub parent_identity: (u64, u64),
}

#[cfg(unix)]
fn check_leaf_at(parent_fd: std::os::fd::RawFd, name: &std::ffi::CStr) -> io::Result<()> {
    let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: parent_fd is a valid open directory fd, name is NUL-terminated, st is writable.
    let rc = unsafe {
        libc::fstatat(
            parent_fd,
            name.as_ptr(),
            st.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if rc != 0 {
        let err = io::Error::last_os_error();
        return if err.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(err)
        };
    }
    // SAFETY: fstatat succeeded and initialized st.
    let mode = unsafe { st.assume_init().st_mode } & libc::S_IFMT;
    if mode == libc::S_IFLNK {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to write through a symlink or junction",
        ));
    }
    if mode != libc::S_IFREG {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination is not a regular file",
        ));
    }
    Ok(())
}

impl VerifiedExternalDest {
    pub fn prepare(dest: &Path) -> io::Result<Self> {
        let parent = dest
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent folder"))?;
        let file_name = dest
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?
            .to_os_string();
        let canon_parent = std::fs::canonicalize(parent)?;
        #[cfg(unix)]
        {
            use std::ffi::CString;
            use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
            use std::os::unix::ffi::OsStrExt;

            let c_parent = CString::new(canon_parent.as_os_str().as_bytes())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in parent path"))?;
            let c_name = CString::new(file_name.as_bytes())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in file name"))?;
            let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
            // SAFETY: c_parent is a valid NUL-terminated path; open returns a new fd or -1.
            let raw_fd = unsafe { libc::open(c_parent.as_ptr(), flags) };
            if raw_fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: raw_fd is a newly opened owned file descriptor.
            let parent_fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
            let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
            // SAFETY: parent_fd is open and st is writable.
            if unsafe { libc::fstat(parent_fd.as_raw_fd(), st.as_mut_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: fstat succeeded and initialized st.
            let st = unsafe { st.assume_init() };
            #[cfg(target_vendor = "apple")]
            let parent_identity = (st.st_dev as u64, st.st_ino);
            #[cfg(not(target_vendor = "apple"))]
            let parent_identity = (st.st_dev, st.st_ino);
            check_leaf_at(parent_fd.as_raw_fd(), &c_name)?;
            Ok(Self {
                canon_parent,
                file_name,
                parent_fd,
                parent_identity,
            })
        }
        #[cfg(not(unix))]
        {
            let out = Self {
                canon_parent,
                file_name,
            };
            out.check_leaf()?;
            Ok(out)
        }
    }

    pub fn path(&self) -> PathBuf {
        self.canon_parent.join(&self.file_name)
    }

    #[cfg(unix)]
    fn verify_parent_identity(&self) -> io::Result<()> {
        if dir_identity(&self.canon_parent)? != self.parent_identity {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "destination folder changed during backup export",
            ));
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn check_leaf(&self) -> io::Result<()> {
        let canon_dest = self.path();
        if is_unsafe_link_or_junction(&canon_dest)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "refusing to write through a symlink or junction",
            ));
        }
        match std::fs::symlink_metadata(&canon_dest) {
            Ok(meta) if !meta.file_type().is_file() => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "destination is not a regular file",
            )),
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

pub fn write_external_file_from_staged(staged: &Path, dest: &Path) -> io::Result<()> {
    let verified = VerifiedExternalDest::prepare(dest)?;
    write_external_file_from_staged_verified(staged, &verified)
}

#[cfg(unix)]
pub fn write_external_file_from_staged_verified(
    staged: &Path,
    verified: &VerifiedExternalDest,
) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;

    let pfd = verified.parent_fd.as_raw_fd();
    let c_dest = CString::new(verified.file_name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in file name"))?;
    verified.verify_parent_identity()?;
    check_leaf_at(pfd, &c_dest)?;

    let mut c_tmp = None;
    let mut tmp_file = None;
    let open_flags =
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    for attempt in 0..16u32 {
        let salt: u64 = rand::random();
        let name = format!(
            ".kalem-export-{}-{salt:016x}-{attempt}.tmp",
            std::process::id()
        );
        let cand = CString::new(name)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in temp name"))?;
        // SAFETY: pfd is a valid directory fd, cand is NUL-terminated, mode is 0o600.
        let fd = unsafe { libc::openat(pfd, cand.as_ptr(), open_flags, 0o600 as libc::c_uint) };
        if fd >= 0 {
            c_tmp = Some(cand);
            // SAFETY: fd is a freshly created owned file descriptor.
            tmp_file = Some(unsafe { File::from_raw_fd(fd) });
            break;
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::AlreadyExists {
            continue;
        }
        return Err(err);
    }
    let (c_tmp, mut tmp_file) = match (c_tmp, tmp_file) {
        (Some(n), Some(f)) => (n, f),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not allocate temporary export file",
            ));
        }
    };
    let cleanup = |tmp: &CString| {
        // SAFETY: pfd is a valid open directory fd and tmp is NUL-terminated.
        unsafe {
            let _ = libc::unlinkat(pfd, tmp.as_ptr(), 0);
        }
    };

    let copy_res = (|| -> io::Result<()> {
        let mut src = File::open(staged)?;
        io::copy(&mut src, &mut tmp_file)?;
        tmp_file.sync_all()
    })();
    drop(tmp_file);
    if let Err(e) = copy_res {
        cleanup(&c_tmp);
        return Err(e);
    }

    if let Err(e) = verified
        .verify_parent_identity()
        .and_then(|()| check_leaf_at(pfd, &c_dest))
    {
        cleanup(&c_tmp);
        return Err(e);
    }
    // SAFETY: pfd is the verified directory fd; c_tmp and c_dest are valid NUL-terminated names.
    if unsafe { libc::renameat(pfd, c_tmp.as_ptr(), pfd, c_dest.as_ptr()) } != 0 {
        let err = io::Error::last_os_error();
        cleanup(&c_tmp);
        return Err(err);
    }
    // SAFETY: pfd is a valid open directory fd.
    if unsafe { libc::fsync(pfd) } != 0 {
        let e = io::Error::last_os_error();
        if !matches!(
            e.raw_os_error(),
            Some(libc::EINVAL | libc::ENOSYS | libc::EROFS | libc::EOPNOTSUPP)
        ) {
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn write_external_file_from_staged_verified(
    staged: &Path,
    verified: &VerifiedExternalDest,
) -> io::Result<()> {
    verified.check_leaf()?;
    let canon_dest = verified.path();

    let mut tmp_path = None;
    let mut tmp_file = None;
    for attempt in 0..16u32 {
        let salt: u64 = rand::random();
        let cand = verified.canon_parent.join(format!(
            ".kalem-export-{}-{salt:016x}-{attempt}.tmp",
            std::process::id()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&cand)
        {
            Ok(f) => {
                tmp_path = Some(cand);
                tmp_file = Some(f);
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let (tmp_path, mut tmp_file) = match (tmp_path, tmp_file) {
        (Some(p), Some(f)) => (p, f),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not allocate temporary export file",
            ));
        }
    };

    let copy_res = (|| -> io::Result<()> {
        let mut src = File::open(staged)?;
        io::copy(&mut src, &mut tmp_file)?;
        tmp_file.sync_all()
    })();
    drop(tmp_file);
    if let Err(e) = copy_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = verified.check_leaf() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp_path, &canon_dest) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}
