use std::io;
use std::path::Path;

#[cfg(unix)]
pub fn dir_identity(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is not a real directory",
        ));
    }
    Ok((meta.dev(), meta.ino()))
}

#[cfg(unix)]
pub fn file_identity(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is not a regular file",
        ));
    }
    Ok((meta.dev(), meta.ino()))
}

#[cfg(unix)]
pub fn file_handle_identity(file: &std::fs::File) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata()?;
    Ok((meta.dev(), meta.ino()))
}

#[cfg(windows)]
pub fn file_handle_identity(file: &std::fs::File) -> io::Result<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: file.as_raw_handle() is a live owned Windows HANDLE; info is properly sized.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let file_index = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
    Ok((info.dwVolumeSerialNumber as u64, file_index))
}

#[cfg(not(any(unix, windows)))]
pub fn file_handle_identity(_file: &std::fs::File) -> io::Result<(u64, u64)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file handle identity unsupported on this platform",
    ))
}

#[cfg(windows)]
fn win_path_identity(path: &Path, want_dir: bool) -> io::Result<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
        OPEN_EXISTING,
    };

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let flags = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;
    // SAFETY: wide is NUL-terminated; CreateFileW returns INVALID_HANDLE_VALUE on error.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: handle is valid; info is properly sized.
    let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
    let err = io::Error::last_os_error();
    // SAFETY: handle is valid and owned by this call.
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 {
        return Err(err);
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is a reparse point",
        ));
    }
    let is_dir = (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
    if is_dir != want_dir {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unexpected entry type",
        ));
    }
    let file_index = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
    Ok((info.dwVolumeSerialNumber as u64, file_index))
}

#[cfg(windows)]
pub fn dir_identity(path: &Path) -> io::Result<(u64, u64)> {
    win_path_identity(path, true)
}

#[cfg(windows)]
pub fn file_identity(path: &Path) -> io::Result<(u64, u64)> {
    win_path_identity(path, false)
}

#[cfg(not(any(unix, windows)))]
pub fn dir_identity(_path: &Path) -> io::Result<(u64, u64)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "directory identity unsupported on this platform",
    ))
}

#[cfg(not(any(unix, windows)))]
pub fn file_identity(_path: &Path) -> io::Result<(u64, u64)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file identity unsupported on this platform",
    ))
}

pub fn read_dir_bounded(dir: &Path, limit: usize) -> io::Result<(Vec<crate::fs::Entry>, bool)> {
    let dir_meta = std::fs::symlink_metadata(dir)?;
    if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is not a real directory",
        ));
    }
    let iter = std::fs::read_dir(dir)?;
    let mut entries = Vec::new();
    let mut truncated = false;
    for raw in iter {
        if entries.len() >= limit {
            truncated = true;
            break;
        }
        let item = match raw {
            Ok(e) => e,
            Err(_) => continue,
        };
        let name = item.file_name().to_string_lossy().into_owned();
        let Ok(meta) = std::fs::symlink_metadata(item.path()) else {
            continue;
        };
        let ft = meta.file_type();
        let is_link = ft.is_symlink();
        entries.push(crate::fs::Entry {
            name,
            is_dir: !is_link && ft.is_dir(),
            is_file: !is_link && ft.is_file(),
            size: if !is_link && ft.is_file() {
                meta.len()
            } else {
                0
            },
            modified: meta.modified().ok(),
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((entries, truncated))
}

#[cfg(unix)]
pub fn remove_file_verified_in(
    parent_dir: &Path,
    name: &str,
    expected_dir: (u64, u64),
    expected_file: (u64, u64),
) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c_dir = CString::new(parent_dir.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "parent path contains NUL"))?;
    let c_name = CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "filename contains NUL"))?;
    let mut flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW;
    #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
    {
        flags |= libc::O_CLOEXEC;
    }
    // SAFETY: c_dir is NUL-terminated.
    let dfd = unsafe { libc::open(c_dir.as_ptr(), flags) };
    if dfd < 0 {
        return Err(io::Error::last_os_error());
    }
    let res = (|| -> io::Result<()> {
        let mut dstat: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: dfd is an open directory descriptor; dstat is properly sized.
        if unsafe { libc::fstat(dfd, &mut dstat) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if (dstat.st_dev as u64, dstat.st_ino as u64) != expected_dir {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "parent directory identity changed",
            ));
        }
        let mut fstat: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: dfd is valid, c_name is NUL-terminated, fstat is properly sized.
        if unsafe { libc::fstatat(dfd, c_name.as_ptr(), &mut fstat, libc::AT_SYMLINK_NOFOLLOW) }
            != 0
        {
            return Err(io::Error::last_os_error());
        }
        if (fstat.st_mode & libc::S_IFMT) != libc::S_IFREG {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "target is not a regular file",
            ));
        }
        if (fstat.st_dev as u64, fstat.st_ino as u64) != expected_file {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file identity changed before removal",
            ));
        }
        // SAFETY: dfd is verified parent directory and c_name matched expected_file.
        if unsafe { libc::unlinkat(dfd, c_name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: dfd is a valid open directory descriptor.
        let _ = unsafe { libc::fsync(dfd) };
        Ok(())
    })();
    // SAFETY: dfd is owned by this function.
    unsafe {
        libc::close(dfd);
    }
    res
}

#[cfg(not(unix))]
pub fn remove_file_verified_in(
    parent_dir: &Path,
    name: &str,
    expected_dir: (u64, u64),
    expected_file: (u64, u64),
) -> io::Result<()> {
    if dir_identity(parent_dir)? != expected_dir {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "parent directory identity changed",
        ));
    }
    let path = parent_dir.join(name);
    if file_identity(&path)? != expected_file {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file identity changed before removal",
        ));
    }
    std::fs::remove_file(&path)
}
