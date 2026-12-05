use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

use ring::rand::{SecureRandom, SystemRandom};
use tokio::sync::Notify;

use crate::config::EditionConfig;
use crate::error::InstallerError;
use crate::manifest::ReleaseManifest;
use crate::policy::expected_setup_filename;
use crate::transport::Transport;
use crate::verify::{VerifiedPayload, verify_reader_with_cancel};

const STATE_OPEN: u8 = 0;
const STATE_CANCELLED: u8 = 1;
const STATE_LAUNCHING: u8 = 2;

#[derive(Debug, Default)]
pub struct CancelGate {
    state: AtomicU8,
    notify: Notify,
}

impl CancelGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_cancel(&self) -> bool {
        let changed = self
            .state
            .compare_exchange(
                STATE_OPEN,
                STATE_CANCELLED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok();
        if changed {
            self.notify.notify_waiters();
        }
        changed || self.state.load(Ordering::SeqCst) == STATE_CANCELLED
    }

    pub fn begin_launch(&self) -> Result<(), InstallerError> {
        match self.state.compare_exchange(
            STATE_OPEN,
            STATE_LAUNCHING,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => Ok(()),
            Err(STATE_CANCELLED) => Err(InstallerError::Cancelled),
            Err(_) => Err(InstallerError::LaunchFailed(
                "installer launch already in progress".into(),
            )),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.load(Ordering::SeqCst) == STATE_CANCELLED
    }

    pub fn is_launching(&self) -> bool {
        self.state.load(Ordering::SeqCst) == STATE_LAUNCHING
    }

    pub async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
            if self.is_cancelled() {
                return;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageEvent {
    Downloading { downloaded: u64, total: Option<u64> },
    Verifying,
}

#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileId {
    volume: u32,
    index_high: u32,
    index_low: u32,
}

#[cfg(unix)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileId {
    dev: u64,
    ino: u64,
}

#[cfg(not(any(windows, unix)))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileId;

#[cfg(windows)]
fn mark_handle_for_deletion(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_DISPOSITION_INFO, FileDispositionInfo, SetFileInformationByHandle,
    };

    let disp = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: `file` is a valid open handle with DELETE access and `disp` is valid for SetFileInformationByHandle.
    unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle() as HANDLE,
            FileDispositionInfo,
            (&disp as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        );
    }
}

#[cfg(not(windows))]
fn mark_handle_for_deletion(_file: &File) {}

struct StagingDir {
    path: PathBuf,
    #[cfg(windows)]
    dir_handle: Option<File>,
    #[cfg(not(windows))]
    dir_id: FileId,
    #[cfg(not(windows))]
    payload: Option<(String, FileId)>,
}

impl StagingDir {
    #[cfg(not(windows))]
    fn record_payload(&mut self, filename: String, file_id: FileId) {
        self.payload = Some((filename, file_id));
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            if let Some(handle) = self.dir_handle.take() {
                mark_handle_for_deletion(&handle);
                drop(handle);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if let Some((ref name, file_id)) = self.payload {
                let p = self.path.join(name);
                if let Ok(meta) = std::fs::symlink_metadata(&p)
                    && meta.is_file()
                    && !meta.file_type().is_symlink()
                    && meta.nlink() == 1
                    && (FileId {
                        dev: meta.dev(),
                        ino: meta.ino(),
                    }) == file_id
                {
                    let _ = std::fs::remove_file(&p);
                }
            }
            if let Ok(meta) = std::fs::symlink_metadata(&self.path)
                && meta.is_dir()
                && !meta.file_type().is_symlink()
                && (FileId {
                    dev: meta.dev(),
                    ino: meta.ino(),
                }) == self.dir_id
            {
                let _ = std::fs::remove_dir(&self.path);
            }
        }
        #[cfg(not(any(windows, unix)))]
        {
            if let Some((ref name, _)) = self.payload {
                let _ = std::fs::remove_file(self.path.join(name));
            }
            let _ = std::fs::remove_dir(&self.path);
        }
    }
}

pub struct StagedInstaller {
    lock_file: Option<File>,
    staging_dir: Option<StagingDir>,
    path: PathBuf,
    #[cfg(windows)]
    file_id: FileId,
    pub verified: VerifiedPayload,
}

impl StagedInstaller {
    fn cleanup_now(&mut self) {
        if let Some(file) = self.lock_file.take() {
            drop(file);
            #[cfg(windows)]
            delete_verified_file(&self.path, self.file_id);
        }
        drop(self.staging_dir.take());
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(target_os = "windows")]
    pub fn launch_and_wait_with<F: FnOnce()>(
        mut self,
        cancel: &CancelGate,
        on_launching: F,
    ) -> Result<(), InstallerError> {
        cancel.begin_launch()?;
        on_launching();
        let code = win_exec::launch_and_wait_locked(&self.path)?;
        self.cleanup_now();
        if code == 0 {
            Ok(())
        } else {
            Err(InstallerError::InstallerExited { code })
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn launch_and_wait_with<F: FnOnce()>(
        mut self,
        cancel: &CancelGate,
        on_launching: F,
    ) -> Result<(), InstallerError> {
        cancel.begin_launch()?;
        on_launching();
        self.cleanup_now();
        Err(InstallerError::LaunchFailed(
            "Windows installer execution is only supported on Windows".into(),
        ))
    }

    pub fn launch_and_wait(self, cancel: &CancelGate) -> Result<(), InstallerError> {
        self.launch_and_wait_with(cancel, || {})
    }
}

impl Drop for StagedInstaller {
    fn drop(&mut self) {
        self.cleanup_now();
    }
}

fn random_dir_name() -> Result<String, InstallerError> {
    let rng = SystemRandom::new();
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes)
        .map_err(|_| InstallerError::Io("system CSPRNG unavailable".into()))?;
    let mut name = String::from("kalem-install-");
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut name, "{b:02x}");
    }
    Ok(name)
}

#[cfg(windows)]
fn verify_no_ancestor_reparse(path: &Path) -> Result<(), InstallerError> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW,
        INVALID_FILE_ATTRIBUTES,
    };

    let mut cur = Some(path);
    while let Some(ancestor) = cur {
        if ancestor.parent().is_none() {
            break;
        }
        let anc_w: Vec<u16> = ancestor
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `anc_w` is NUL-terminated UTF-16.
        let attrs = unsafe { GetFileAttributesW(anc_w.as_ptr()) };
        if attrs == INVALID_FILE_ATTRIBUTES
            || (attrs & FILE_ATTRIBUTE_DIRECTORY) == 0
            || (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0
        {
            return Err(InstallerError::FileSecurityViolation(
                "staging ancestor path is missing or contains a reparse point".into(),
            ));
        }
        cur = ancestor.parent();
    }
    Ok(())
}

#[cfg(windows)]
fn ensure_checked_base_dir(root: &Path, subdirs: &[&str]) -> Result<PathBuf, InstallerError> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;

    verify_no_ancestor_reparse(root)?;
    let mut current = root.to_path_buf();
    for segment in subdirs {
        current.push(segment);
        let wide: Vec<u16> = current
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `wide` is NUL-terminated UTF-16.
        let created = unsafe { CreateDirectoryW(wide.as_ptr(), null()) };
        if created == 0 {
            // SAFETY: GetLastError reads the calling thread's error code immediately after CreateDirectoryW fails.
            let err = unsafe { GetLastError() };
            if err != ERROR_ALREADY_EXISTS {
                return Err(InstallerError::Io(format!(
                    "CreateDirectoryW failed with Win32 error {err}"
                )));
            }
        }
        verify_no_ancestor_reparse(&current)?;
    }
    Ok(current)
}

#[cfg(windows)]
fn create_private_staging_dir() -> Result<StagingDir, InstallerError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{GetLastError, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, DELETE, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_READ, GetFileInformationByHandle,
    };

    const SDDL_REVISION_1: u32 = 1;
    let sddl: Vec<u16> = OsStr::new("D:P(A;OICI;GA;;;OW)(A;OICI;GA;;;SY)(A;OICI;GA;;;BA)")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let base = if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        ensure_checked_base_dir(Path::new(&local), &["Kalem", "InstallerStaging"])?
    } else {
        let tmp = std::env::temp_dir();
        verify_no_ancestor_reparse(&tmp)?;
        tmp
    };

    let leaf = base.join(random_dir_name()?);
    let leaf_wide: Vec<u16> = leaf
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut sd: *mut core::ffi::c_void = null_mut();
    // SAFETY: `sddl` is a NUL-terminated UTF-16 SDDL string and `sd` receives an OS-allocated descriptor freed with LocalFree.
    let ok_sd = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        )
    };
    if ok_sd == 0 || sd.is_null() {
        return Err(InstallerError::FileSecurityViolation(
            "could not build protected staging directory ACL".into(),
        ));
    }

    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    };
    // SAFETY: `leaf_wide` is NUL-terminated UTF-16 and `sa` points to a valid SECURITY_ATTRIBUTES with `sd`.
    let created = unsafe { CreateDirectoryW(leaf_wide.as_ptr(), &sa) };
    // SAFETY: `sd` was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
    unsafe {
        LocalFree(sd);
    }
    if created == 0 {
        // SAFETY: GetLastError reads the calling thread's error code immediately after CreateDirectoryW fails.
        let err = unsafe { GetLastError() };
        return Err(InstallerError::Io(format!(
            "CreateDirectoryW failed with Win32 error {err}"
        )));
    }

    let dir_handle = OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&leaf)
        .map_err(|e| InstallerError::Io(e.to_string()))?;

    // SAFETY: BY_HANDLE_FILE_INFORMATION is a plain C struct zero-initialized before Win32 populates it.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `dir_handle` is an open valid Windows directory handle.
    if unsafe { GetFileInformationByHandle(dir_handle.as_raw_handle() as HANDLE, &mut info) } == 0 {
        return Err(InstallerError::FileSecurityViolation(
            "could not inspect staging directory attributes".into(),
        ));
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) == 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    {
        return Err(InstallerError::FileSecurityViolation(
            "staging directory is not a regular non-reparse directory".into(),
        ));
    }
    verify_no_ancestor_reparse(&base)?;

    Ok(StagingDir {
        path: leaf,
        dir_handle: Some(dir_handle),
    })
}

#[cfg(not(windows))]
fn create_private_staging_dir() -> Result<StagingDir, InstallerError> {
    let base = std::env::temp_dir();
    let leaf = base.join(random_dir_name()?);
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&leaf)
        .map_err(|e| InstallerError::Io(e.to_string()))?;
    let meta = std::fs::symlink_metadata(&leaf).map_err(|e| InstallerError::Io(e.to_string()))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(InstallerError::FileSecurityViolation(
            "temp staging directory is not a regular directory".into(),
        ));
    }
    #[cfg(unix)]
    let dir_id = {
        use std::os::unix::fs::MetadataExt;
        FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        }
    };
    #[cfg(not(unix))]
    let dir_id = FileId;

    Ok(StagingDir {
        path: leaf,
        dir_id,
        payload: None,
    })
}

fn file_id_of(file: &File) -> Result<FileId, InstallerError> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        // SAFETY: BY_HANDLE_FILE_INFORMATION is a plain C struct zero-initialized before Win32 populates it.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `file` is an open valid Windows file handle.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &mut info) } == 0 {
            return Err(InstallerError::FileSecurityViolation(
                "could not read staged file identity".into(),
            ));
        }
        Ok(FileId {
            volume: info.dwVolumeSerialNumber,
            index_high: info.nFileIndexHigh,
            index_low: info.nFileIndexLow,
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file
            .metadata()
            .map_err(|e| InstallerError::Io(e.to_string()))?;
        Ok(FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = file;
        Ok(FileId)
    }
}

fn create_exclusive_write_file(path: &Path) -> Result<(File, FileId), InstallerError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES,
        };
        opts.access_mode(FILE_GENERIC_WRITE | FILE_READ_ATTRIBUTES | DELETE);
        opts.share_mode(0);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts
        .open(path)
        .map_err(|e| InstallerError::Io(e.to_string()))?;
    let id = file_id_of(&file)?;
    Ok((file, id))
}

#[cfg(windows)]
fn delete_verified_file(path: &Path, expected_id: FileId) {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_SHARING_VIOLATION, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GetFileInformationByHandle,
    };

    let mut attempt = 0u32;
    let file = loop {
        match OpenOptions::new()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
        {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) && attempt < 10 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => return,
        }
    };

    // SAFETY: BY_HANDLE_FILE_INFORMATION is a plain C struct zero-initialized before GetFileInformationByHandle populates it.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `file` is a valid open Windows file handle and `info` points to initialized stack storage.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &mut info) } == 0 {
        return;
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0
        || info.nNumberOfLinks != 1
    {
        return;
    }
    let id = FileId {
        volume: info.dwVolumeSerialNumber,
        index_high: info.nFileIndexHigh,
        index_low: info.nFileIndexLow,
    };
    if id == expected_id {
        mark_handle_for_deletion(&file);
    }
}

#[cfg(windows)]
fn open_locked_read_file(
    path: &Path,
    expected_filename: &str,
    cancel: Option<&CancelGate>,
) -> Result<(File, PathBuf, FileId), InstallerError> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_SHARING_VIOLATION, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_NAME_NORMALIZED, FILE_SHARE_READ,
        GetFileAttributesW, GetFileInformationByHandle, GetFinalPathNameByHandleW,
        INVALID_FILE_ATTRIBUTES,
    };

    let file = {
        let mut attempt = 0u32;
        loop {
            match OpenOptions::new()
                .access_mode(FILE_GENERIC_READ)
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)
            {
                Ok(f) => break f,
                Err(e)
                    if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) && attempt < 10 =>
                {
                    if cancel.is_some_and(CancelGate::is_cancelled) {
                        return Err(InstallerError::Cancelled);
                    }
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                Err(e) => return Err(InstallerError::Io(e.to_string())),
            }
        }
    };

    // SAFETY: BY_HANDLE_FILE_INFORMATION is a plain C struct zero-initialized before GetFileInformationByHandle writes it.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `file` is a valid open Windows file handle and `info` points to initialized stack storage.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &mut info) };
    if ok == 0 {
        return Err(InstallerError::FileSecurityViolation(
            "could not inspect staged file attributes".into(),
        ));
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(InstallerError::FileSecurityViolation(
            "staged file is a reparse point".into(),
        ));
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0 {
        return Err(InstallerError::FileSecurityViolation(
            "staged path is a directory".into(),
        ));
    }
    if info.nNumberOfLinks != 1 {
        return Err(InstallerError::FileSecurityViolation(
            "staged file has unexpected hard links".into(),
        ));
    }
    let id = FileId {
        volume: info.dwVolumeSerialNumber,
        index_high: info.nFileIndexHigh,
        index_low: info.nFileIndexLow,
    };

    // SAFETY: Querying required UTF-16 buffer length for a valid open handle.
    let needed = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle() as HANDLE,
            std::ptr::null_mut(),
            0,
            FILE_NAME_NORMALIZED,
        )
    };
    if needed == 0 || needed > 32_768 {
        return Err(InstallerError::FileSecurityViolation(
            "could not resolve canonical staged path".into(),
        ));
    }
    let mut buf = vec![0u16; needed as usize];
    // SAFETY: `buf` has capacity `needed` UTF-16 code units for GetFinalPathNameByHandleW.
    let written = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle() as HANDLE,
            buf.as_mut_ptr(),
            needed,
            FILE_NAME_NORMALIZED,
        )
    };
    if written == 0 || written >= needed {
        return Err(InstallerError::FileSecurityViolation(
            "canonical staged path resolution failed".into(),
        ));
    }
    let final_path = PathBuf::from(OsString::from_wide(&buf[..written as usize]));
    if final_path.file_name().and_then(|n| n.to_str()) != Some(expected_filename) {
        return Err(InstallerError::FileSecurityViolation(
            "canonical staged filename mismatch".into(),
        ));
    }
    if let Some(parent) = final_path.parent() {
        let parent_w: Vec<u16> = parent
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `parent_w` is NUL-terminated UTF-16.
        let attrs = unsafe { GetFileAttributesW(parent_w.as_ptr()) };
        if attrs == INVALID_FILE_ATTRIBUTES || (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(InstallerError::FileSecurityViolation(
                "canonical staging parent is a reparse point".into(),
            ));
        }
    }

    Ok((file, final_path, id))
}

#[cfg(not(windows))]
fn open_locked_read_file(
    path: &Path,
    expected_filename: &str,
    _cancel: Option<&CancelGate>,
) -> Result<(File, PathBuf, FileId), InstallerError> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| InstallerError::Io(e.to_string()))?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(InstallerError::FileSecurityViolation(
            "staged path is not a regular file".into(),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(InstallerError::FileSecurityViolation(
                "staged file has unexpected hard links".into(),
            ));
        }
    }
    if path.file_name().and_then(|n| n.to_str()) != Some(expected_filename) {
        return Err(InstallerError::FileSecurityViolation(
            "staged filename mismatch".into(),
        ));
    }
    let file = File::open(path).map_err(|e| InstallerError::Io(e.to_string()))?;
    let id = file_id_of(&file)?;
    Ok((file, path.to_path_buf(), id))
}

pub fn download_and_verify<F>(
    transport: &dyn Transport,
    manifest: &ReleaseManifest,
    edition: &EditionConfig,
    cancel: &CancelGate,
    mut on_event: F,
) -> Result<StagedInstaller, InstallerError>
where
    F: FnMut(StageEvent),
{
    if cancel.is_cancelled() {
        return Err(InstallerError::Cancelled);
    }

    let filename = expected_setup_filename(edition, manifest.channel, &manifest.version)?;
    #[cfg_attr(windows, allow(unused_mut))]
    let mut staging_dir = create_private_staging_dir()?;
    let file_path = staging_dir.path.join(&filename);

    let written_id = {
        let (mut writer, id) = create_exclusive_write_file(&file_path)?;
        #[cfg(not(windows))]
        staging_dir.record_payload(filename.clone(), id);
        let mut progress_cb = |downloaded: u64, total: Option<u64>| {
            on_event(StageEvent::Downloading { downloaded, total });
        };
        let dl_res = transport.download_to(
            &manifest.url,
            manifest.channel,
            &manifest.version,
            edition,
            cancel,
            &mut writer,
            &mut progress_cb,
        );
        if let Err(err) = dl_res {
            mark_handle_for_deletion(&writer);
            return Err(err);
        }
        if let Err(e) = writer.flush().and_then(|_| writer.sync_all()) {
            mark_handle_for_deletion(&writer);
            return Err(InstallerError::Io(e.to_string()));
        }
        if cancel.is_cancelled() {
            mark_handle_for_deletion(&writer);
            return Err(InstallerError::Cancelled);
        }
        id
    };

    on_event(StageEvent::Verifying);
    let (mut lock_file, canonical_path, reopened_id) =
        open_locked_read_file(&file_path, &filename, Some(cancel))?;
    if reopened_id != written_id {
        return Err(InstallerError::FileSecurityViolation(
            "staged file identity changed before verification".into(),
        ));
    }

    let verified = match verify_reader_with_cancel(
        &mut lock_file,
        edition.pubkey,
        &manifest.signature,
        manifest.channel,
        &manifest.version,
        edition,
        Some(cancel),
    ) {
        Ok(v) => v,
        Err(err) => {
            drop(lock_file);
            #[cfg(windows)]
            delete_verified_file(&canonical_path, reopened_id);
            return Err(err);
        }
    };

    if cancel.is_cancelled() {
        drop(lock_file);
        #[cfg(windows)]
        delete_verified_file(&canonical_path, reopened_id);
        return Err(InstallerError::Cancelled);
    }

    Ok(StagedInstaller {
        lock_file: Some(lock_file),
        staging_dir: Some(staging_dir),
        path: canonical_path,
        #[cfg(windows)]
        file_id: reopened_id,
        verified,
    })
}

#[cfg(target_os = "windows")]
mod win_exec {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ELEVATION_REQUIRED, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    use windows_sys::Win32::System::Threading::{
        CREATE_DEFAULT_ERROR_MODE, CreateProcessW, GetExitCodeProcess, INFINITE,
        PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    use crate::error::InstallerError;

    fn wide_null(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn system32_wide() -> Result<Vec<u16>, InstallerError> {
        let mut buf = vec![0u16; 260];
        // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()`.
        let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
        if len == 0 {
            return Err(InstallerError::LaunchFailed(
                "could not resolve System32 working directory".into(),
            ));
        }
        if (len as usize) >= buf.len() {
            buf.resize(len as usize + 1, 0);
            // SAFETY: `buf` has been resized to hold the full path plus NUL terminator.
            let len2 = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
            if len2 == 0 || (len2 as usize) >= buf.len() {
                return Err(InstallerError::LaunchFailed(
                    "could not resolve System32 working directory".into(),
                ));
            }
            buf.truncate(len2 as usize);
        } else {
            buf.truncate(len as usize);
        }
        buf.push(0);
        Ok(buf)
    }

    fn strip_extended_prefix_for_shell(path: &Path) -> Vec<u16> {
        let raw: Vec<u16> = path.as_os_str().encode_wide().collect();
        let prefix = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
        if raw.len() >= 7
            && raw[..4] == prefix
            && u8::try_from(raw[4]).is_ok_and(|b| b.is_ascii_alphabetic())
            && raw[5] == b':' as u16
            && raw[6] == b'\\' as u16
        {
            raw[4..].iter().copied().chain(std::iter::once(0)).collect()
        } else {
            raw.into_iter().chain(std::iter::once(0)).collect()
        }
    }

    fn wait_and_read_exit(process: HANDLE) -> Result<u32, InstallerError> {
        // SAFETY: `process` is a valid owned process handle; closed before returning on every branch.
        unsafe {
            let wait = WaitForSingleObject(process, INFINITE);
            if wait != WAIT_OBJECT_0 {
                let err = GetLastError();
                CloseHandle(process);
                return Err(InstallerError::LaunchFailed(format!(
                    "waiting for installer failed (wait={wait}, err={err})"
                )));
            }
            let mut exit_code: u32 = 1;
            let got = GetExitCodeProcess(process, &mut exit_code);
            let err = if got == 0 { GetLastError() } else { 0 };
            CloseHandle(process);
            if got == 0 {
                return Err(InstallerError::LaunchFailed(format!(
                    "could not read installer exit status (err={err})"
                )));
            }
            Ok(exit_code)
        }
    }

    fn launch_path_wide(path: &Path) -> Vec<u16> {
        let stripped = strip_extended_prefix_for_shell(path);
        if stripped.len() < 260 {
            stripped
        } else {
            wide_null(path.as_os_str())
        }
    }

    pub fn launch_and_wait_locked(path: &Path) -> Result<u32, InstallerError> {
        let work_dir = system32_wide()?;
        let app_wide = launch_path_wide(path);
        let app_no_nul = &app_wide[..app_wide.len().saturating_sub(1)];
        let mut cmd_wide: Vec<u16> = std::iter::once(b'"' as u16)
            .chain(app_no_nul.iter().copied())
            .chain([b'"' as u16, 0])
            .collect();

        // SAFETY: STARTUPINFOW is a plain C struct zero-initialized before Win32 use.
        let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        // SAFETY: PROCESS_INFORMATION is a plain C struct zero-initialized before CreateProcessW writes into it.
        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

        // SAFETY: `app_wide`, `cmd_wide`, and `work_dir` are valid NUL-terminated UTF-16 buffers for CreateProcessW.
        let created = unsafe {
            CreateProcessW(
                app_wide.as_ptr(),
                cmd_wide.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_DEFAULT_ERROR_MODE,
                null(),
                work_dir.as_ptr(),
                &si,
                &mut pi,
            )
        };

        if created != 0 {
            // SAFETY: `pi.hThread` is a valid owned handle returned by CreateProcessW.
            unsafe {
                CloseHandle(pi.hThread);
            }
            return wait_and_read_exit(pi.hProcess);
        }

        // SAFETY: GetLastError reads the calling thread's last Win32 error code immediately after failure.
        let err = unsafe { GetLastError() };
        if err == ERROR_ELEVATION_REQUIRED {
            let shell_app = strip_extended_prefix_for_shell(path);
            return launch_elevated_and_wait(&shell_app, &work_dir);
        }

        Err(InstallerError::LaunchFailed(format!(
            "CreateProcessW failed with Win32 error {err}"
        )))
    }

    fn launch_elevated_and_wait(app_wide: &[u16], work_dir: &[u16]) -> Result<u32, InstallerError> {
        let verb_wide = wide_null(OsStr::new("runas"));
        // SAFETY: SHELLEXECUTEINFOW is a plain C struct zero-initialized before setting fields and cbSize.
        let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        sei.lpVerb = verb_wide.as_ptr();
        sei.lpFile = app_wide.as_ptr();
        sei.lpDirectory = work_dir.as_ptr();
        sei.nShow = SW_SHOWNORMAL;

        // SAFETY: `sei` references valid NUL-terminated UTF-16 buffers for the duration of ShellExecuteExW.
        let ok = unsafe { ShellExecuteExW(&mut sei) };
        if ok == 0 {
            // SAFETY: GetLastError reads the calling thread's last Win32 error code immediately after failure.
            let err = unsafe { GetLastError() };
            return Err(InstallerError::LaunchFailed(format!(
                "ShellExecuteExW failed with Win32 error {err}"
            )));
        }
        if sei.hProcess.is_null() {
            return Err(InstallerError::LaunchFailed(
                "ShellExecuteExW did not return a process handle".into(),
            ));
        }
        wait_and_read_exit(sei.hProcess)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn exclusive_write_file_creates_writes_refuses_clobber_and_locks_on_windows() {
        #[cfg_attr(windows, allow(unused_mut))]
        let mut dir = create_private_staging_dir().expect("create private staging dir");
        let name = "kalem_0.1.0-alpha.7_x64-setup.exe";
        let path = dir.path.join(name);

        let (mut file, id) = create_exclusive_write_file(&path).expect("create exclusive file");
        #[cfg(not(windows))]
        dir.record_payload(name.to_string(), id);
        file.write_all(b"stub-payload").expect("write staged bytes");
        file.flush().expect("flush staged bytes");

        assert!(create_exclusive_write_file(&path).is_err());

        #[cfg(windows)]
        {
            assert!(
                OpenOptions::new().read(true).open(&path).is_err(),
                "share_mode(0) must block concurrent reads during write"
            );
            assert!(
                OpenOptions::new().write(true).open(&path).is_err(),
                "share_mode(0) must block concurrent writes during write"
            );
        }

        drop(file);

        let (lock_file, canonical, reopened_id) =
            open_locked_read_file(&path, name, None).expect("reopen locked read file");
        assert!(reopened_id == id);
        assert_eq!(canonical.file_name().and_then(|n| n.to_str()), Some(name));

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_SHARE_READ};

            let nsis_self_open = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(&path);
            assert!(
                nsis_self_open.is_ok(),
                "NSIS self-open (GENERIC_READ, FILE_SHARE_READ without FILE_SHARE_DELETE) must succeed while lock_file is held"
            );
            drop(nsis_self_open);

            assert!(
                OpenOptions::new().write(true).open(&path).is_err(),
                "locked read handle must block concurrent writers"
            );
            assert!(
                OpenOptions::new()
                    .access_mode(DELETE)
                    .share_mode(FILE_SHARE_READ)
                    .open(&path)
                    .is_err(),
                "locked read handle must block concurrent delete/rename"
            );
        }

        drop(lock_file);
        #[cfg(windows)]
        delete_verified_file(&canonical, reopened_id);
        drop(dir);
        assert!(!path.exists(), "staged file should be deleted after drop");
    }

    #[cfg(windows)]
    #[test]
    fn launch_and_wait_locked_executes_staged_windows_exe_and_cleans_up() {
        let dir = create_private_staging_dir().expect("create private staging dir");
        let dir_path = dir.path.clone();
        let name = "kalem_0.1.0-alpha.7_x64-setup.exe";
        let path = dir.path.join(name);

        let sys_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let host_exe = PathBuf::from(sys_root)
            .join("System32")
            .join("hostname.exe");
        let bytes = std::fs::read(&host_exe).expect("read System32 hostname.exe");

        let (mut writer, written_id) =
            create_exclusive_write_file(&path).expect("create exclusive exe");
        writer.write_all(&bytes).expect("write exe bytes");
        writer.flush().expect("flush exe bytes");
        drop(writer);

        let (lock_file, canonical, reopened_id) =
            open_locked_read_file(&path, name, None).expect("open locked read exe");
        assert!(reopened_id == written_id);

        let exit_code =
            win_exec::launch_and_wait_locked(&canonical).expect("launch locked staged exe");
        assert_eq!(exit_code, 0, "staged child exe should exit 0");

        drop(lock_file);
        delete_verified_file(&canonical, reopened_id);
        drop(dir);
        assert!(!path.exists(), "staged exe must be deleted after launch");
        assert!(
            !dir_path.exists(),
            "staging dir must be deleted after launch"
        );
    }
}
