mod external;
pub use external::{
    VerifiedExternalDest, write_external_file_from_staged, write_external_file_from_staged_verified,
};

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

pub struct BoundedSeekFile {
    file: File,
    max: u64,
    pos: u64,
}

impl BoundedSeekFile {
    pub fn new(file: File, max: u64) -> Self {
        Self { file, max, pos: 0 }
    }

    pub fn metadata(&self) -> io::Result<std::fs::Metadata> {
        self.file.metadata()
    }

    pub fn handle_identity(&self) -> io::Result<(u64, u64)> {
        file_handle_identity(&self.file)
    }

    pub fn read_all_bounded(&mut self) -> io::Result<Vec<u8>> {
        self.seek(SeekFrom::Start(0))?;
        let mut out = Vec::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = self.file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            let next = self.pos.saturating_add(n as u64);
            if next > self.max {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "file grew beyond size limit",
                ));
            }
            self.pos = next;
            out.extend_from_slice(&buf[..n]);
        }
        Ok(out)
    }

    pub fn stream_blake3(&mut self) -> io::Result<String> {
        self.seek(SeekFrom::Start(0))?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = self.file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            let next = self.pos.saturating_add(n as u64);
            if next > self.max {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "file grew beyond size limit",
                ));
            }
            self.pos = next;
            hasher.update(&buf[..n]);
        }
        Ok(hasher.finalize().to_hex().to_string())
    }
}

impl Read for BoundedSeekFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.max {
            let mut probe = [0u8; 1];
            let extra = self.file.read(&mut probe)?;
            if extra > 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "file exceeds size limit",
                ));
            }
            return Ok(0);
        }
        let remain = (self.max - self.pos).min(buf.len() as u64) as usize;
        let n = self.file.read(&mut buf[..remain])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for BoundedSeekFile {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let len = self.file.metadata()?.len();
        if len > self.max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file exceeds size limit",
            ));
        }
        let target: i128 = match style {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::End(d) => i128::from(len) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        if target < 0 || target > i128::from(self.max) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "seek outside bounded range",
            ));
        }
        let actual = self.file.seek(SeekFrom::Start(target as u64))?;
        self.pos = actual;
        Ok(actual)
    }
}

pub enum OpenRegularOutcome {
    File {
        file: BoundedSeekFile,
        size: u64,
        mtime_ms: u64,
    },
    NotDownloaded,
    TooBig,
    NotRegular,
}

fn mtime_ms_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(any(windows, test))]
pub(crate) fn is_allowed_reparse_tag(tag: u32) -> bool {
    const IO_REPARSE_TAG_DEDUP: u32 = 0x8000_0013;
    const IO_REPARSE_TAG_WOF: u32 = 0x8000_0017;
    const IO_REPARSE_TAG_CLOUD: u32 = 0x9000_001A;
    const IO_REPARSE_TAG_CLOUD_MASK: u32 = 0x0000_F000;
    tag == IO_REPARSE_TAG_WOF
        || tag == IO_REPARSE_TAG_DEDUP
        || (tag & !IO_REPARSE_TAG_CLOUD_MASK) == IO_REPARSE_TAG_CLOUD
}

#[cfg(unix)]
pub fn open_regular_no_follow(path: &Path, max_bytes: u64) -> io::Result<OpenRegularOutcome> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::io::FromRawFd;

    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && name.starts_with('.')
        && name.ends_with(".icloud")
    {
        return Ok(OpenRegularOutcome::NotDownloaded);
    }

    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;

    // SAFETY: c_path is a valid NUL-terminated string; open returns a new fd or -1 with errno.
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ELOOP) {
            return Ok(OpenRegularOutcome::NotRegular);
        }
        return Err(err);
    }
    // SAFETY: fd was freshly opened above and ownership transfers exclusively to File.
    let file = unsafe { File::from_raw_fd(fd) };
    let meta = file.metadata()?;
    if !meta.file_type().is_file() {
        return Ok(OpenRegularOutcome::NotRegular);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt as _;
        const SF_DATALESS: u32 = 0x4000_0000;
        if (meta.st_flags() & SF_DATALESS) != 0 {
            return Ok(OpenRegularOutcome::NotDownloaded);
        }
    }
    let size = meta.len();
    if size > max_bytes {
        return Ok(OpenRegularOutcome::TooBig);
    }
    // SAFETY: clearing O_NONBLOCK on an owned regular-file descriptor is valid.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        }
    }
    Ok(OpenRegularOutcome::File {
        file: BoundedSeekFile::new(file, max_bytes),
        size,
        mtime_ms: mtime_ms_of(&meta),
    })
}

#[cfg(windows)]
pub fn open_regular_no_follow(path: &Path, max_bytes: u64) -> io::Result<OpenRegularOutcome> {
    use std::fs::OpenOptions;
    use std::mem::zeroed;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_ID_INFO,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileAttributeTagInfo, FileIdInfo,
        GetFileInformationByHandleEx, ReOpenFile,
    };

    let first = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;

    let mut tag_info: FILE_ATTRIBUTE_TAG_INFO = unsafe { zeroed() };
    // SAFETY: first.as_raw_handle() is a live handle and tag_info matches FileAttributeTagInfo.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            first.as_raw_handle(),
            FileAttributeTagInfo,
            (&mut tag_info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }

    let attrs = tag_info.FileAttributes;
    if (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0 {
        return Ok(OpenRegularOutcome::NotRegular);
    }
    let cloud_offline = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_OFFLINE;
    if (attrs & cloud_offline) != 0 {
        return Ok(OpenRegularOutcome::NotDownloaded);
    }

    let file = if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) == 0 {
        first
    } else {
        if !is_allowed_reparse_tag(tag_info.ReparseTag) {
            return Ok(OpenRegularOutcome::NotRegular);
        }
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        // SAFETY: first.as_raw_handle() is valid; ReOpenFile returns a new handle or INVALID_HANDLE_VALUE.
        let reopened = unsafe { ReOpenFile(first.as_raw_handle(), FILE_GENERIC_READ, share, 0) };
        if !reopened.is_null() && reopened != INVALID_HANDLE_VALUE {
            // SAFETY: reopened is a freshly owned valid Windows handle.
            let owned = unsafe { OwnedHandle::from_raw_handle(reopened) };
            File::from(owned)
        } else {
            let mut id1: FILE_ID_INFO = unsafe { zeroed() };
            // SAFETY: first handle is valid and id1 matches FileIdInfo.
            let got1 = unsafe {
                GetFileInformationByHandleEx(
                    first.as_raw_handle(),
                    FileIdInfo,
                    (&mut id1 as *mut FILE_ID_INFO).cast(),
                    std::mem::size_of::<FILE_ID_INFO>() as u32,
                )
            };
            if got1 == 0 {
                return Ok(OpenRegularOutcome::NotRegular);
            }
            let second = OpenOptions::new().read(true).open(path)?;
            let mut id2: FILE_ID_INFO = unsafe { zeroed() };
            // SAFETY: second handle is valid and id2 matches FileIdInfo.
            let got2 = unsafe {
                GetFileInformationByHandleEx(
                    second.as_raw_handle(),
                    FileIdInfo,
                    (&mut id2 as *mut FILE_ID_INFO).cast(),
                    std::mem::size_of::<FILE_ID_INFO>() as u32,
                )
            };
            if got2 == 0
                || id1.VolumeSerialNumber != id2.VolumeSerialNumber
                || id1.FileId.Identifier != id2.FileId.Identifier
            {
                return Ok(OpenRegularOutcome::NotRegular);
            }
            second
        }
    };

    let meta = file.metadata()?;
    if !meta.is_file() {
        return Ok(OpenRegularOutcome::NotRegular);
    }
    let size = meta.len();
    if size > max_bytes {
        return Ok(OpenRegularOutcome::TooBig);
    }
    Ok(OpenRegularOutcome::File {
        file: BoundedSeekFile::new(file, max_bytes),
        size,
        mtime_ms: mtime_ms_of(&meta),
    })
}

#[cfg(windows)]
pub fn is_unsafe_link_or_junction(path: &Path) -> io::Result<bool> {
    use std::fs::OpenOptions;
    use std::mem::zeroed;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FileAttributeTagInfo,
        GetFileInformationByHandleEx,
    };

    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_symlink() {
        return Ok(true);
    }
    if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) == 0 {
        return Ok(false);
    }
    let Ok(handle) = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
    else {
        return Ok(true);
    };
    let mut tag_info: FILE_ATTRIBUTE_TAG_INFO = unsafe { zeroed() };
    // SAFETY: handle is valid and tag_info matches FileAttributeTagInfo.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileAttributeTagInfo,
            (&mut tag_info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Ok(true);
    }
    Ok(!is_allowed_reparse_tag(tag_info.ReparseTag))
}

#[cfg(not(windows))]
pub fn is_unsafe_link_or_junction(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.file_type().is_symlink()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn rename_dir_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_src = CString::new(src.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in src path"))?;
    let c_dst = CString::new(dst.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in dst path"))?;

    #[allow(clippy::unnecessary_cast)]
    let flags = libc::RENAME_NOREPLACE as libc::c_uint;
    // SAFETY: c_src and c_dst are valid NUL-terminated CStrings; syscall passes exact renameat2 args.
    let rc = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            c_src.as_ptr(),
            libc::AT_FDCWD,
            c_dst.as_ptr(),
            flags,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    Err(io::Error::last_os_error())
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn rename_dir_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    use std::sync::{LazyLock, Mutex};

    static PROMOTE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
    let _guard = PROMOTE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    match std::fs::symlink_metadata(dst) {
        Ok(_) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => std::fs::rename(src, dst),
        Err(e) => Err(e),
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn rename_dir_noreplace_strict(src: &Path, dst: &Path) -> io::Result<()> {
    let err = match rename_dir_noreplace(src, dst) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if is_noreplace_unsupported(&err) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "atomic no-replace directory rename is unsupported on this filesystem",
        ));
    }
    Err(err)
}

#[cfg(target_os = "macos")]
pub fn rename_dir_noreplace_strict(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    const RENAME_EXCL: libc::c_uint = 0x0000_0004;
    let c_src = CString::new(src.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in src path"))?;
    let c_dst = CString::new(dst.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in dst path"))?;
    let rc = unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            c_src.as_ptr(),
            libc::AT_FDCWD,
            c_dst.as_ptr(),
            RENAME_EXCL,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    if is_noreplace_unsupported(&err) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "atomic no-replace directory rename is unsupported on this filesystem",
        ));
    }
    Err(err)
}

#[cfg(windows)]
pub fn rename_dir_noreplace_strict(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let to_wide = |p: &Path| -> io::Result<Vec<u16>> {
        let abs = std::path::absolute(p)?;
        let mut w: Vec<u16> = abs.as_os_str().encode_wide().collect();
        w.push(0);
        Ok(w)
    };
    let w_src = to_wide(src)?;
    let w_dst = to_wide(dst)?;
    if unsafe { MoveFileExW(w_src.as_ptr(), w_dst.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    windows
)))]
pub fn rename_dir_noreplace_strict(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic no-replace directory rename is unsupported on this platform",
    ))
}

#[cfg(unix)]
pub fn publish_dir_into_empty(src: &Path, dst: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(dst) {
        Ok(m) if m.file_type().is_dir() => {}
        Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(e) => return Err(e),
    }
    std::fs::rename(src, dst)
}

#[cfg(windows)]
pub fn publish_dir_into_empty(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::RemoveDirectoryW;

    let abs = std::path::absolute(dst)?;
    let mut w_dst: Vec<u16> = abs.as_os_str().encode_wide().collect();
    w_dst.push(0);
    if unsafe { RemoveDirectoryW(w_dst.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    rename_dir_noreplace_strict(src, dst)
}

#[cfg(not(any(unix, windows)))]
pub fn publish_dir_into_empty(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic empty-directory swap is unsupported on this platform",
    ))
}

pub fn create_exclusive_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"))?;
        let rc = unsafe { libc::mkdir(c_path.as_ptr(), 0o700) };
        if rc == 0 {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(path)
    }
}

#[cfg(unix)]
pub fn is_exists_err(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::AlreadyExists
        || e.raw_os_error() == Some(libc::EEXIST)
        || e.raw_os_error() == Some(libc::ENOTEMPTY)
}

#[cfg(not(unix))]
pub fn is_exists_err(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::AlreadyExists
}

#[cfg(unix)]
pub fn is_noreplace_unsupported(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(libc::EINVAL | libc::ENOSYS | libc::EXDEV | libc::EOPNOTSUPP)
    )
}

#[cfg(not(unix))]
pub fn is_noreplace_unsupported(_e: &io::Error) -> bool {
    false
}

pub use crate::safe_io_ident::{
    dir_identity, file_handle_identity, file_identity, read_dir_bounded, remove_file_verified_in,
};

#[cfg(unix)]
pub fn sync_dir_path(dir: &Path) -> io::Result<()> {
    let f = File::open(dir)?;
    f.sync_all()
}

#[cfg(not(unix))]
pub fn sync_dir_path(_dir: &Path) -> io::Result<()> {
    Ok(())
}

pub fn write_file_atomic_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid file name"))?;
    let tmp = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let write_res = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    sync_dir_path(parent)?;
    Ok(())
}

#[derive(Debug)]
pub struct QuarantineMoveError {
    pub moved: bool,
    pub source: io::Error,
}

pub fn quarantine_move_dir(src: &Path, dst: &Path) -> Result<(), QuarantineMoveError> {
    if let Err(source) = rename_dir_noreplace(src, dst) {
        return Err(QuarantineMoveError {
            moved: false,
            source,
        });
    }
    if let Some(p) = src.parent()
        && let Err(source) = sync_dir_path(p)
    {
        return Err(QuarantineMoveError {
            moved: true,
            source,
        });
    }
    if let Some(p) = dst.parent()
        && let Err(source) = sync_dir_path(p)
    {
        return Err(QuarantineMoveError {
            moved: true,
            source,
        });
    }
    Ok(())
}

#[cfg(unix)]
pub fn remove_dir_verified_in(
    parent_dir: &Path,
    name: &str,
    expected: Option<(u64, u64)>,
) -> io::Result<()> {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;

    struct OwnedFd(libc::c_int);
    impl Drop for OwnedFd {
        fn drop(&mut self) {
            if self.0 >= 0 {
                // SAFETY: self.0 is an owned open file descriptor.
                unsafe {
                    libc::close(self.0);
                }
            }
        }
    }

    fn open_dir_fd(parent_fd: libc::c_int, name: &CStr) -> io::Result<OwnedFd> {
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: name is a valid NUL-terminated CStr; openat returns a new fd or -1.
        let fd = unsafe { libc::openat(parent_fd, name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedFd(fd))
    }

    #[cfg(target_vendor = "apple")]
    fn stat_identity(st: &libc::stat) -> (u64, u64) {
        (st.st_dev as u64, st.st_ino)
    }

    #[cfg(not(target_vendor = "apple"))]
    fn stat_identity(st: &libc::stat) -> (u64, u64) {
        (st.st_dev, st.st_ino)
    }

    fn fstat_identity(fd: libc::c_int) -> io::Result<(u64, u64)> {
        let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: fd is open and st is a valid writable libc::stat buffer.
        let rc = unsafe { libc::fstat(fd, st.as_mut_ptr()) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fstat succeeded and initialized st.
        let st = unsafe { st.assume_init() };
        Ok(stat_identity(&st))
    }

    fn fstatat_identity(parent_fd: libc::c_int, name: &CStr) -> io::Result<(u64, u64)> {
        let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: parent_fd is open, name is NUL-terminated, st is writable.
        let rc = unsafe {
            libc::fstatat(
                parent_fd,
                name.as_ptr(),
                st.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fstatat succeeded and initialized st.
        let st = unsafe { st.assume_init() };
        if (st.st_mode & libc::S_IFMT) != libc::S_IFDIR {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "quarantine entry is no longer a directory",
            ));
        }
        Ok(stat_identity(&st))
    }

    fn dup_fd(fd: libc::c_int) -> io::Result<OwnedFd> {
        // SAFETY: fd is an open directory descriptor; F_DUPFD_CLOEXEC creates an independent dup.
        let duped = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
        if duped < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedFd(duped))
    }

    fn read_entries_and_close(fd: OwnedFd) -> io::Result<Vec<CString>> {
        let raw = fd.0;
        std::mem::forget(fd);
        // SAFETY: raw is an owned directory descriptor; fdopendir takes ownership on success.
        let dir = unsafe { libc::fdopendir(raw) };
        if dir.is_null() {
            let err = io::Error::last_os_error();
            // SAFETY: fdopendir failed, so raw is still owned and must be closed.
            unsafe { libc::close(raw) };
            return Err(err);
        }
        let mut names = Vec::new();
        loop {
            // SAFETY: dir is valid; errno is cleared before readdir to distinguish EOF from error.
            let entry = unsafe {
                set_errno(0);
                libc::readdir(dir)
            };
            if entry.is_null() {
                let err = io::Error::last_os_error();
                // SAFETY: dir is a valid DIR* owned by this function.
                unsafe { libc::closedir(dir) };
                if err.raw_os_error().unwrap_or(0) != 0 {
                    return Err(err);
                }
                return Ok(names);
            }
            // SAFETY: entry is non-null and d_name is NUL-terminated within the dirent buffer.
            let c_name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
            let bytes = c_name.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            names.push(c_name.to_owned());
        }
    }

    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid directory entry name",
        ));
    }
    let c_parent = CString::new(parent_dir.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in parent path"))?;
    let c_name = CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL in target name"))?;
    let parent_fd = open_dir_fd(libc::AT_FDCWD, &c_parent)?;
    let root_fd = open_dir_fd(parent_fd.0, &c_name)?;
    let actual = fstat_identity(root_fd.0)?;
    if let Some(exp) = expected
        && actual != exp
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "directory identity mismatch",
        ));
    }

    let open_chain = |chain: &[CString]| -> io::Result<OwnedFd> {
        let mut cur = dup_fd(root_fd.0)?;
        for seg in chain {
            cur = open_dir_fd(cur.0, seg)?;
        }
        Ok(cur)
    };

    let mut work: Vec<(Vec<CString>, bool)> = vec![(Vec::new(), false)];
    while let Some((chain, post)) = work.pop() {
        let dir_fd = open_chain(&chain)?;
        // SAFETY: dir_fd is a verified O_NOFOLLOW | O_DIRECTORY descriptor anchored at root_fd.
        let _ = unsafe { libc::fchmod(dir_fd.0, 0o700) };
        if post {
            drop(dir_fd);
            if let Some((last, parent_chain)) = chain.split_last() {
                let pfd = open_chain(parent_chain)?;
                // SAFETY: pfd is valid and last is a valid CString.
                let rc = unsafe { libc::unlinkat(pfd.0, last.as_ptr(), libc::AT_REMOVEDIR) };
                if rc != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            continue;
        }
        let entries = read_entries_and_close(dir_fd)?;
        let mut subdirs: Vec<CString> = Vec::new();
        let scan_fd = open_chain(&chain)?;
        for entry_name in entries {
            let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
            // SAFETY: scan_fd is valid, entry_name is NUL-terminated, st is writable.
            let rc = unsafe {
                libc::fstatat(
                    scan_fd.0,
                    entry_name.as_ptr(),
                    st.as_mut_ptr(),
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: fstatat succeeded and initialized st.
            let mode = unsafe { st.assume_init().st_mode };
            if (mode & libc::S_IFMT) == libc::S_IFDIR {
                subdirs.push(entry_name);
            } else {
                // SAFETY: non-directory unlinked relative to anchored scan_fd without following symlinks.
                let urc = unsafe { libc::unlinkat(scan_fd.0, entry_name.as_ptr(), 0) };
                if urc != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        drop(scan_fd);
        if !subdirs.is_empty() {
            work.push((chain.clone(), true));
            for sub in subdirs {
                let mut next = chain.clone();
                next.push(sub);
                work.push((next, false));
            }
        } else if let Some((last, parent_chain)) = chain.split_last() {
            let pfd = open_chain(parent_chain)?;
            // SAFETY: pfd is valid and last is a valid CString.
            let rc = unsafe { libc::unlinkat(pfd.0, last.as_ptr(), libc::AT_REMOVEDIR) };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }

    if fstatat_identity(parent_fd.0, &c_name)? != actual {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "quarantine entry changed before final removal",
        ));
    }
    // SAFETY: parent_fd is the verified quarantine parent and c_name matched actual identity while root_fd holds the inode open.
    let rc = unsafe { libc::unlinkat(parent_fd.0, c_name.as_ptr(), libc::AT_REMOVEDIR) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    drop(root_fd);
    // SAFETY: parent_fd is a valid open directory descriptor for the quarantine parent.
    let frc = unsafe { libc::fsync(parent_fd.0) };
    if frc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
pub fn remove_dir_no_follow(root: &Path) -> io::Result<()> {
    let parent = root
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent"))?;
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid dir name"))?;
    remove_dir_verified_in(parent, name, None)
}

#[cfg(target_os = "linux")]
unsafe fn set_errno(val: libc::c_int) {
    // SAFETY: __errno_location returns a valid thread-local errno pointer on Linux.
    unsafe {
        *libc::__errno_location() = val;
    }
}

#[cfg(target_os = "android")]
unsafe fn set_errno(val: libc::c_int) {
    // SAFETY: __errno returns a valid thread-local errno pointer on Android bionic.
    unsafe {
        *libc::__errno() = val;
    }
}

#[cfg(target_vendor = "apple")]
unsafe fn set_errno(val: libc::c_int) {
    // SAFETY: __error returns a valid thread-local errno pointer on Apple platforms.
    unsafe {
        *libc::__error() = val;
    }
}

#[cfg(not(unix))]
pub fn remove_dir_verified_in(
    parent_dir: &Path,
    name: &str,
    expected: Option<(u64, u64)>,
) -> io::Result<()> {
    let target = parent_dir.join(name);
    if let Some(exp) = expected {
        let actual = dir_identity(&target)?;
        if actual != exp {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "directory identity changed",
            ));
        }
    }
    remove_dir_no_follow(&target)
}

#[cfg(not(unix))]
pub fn remove_dir_no_follow(root: &Path) -> io::Result<()> {
    if is_unsafe_link_or_junction(root)? {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to remove symlink or junction",
        ));
    }
    std::fs::remove_dir_all(root)
}

#[cfg(all(test, unix))]
mod remove_dir_tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn refuses_symlink_root_and_preserves_target() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keep.txt"), b"safe").unwrap();
        let link = tmp.path().join("link");
        symlink(&target, &link).unwrap();
        assert!(remove_dir_no_follow(&link).is_err());
        assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"safe");
    }

    #[test]
    fn unlinks_nested_symlink_without_touching_outside_sentinel_and_clears_readonly() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("sentinel.txt"), b"untouched").unwrap();

        let book = tmp.path().join("book");
        let ro_sub = book.join("manuscript").join("locked");
        std::fs::create_dir_all(&ro_sub).unwrap();
        std::fs::write(ro_sub.join("scene.md"), b"hello").unwrap();
        symlink(&outside, book.join("escape")).unwrap();
        std::fs::set_permissions(&ro_sub, std::fs::Permissions::from_mode(0o500)).unwrap();

        remove_dir_no_follow(&book).unwrap();
        assert!(!book.exists());
        assert_eq!(
            std::fs::read(outside.join("sentinel.txt")).unwrap(),
            b"untouched"
        );
    }

    #[test]
    fn refuses_identity_mismatch_and_preserves_replaced_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let quarantine = tmp.path().join("quarantine");
        std::fs::create_dir(&quarantine).unwrap();
        let dir = quarantine.join("op1234");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("scene.md"), b"precious").unwrap();
        let (dev, ino) = dir_identity(&dir).unwrap();

        let err = remove_dir_verified_in(&quarantine, "op1234", Some((dev, ino.wrapping_add(1))))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read(dir.join("scene.md")).unwrap(), b"precious");

        remove_dir_verified_in(&quarantine, "op1234", Some((dev, ino))).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn write_external_file_from_staged_works_through_symlink_parent_and_rejects_symlink_leaf() {
        let tmp = tempfile::tempdir().unwrap();
        let real_dir = tmp.path().join("real");
        std::fs::create_dir(&real_dir).unwrap();
        let link_dir = tmp.path().join("link-parent");
        symlink(&real_dir, &link_dir).unwrap();

        let staged = tmp.path().join("staged.zip");
        std::fs::write(&staged, b"zip-payload").unwrap();

        let dest = link_dir.join("out.zip");
        write_external_file_from_staged(&staged, &dest).unwrap();
        let real_out = real_dir.join("out.zip");
        assert_eq!(std::fs::read(&real_out).unwrap(), b"zip-payload");
        assert_eq!(
            std::fs::symlink_metadata(&real_out)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        let target = tmp.path().join("secret.txt");
        std::fs::write(&target, b"keep-me").unwrap();
        let sym_leaf = real_dir.join("leaf-link.zip");
        symlink(&target, &sym_leaf).unwrap();
        let err = write_external_file_from_staged(&staged, &sym_leaf).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(std::fs::read(&target).unwrap(), b"keep-me");
    }

    #[test]
    fn write_external_file_from_staged_verified_rejects_parent_identity_swap() {
        let tmp = tempfile::tempdir().unwrap();
        let dir_a = tmp.path().join("dir-a");
        let dir_b = tmp.path().join("dir-b");
        std::fs::create_dir(&dir_a).unwrap();
        std::fs::create_dir(&dir_b).unwrap();
        let staged = tmp.path().join("staged.zip");
        std::fs::write(&staged, b"payload").unwrap();

        let verified = VerifiedExternalDest::prepare(&dir_a.join("out.zip")).unwrap();
        std::fs::rename(&dir_a, tmp.path().join("dir-a-old")).unwrap();
        std::fs::rename(&dir_b, &dir_a).unwrap();

        let err = write_external_file_from_staged_verified(&staged, &verified).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(!dir_a.join("out.zip").exists());
    }
}
