use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::core::{Error, Result};

pub struct BoundedSeekFile {
    file: File,
    max: u64,
    pos: u64,
}

impl BoundedSeekFile {
    pub fn new(file: File, max: u64) -> Self {
        Self { file, max, pos: 0 }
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

pub fn norm_path(path: &Path) -> String {
    let raw = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = raw.to_string_lossy().replace('\\', "/");
    let stripped = if let Some(unc) = s.strip_prefix("//?/UNC/") {
        format!("//{unc}")
    } else if let Some(rest) = s.strip_prefix("//?/") {
        rest.to_string()
    } else {
        s
    };
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        stripped.to_ascii_lowercase()
    } else {
        stripped
    }
}

fn home_dir_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .and_then(|p| std::fs::canonicalize(p).ok())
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

pub fn validate_linked_folder(folder: &Path, project_root: &Path) -> Result<PathBuf> {
    if !folder.is_absolute() {
        return Err(Error::Invalid(
            "linked folder must be an absolute path".into(),
        ));
    }
    let sym = std::fs::symlink_metadata(folder)
        .map_err(|_| Error::NotFound(format!("linked folder not found: {}", folder.display())))?;
    let unsafe_link = is_unsafe_link_or_junction(folder).unwrap_or(true);
    if unsafe_link || !sym.is_dir() {
        return Err(Error::Invalid(
            "linked folder must be a real directory (not a symlink or junction)".into(),
        ));
    }
    let canon = std::fs::canonicalize(folder)
        .map_err(|_| Error::NotFound(format!("linked folder not found: {}", folder.display())))?;
    if canon.parent().is_none() {
        return Err(Error::Invalid("cannot link a filesystem root".into()));
    }
    if let Some(home) = home_dir_path()
        && norm_path(&canon) == norm_path(&home)
    {
        return Err(Error::Invalid("cannot link the home directory root".into()));
    }
    let root_canon =
        std::fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
    let folder_norm = norm_path(&canon);
    let root_norm = norm_path(&root_canon);
    let root_prefix = format!("{root_norm}/");
    if folder_norm == root_norm || folder_norm.starts_with(&root_prefix) {
        return Err(Error::Invalid(
            "linked folder cannot be inside the project folder".into(),
        ));
    }
    Ok(canon)
}
