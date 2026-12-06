use std::fs::File;
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
#[cfg(feature = "sync")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use crate::core::{Error, Result};

pub const TMP_SUFFIX: &str = ".kalem-tmp";

pub const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(150),
    Duration::from_millis(200),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub is_file: bool,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

pub type WatchFn = Box<dyn Fn(Vec<PathBuf>) + Send + 'static>;

pub type WatchGuard = Box<dyn Send>;

pub trait ProjectFs: Send + Sync {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn read_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
        let _ = max;
        self.read(path)
    }
    fn read_regular_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
        if self.is_link(path)? || !self.stat(path)?.is_some_and(|e| e.is_file) {
            return Err(not_regular());
        }
        self.read_max(path, max)
    }
    fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()>;
    #[cfg(feature = "sync")]
    fn write_sync_payload(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        self.write_synced(path, data)
    }
    fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn sync_dir(&self, dir: &Path) -> io::Result<()>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    fn append(&self, path: &Path, data: &[u8]) -> io::Result<()>;
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    fn remove_dir(&self, path: &Path) -> io::Result<()>;
    fn stat(&self, path: &Path) -> io::Result<Option<Entry>>;
    fn is_link(&self, path: &Path) -> io::Result<bool>;
    fn remove_link(&self, path: &Path) -> io::Result<()>;
    fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard>;

    fn retry_delays(&self) -> &[Duration] {
        &RETRY_DELAYS
    }

    fn write_atomic(&self, path: &Path, data: &[u8]) -> Result<()> {
        write_atomic(self, path, &tmp_path(path), |tmp| {
            self.write_synced(tmp, data)
        })
    }

    #[cfg(feature = "sync")]
    fn write_atomic_unique(&self, path: &Path, data: &[u8]) -> Result<()> {
        let tmp = unique_tmp(self, path)?;
        write_atomic(self, path, &tmp, |tmp| {
            self.write_synced(tmp, data).inspect_err(|_| {
                let _ = self.remove_file(tmp);
            })
        })
    }

    #[cfg(feature = "sync")]
    fn write_sync_payload_atomic(&self, path: &Path, data: &[u8]) -> Result<()> {
        write_atomic(self, path, &tmp_path(path), |tmp| {
            self.write_sync_payload(tmp, data)
        })
    }

    fn write_secret(&self, path: &Path, data: &[u8]) -> Result<()> {
        self.write_atomic(path, data)
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        self.rename_guarded(from, to, &mut || true).map(|_| ())
    }

    fn rename_guarded(
        &self,
        from: &Path,
        to: &Path,
        guard: &mut dyn FnMut() -> bool,
    ) -> Result<bool> {
        retry_busy(self.retry_delays(), || {
            if guard() {
                self.rename_once(from, to).map(|()| true)
            } else {
                Ok(false)
            }
        })
        .map_err(|e| rename_error(from, to, e))
    }

    #[cfg(feature = "sync")]
    fn rename_new_once(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[cfg(feature = "sync")]
    fn link_new_once(&self, _tmp: &Path, _to: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[cfg(feature = "sync")]
    fn no_replace_degraded(&self) {}

    #[cfg(feature = "sync")]
    fn install_new(&self, tmp: &Path, to: &Path) -> Result<()> {
        no_replace(
            &mut FsInstall {
                fs: self,
                from: tmp,
                to,
            },
            tmp,
            to,
            true,
        )
    }

    #[cfg(feature = "sync")]
    fn rename_new(&self, from: &Path, to: &Path) -> Result<()> {
        no_replace(&mut FsInstall { fs: self, from, to }, from, to, false)
    }

    #[cfg(feature = "sync")]
    fn write_sync_payload_new_atomic(&self, path: &Path, data: &[u8]) -> Result<()> {
        let tmp = unique_tmp(self, path)?;
        self.write_sync_payload(&tmp, data)
            .map_err(|e| io_err(&tmp, e))?;
        if let Err(e) = self.install_new(&tmp, path) {
            let _ = self.remove_file(&tmp);
            return Err(e);
        }
        if let Some(dir) = path.parent() {
            self.sync_dir(dir).map_err(|e| io_err(dir, e))?;
        }
        Ok(())
    }

    #[cfg(feature = "sync")]
    fn write_sync_payload_guarded_atomic(
        &self,
        path: &Path,
        data: &[u8],
        guard: &mut dyn FnMut() -> bool,
    ) -> Result<bool> {
        let tmp = tmp_path(path);
        self.write_sync_payload(&tmp, data)
            .map_err(|e| io_err(&tmp, e))?;
        match self.rename_guarded(&tmp, path, guard) {
            Ok(true) => {
                if let Some(dir) = path.parent() {
                    self.sync_dir(dir).map_err(|e| io_err(dir, e))?;
                }
                Ok(true)
            }
            Ok(false) => {
                let _ = self.remove_file(&tmp);
                Ok(false)
            }
            Err(e) => {
                let _ = self.remove_file(&tmp);
                Err(e)
            }
        }
    }
}

fn retry_busy<T>(delays: &[Duration], mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut delays = delays.iter();
    loop {
        match attempt() {
            Err(e) if is_busy(&e) => match delays.next() {
                Some(delay) => std::thread::sleep(*delay),
                None => return Err(e),
            },
            result => return result,
        }
    }
}

fn rename_error(from: &Path, to: &Path, e: io::Error) -> Error {
    if is_busy(&e) {
        Error::Busy(to.to_path_buf())
    } else {
        io_err(from, e)
    }
}

#[cfg(feature = "sync")]
trait NoReplace {
    fn try_rename(&mut self) -> io::Result<()>;
    fn try_link(&mut self) -> io::Result<()>;
    fn recheck_and_rename(&mut self) -> Result<()>;
}

#[cfg(feature = "sync")]
fn no_replace(install: &mut impl NoReplace, from: &Path, to: &Path, is_temp: bool) -> Result<()> {
    let mut result = install.try_rename();
    let unsupported = |result: &io::Result<()>| {
        result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::Unsupported)
    };
    if is_temp && unsupported(&result) {
        result = install.try_link();
    }
    if unsupported(&result) {
        return install.recheck_and_rename();
    }
    result.map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            Error::AlreadyExists(to.to_path_buf())
        } else {
            rename_error(from, to, e)
        }
    })
}

#[cfg(feature = "sync")]
struct FsInstall<'a, F: ?Sized> {
    fs: &'a F,
    from: &'a Path,
    to: &'a Path,
}

#[cfg(feature = "sync")]
impl<F: ProjectFs + ?Sized> NoReplace for FsInstall<'_, F> {
    fn try_rename(&mut self) -> io::Result<()> {
        retry_busy(self.fs.retry_delays(), || {
            self.fs.rename_new_once(self.from, self.to)
        })
    }

    fn try_link(&mut self) -> io::Result<()> {
        retry_busy(self.fs.retry_delays(), || {
            self.fs.link_new_once(self.from, self.to)
        })
    }

    fn recheck_and_rename(&mut self) -> Result<()> {
        self.fs.no_replace_degraded();
        let mut check = Ok(false);
        let moved = self.fs.rename_guarded(self.from, self.to, &mut || {
            check = path_is_free(self.fs, self.to);
            matches!(check, Ok(true))
        })?;
        if moved {
            return Ok(());
        }
        check.map_err(|e| io_err(self.to, e))?;
        Err(Error::AlreadyExists(self.to.to_path_buf()))
    }
}

#[cfg(feature = "sync")]
fn path_is_free(fs: &(impl ProjectFs + ?Sized), path: &Path) -> io::Result<bool> {
    Ok(!fs.is_link(path)? && fs.stat(path)?.is_none())
}

#[cfg(feature = "sync")]
pub fn unique_tmp(fs: &(impl ProjectFs + ?Sized), path: &Path) -> Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    unused_tmp_path(fs, path, &NEXT)
}

#[cfg(feature = "sync")]
fn unused_tmp_path(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    nonce: &AtomicU64,
) -> Result<PathBuf> {
    loop {
        let tmp = nonce_tmp_path(path, nonce.fetch_add(1, Ordering::Relaxed));
        if path_is_free(fs, &tmp).map_err(|e| io_err(&tmp, e))? {
            return Ok(tmp);
        }
    }
}

#[cfg(feature = "sync")]
fn nonce_tmp_path(path: &Path, nonce: u64) -> PathBuf {
    path.with_file_name(format!(
        ".kalem.{:x}.{nonce:x}{TMP_SUFFIX}",
        std::process::id()
    ))
}

fn write_atomic(
    fs: &(impl ProjectFs + ?Sized),
    path: &Path,
    tmp: &Path,
    write: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    write(tmp).map_err(|e| io_err(tmp, e))?;
    if let Err(e) = fs.rename(tmp, path) {
        let _ = fs.remove_file(tmp);
        return Err(e);
    }
    if let Some(dir) = path.parent() {
        fs.sync_dir(dir).map_err(|e| io_err(dir, e))?;
    }
    Ok(())
}

pub fn tmp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(TMP_SUFFIX);
    PathBuf::from(s)
}

pub fn canonical(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok()
}

pub fn io_err(path: &Path, source: io::Error) -> Error {
    Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Debug)]
struct DirOpenFailed(io::Error);

impl std::fmt::Display for DirOpenFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for DirOpenFailed {}

#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "only the Unix folder flush opens a folder")
)]
pub(crate) fn dir_open_error(e: io::Error) -> io::Error {
    io::Error::new(e.kind(), DirOpenFailed(e))
}

pub(crate) fn is_dir_open_error(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<DirOpenFailed>())
}

pub fn is_busy(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::ResourceBusy {
        return true;
    }
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(any(
    target_os = "linux",
    target_os = "android",
    all(windows, feature = "sync")
))]
const LARGE_WRITE: usize = 8 * 1024 * 1024;
#[cfg(any(target_os = "linux", target_os = "android"))]
const SYNC_STEP: Option<usize> = Some(LARGE_WRITE);
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const SYNC_STEP: Option<usize> = None;

trait SyncSink {
    fn sink_write(&mut self, data: &[u8]) -> io::Result<()>;
    fn sink_sync_data(&mut self) -> io::Result<()>;
    fn sink_sync_all(&mut self) -> io::Result<()>;
}

impl SyncSink for File {
    fn sink_write(&mut self, data: &[u8]) -> io::Result<()> {
        self.write_all(data)
    }
    fn sink_sync_data(&mut self) -> io::Result<()> {
        #[cfg(all(test, feature = "sync"))]
        let _wait = crate::sync::command_timing_tests::waits::Wait::FileFlush.measure();
        self.sync_data()
    }
    fn sink_sync_all(&mut self) -> io::Result<()> {
        #[cfg(all(test, feature = "sync"))]
        let _wait = crate::sync::command_timing_tests::waits::Wait::FileFlush.measure();
        self.sync_all()
    }
}

fn write_in_steps(sink: &mut impl SyncSink, data: &[u8], step: Option<usize>) -> io::Result<()> {
    match step.filter(|&s| data.len() > s) {
        Some(s) => {
            for chunk in data.chunks(s) {
                sink.sink_write(chunk)?;
                sink.sink_sync_data()?;
            }
            sink.sink_sync_all()
        }
        None => {
            sink.sink_write(data)?;
            sink.sink_sync_all()
        }
    }
}

enum WriteKind {
    Regular,
    #[cfg(feature = "sync")]
    SyncPayload,
}

fn with_write_priority(
    file: &mut File,
    size: usize,
    kind: WriteKind,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    #[cfg(all(
        feature = "sync",
        any(
            target_os = "linux",
            all(target_os = "android", target_pointer_width = "64")
        )
    ))]
    let _priority = if matches!(kind, WriteKind::SyncPayload) && size > LARGE_WRITE {
        ThreadIoPriority::lower()
    } else {
        None
    };

    #[cfg(all(feature = "sync", windows))]
    if matches!(kind, WriteKind::SyncPayload) && size > LARGE_WRITE {
        let _ = lower_file_io_priority(file);
    }

    #[cfg(not(all(
        feature = "sync",
        any(
            target_os = "linux",
            all(target_os = "android", target_pointer_width = "64"),
            windows
        )
    )))]
    let _ = (kind, size);

    write(file)
}

#[cfg(all(
    feature = "sync",
    any(
        target_os = "linux",
        all(target_os = "android", target_pointer_width = "64")
    )
))]
struct ThreadIoPriority(libc::c_int);

#[cfg(all(
    feature = "sync",
    any(
        target_os = "linux",
        all(target_os = "android", target_pointer_width = "64")
    )
))]
impl ThreadIoPriority {
    const PROCESS: libc::c_int = 1;
    const CLASS_SHIFT: u32 = 13;
    const IDLE: libc::c_int = 3 << Self::CLASS_SHIFT;

    fn get() -> libc::c_int {
        // SAFETY: IOPRIO_WHO_PROCESS with who=0 addresses the calling thread.
        unsafe { libc::syscall(libc::SYS_ioprio_get, Self::PROCESS, 0) as libc::c_int }
    }

    fn set(priority: libc::c_int) -> bool {
        // SAFETY: These arguments address only the calling thread and pass no pointers.
        unsafe { libc::syscall(libc::SYS_ioprio_set, Self::PROCESS, 0, priority) == 0 }
    }

    fn lower() -> Option<Self> {
        let previous = Self::get();
        if matches!(previous >> Self::CLASS_SHIFT, 0 | 2) && Self::set(Self::IDLE) {
            Some(Self(previous))
        } else {
            None
        }
    }
}

#[cfg(all(
    feature = "sync",
    any(
        target_os = "linux",
        all(target_os = "android", target_pointer_width = "64")
    )
))]
impl Drop for ThreadIoPriority {
    fn drop(&mut self) {
        if !Self::set(self.0) {
            crate::core::log("could not restore the sync thread's I/O priority");
        }
    }
}

#[cfg(all(feature = "sync", windows))]
fn lower_file_io_priority(file: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_IO_PRIORITY_HINT_INFO, FileIoPriorityHintInfo, IoPriorityHintLow,
        SetFileInformationByHandle,
    };

    // adr:platform-os-quirks
    #[repr(C, align(8))]
    struct AlignedHint(FILE_IO_PRIORITY_HINT_INFO);
    let hint = AlignedHint(FILE_IO_PRIORITY_HINT_INFO {
        PriorityHint: IoPriorityHintLow,
    });
    // SAFETY: The handle and aligned buffer stay live for the call; the OS associates the hint with this handle until it closes.
    let result = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileIoPriorityHintInfo,
            std::ptr::from_ref(&hint.0).cast(),
            size_of::<FILE_IO_PRIORITY_HINT_INFO>() as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(feature = "sync")]
pub(crate) fn with_background_io<T>(run: impl FnOnce() -> T) -> T {
    #[cfg(any(
        target_os = "linux",
        all(target_os = "android", target_pointer_width = "64")
    ))]
    let _priority = ThreadIoPriority::lower();
    #[cfg(windows)]
    let _priority = BackgroundThread::enter();
    run()
}

#[cfg(all(feature = "sync", windows))]
struct BackgroundThread;

#[cfg(all(feature = "sync", windows))]
impl BackgroundThread {
    fn enter() -> Option<Self> {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        // SAFETY: The pseudo-handle addresses only the calling thread.
        (unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) } != 0)
            .then_some(Self)
    }
}

#[cfg(all(feature = "sync", windows))]
impl Drop for BackgroundThread {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_END,
        };
        // SAFETY: This guard is created and dropped on the calling thread.
        if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END) } == 0 {
            crate::core::log("could not restore the History thread's I/O priority");
        }
    }
}

#[cfg(all(feature = "sync", any(target_os = "linux", target_os = "android")))]
fn linux_rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;

    let from = CString::new(from.as_os_str().as_encoded_bytes())?;
    let to = CString::new(to.as_os_str().as_encoded_bytes())?;
    // SAFETY: Both pointers refer to live, NUL-terminated path buffers.
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(linux_rename_new_error(io::Error::last_os_error()))
    }
}

#[cfg(all(feature = "sync", any(target_os = "linux", target_os = "android")))]
fn linux_rename_new_error(e: io::Error) -> io::Error {
    if matches!(
        e.raw_os_error(),
        Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP)
    ) {
        io::ErrorKind::Unsupported.into()
    } else {
        e
    }
}

#[cfg(all(feature = "sync", windows))]
fn windows_rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let from = windows_rename_path(from)?;
    let to = windows_rename_path(to)?;
    // SAFETY: The buffers are NUL-terminated and remain live through the call; zero flags requests a move without replacement.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(all(feature = "sync", windows))]
fn windows_rename_path(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};

    let path = std::path::absolute(path)?;
    let mut wide: Vec<u16> = if let Some(Component::Prefix(prefix)) = path.components().next() {
        match prefix.kind() {
            Prefix::Disk(_) => r"\\?\"
                .encode_utf16()
                .chain(path.as_os_str().encode_wide())
                .collect(),
            Prefix::UNC(..) => r"\\?\UNC\"
                .encode_utf16()
                .chain(path.as_os_str().encode_wide().skip(2))
                .collect(),
            _ => path.as_os_str().encode_wide().collect(),
        }
    } else {
        path.as_os_str().encode_wide().collect()
    };
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
}

#[cfg(feature = "sync")]
fn link_new_error(e: io::Error) -> io::Error {
    use io::ErrorKind::{CrossesDevices, PermissionDenied, TooManyLinks, Unsupported};
    if matches!(
        e.kind(),
        CrossesDevices | PermissionDenied | TooManyLinks | Unsupported
    ) {
        Unsupported.into()
    } else {
        e
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct StdFs;

impl StdFs {
    fn write_file(path: &Path, data: &[u8], kind: WriteKind) -> io::Result<()> {
        let mut file = open_fresh_tmp(path, false)?;
        with_write_priority(&mut file, data.len(), kind, |file| {
            write_in_steps(file, data, SYNC_STEP)
        })
    }
}

impl ProjectFs for StdFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn read_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
        use std::io::Read;
        let mut out = Vec::new();
        std::fs::File::open(path)?
            .take(max.saturating_add(1))
            .read_to_end(&mut out)?;
        Ok(out)
    }

    fn read_regular_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
        use std::io::Read;
        let before = std::fs::symlink_metadata(path)?;
        if !before.is_file() {
            return Err(not_regular());
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true);
        #[cfg(all(feature = "sync", any(target_os = "linux", target_os = "android")))]
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let file = opts.open(path)?;
        let after = file.metadata()?;
        if !after.is_file() || !same_file(&before, &after) {
            return Err(not_regular());
        }
        let mut out = Vec::new();
        file.take(max.saturating_add(1)).read_to_end(&mut out)?;
        Ok(out)
    }

    fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        Self::write_file(path, data, WriteKind::Regular)
    }

    #[cfg(feature = "sync")]
    fn write_sync_payload(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        Self::write_file(path, data, WriteKind::SyncPayload)
    }

    fn write_secret(&self, path: &Path, data: &[u8]) -> Result<()> {
        let tmp = tmp_path(path);
        write_secret_tmp(&tmp, data).map_err(|e| io_err(&tmp, e))?;
        if let Err(e) = self.rename(&tmp, path) {
            let _ = self.remove_file(&tmp);
            return Err(e);
        }
        if let Some(dir) = path.parent() {
            self.sync_dir(dir).map_err(|e| io_err(dir, e))?;
        }
        Ok(())
    }

    fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    #[cfg(all(feature = "sync", any(target_os = "linux", target_os = "android")))]
    fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        linux_rename_new(from, to)
    }

    #[cfg(all(feature = "sync", windows))]
    fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        windows_rename_new(from, to)
    }

    #[cfg(feature = "sync")]
    fn link_new_once(&self, tmp: &Path, to: &Path) -> io::Result<()> {
        std::fs::hard_link(tmp, to).map_err(link_new_error)?;
        if let Err(e) = self.remove_file(tmp) {
            crate::core::log(&format!(
                "sync: new file installed but its temporary link could not be removed: {}",
                crate::core::shown::err(&e)
            ));
        }
        Ok(())
    }

    #[cfg(feature = "sync")]
    fn no_replace_degraded(&self) {
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            crate::core::log("this disk can't create a file without replacing; sync re-checks just before each rename");
        });
    }

    fn sync_dir(&self, dir: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            let file = std::fs::File::open(dir).map_err(dir_open_error)?;
            #[cfg(all(test, feature = "sync"))]
            let _wait = crate::sync::command_timing_tests::waits::Wait::DirectoryFlush.measure();
            file.sync_all()?;
        }
        #[cfg(not(unix))]
        let _ = dir;
        Ok(())
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    fn append(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        f.write_all(data)?;
        #[cfg(all(test, feature = "sync"))]
        let _wait = crate::sync::command_timing_tests::waits::Wait::StatsAppendFlush.measure();
        f.sync_all()
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for item in std::fs::read_dir(dir)? {
            let item = item?;
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            let meta = match item.metadata() {
                Ok(meta) => meta,
                Err(e) if e.kind() == io::ErrorKind::NotFound && name.ends_with(TMP_SUFFIX) => {
                    continue;
                }
                Err(e) => return Err(e),
            };
            out.push(Entry {
                name,
                is_dir: meta.is_dir(),
                is_file: meta.is_file(),
                modified: meta.modified().ok(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir(path)
    }

    fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
        match std::fs::metadata(path) {
            Ok(meta) => Ok(Some(Entry {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                is_dir: meta.is_dir(),
                is_file: meta.is_file(),
                modified: meta.modified().ok(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            })),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn is_link(&self, path: &Path) -> io::Result<bool> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) => Ok(meta.file_type().is_symlink()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn remove_link(&self, path: &Path) -> io::Result<()> {
        if !self.is_link(path)? {
            return Err(io::Error::other("not a link"));
        }
        std::fs::remove_file(path).or_else(|e| std::fs::remove_dir(path).map_err(|_| e))
    }

    fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
        watch_std(root, on_change)
    }
}

fn write_secret_tmp(tmp: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = open_fresh_tmp(tmp, true)?;
    write_in_steps(&mut file, data, SYNC_STEP)
}

const STALE_TMP_TRIES: usize = 3;

fn open_fresh_tmp(tmp: &Path, secret: bool) -> io::Result<File> {
    let open = || {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if secret {
            opts.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = secret;
        opts.open(tmp)
    };
    let mut tries = 0;
    let file = loop {
        match open() {
            Ok(file) => break file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < STALE_TMP_TRIES => {
                tries += 1;
                match std::fs::symlink_metadata(tmp) {
                    Ok(meta) if meta.is_file() => match std::fs::remove_file(tmp) {
                        Ok(()) => {}
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => return Err(e),
                    },
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    _ => return Err(not_regular_tmp()),
                }
            }
            Err(e) => return Err(e),
        }
    };
    if !file.metadata()?.is_file() {
        return Err(not_regular_tmp());
    }
    Ok(file)
}

fn not_regular_tmp() -> io::Error {
    io::Error::other("refusing a non-regular tmp file")
}

fn not_regular() -> io::Error {
    io::Error::other("not a regular file")
}

#[cfg(unix)]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
}

fn watch_std(root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
    use notify::event::{AccessKind, AccessMode};
    use notify::{EventKind, RecursiveMode};
    use notify_debouncer_full::{DebounceEventResult, NoCache, new_debouncer, new_debouncer_opt};

    let to_io = |e: notify::Error| io::Error::other(e.to_string());
    let debounce = Duration::from_millis(300);
    let handler = move |res: DebounceEventResult| {
        if let Ok(events) = res {
            let mut paths: Vec<PathBuf> = events
                .into_iter()
                .filter(|e| {
                    !matches!(
                        e.event.kind,
                        EventKind::Access(
                            AccessKind::Open(_)
                                | AccessKind::Read
                                | AccessKind::Close(AccessMode::Read | AccessMode::Execute)
                        )
                    )
                })
                .flat_map(|e| e.event.paths)
                .collect();
            paths.sort();
            paths.dedup();
            if !paths.is_empty() {
                on_change(paths);
            }
        }
    };
    if cfg!(target_os = "linux") && root.starts_with("/mnt/") {
        let config = notify::Config::default().with_poll_interval(Duration::from_secs(1));
        let mut d = new_debouncer_opt::<_, notify::PollWatcher, NoCache>(
            debounce, None, handler, NoCache, config,
        )
        .map_err(to_io)?;
        d.watch(root, RecursiveMode::Recursive).map_err(to_io)?;
        Ok(Box::new(d))
    } else {
        let mut d = new_debouncer(debounce, None, handler).map_err(to_io)?;
        d.watch(root, RecursiveMode::Recursive).map_err(to_io)?;
        Ok(Box::new(d))
    }
}

#[cfg(test)]
pub mod fault {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[cfg(feature = "sync")]
    type RenameRace = (PathBuf, Vec<u8>, usize);

    #[cfg(feature = "sync")]
    type StalledWrite = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);

    #[derive(Debug, Default)]
    pub struct FaultFs {
        #[cfg(feature = "sync")]
        pub stall_next_write: std::sync::Mutex<Option<StalledWrite>>,
        #[cfg(feature = "sync")]
        pub hold_next_write: std::sync::Mutex<Option<StalledWrite>>,
        pub fail_renames: AtomicUsize,
        pub ok_renames: AtomicUsize,
        pub fail_reads: AtomicUsize,
        pub plain_reads: std::sync::Mutex<Vec<PathBuf>>,
        pub fail_list_at: std::sync::Mutex<Option<PathBuf>>,
        pub rename_calls: AtomicUsize,
        #[cfg(feature = "sync")]
        pub race_before_rename: std::sync::Mutex<Option<RenameRace>>,
        #[cfg(feature = "sync")]
        pub race_after_tmp_write: std::sync::Mutex<Option<(PathBuf, Vec<u8>)>>,
        #[cfg(feature = "sync")]
        pub race_before_remove: std::sync::Mutex<Option<(PathBuf, Vec<u8>)>>,
        #[cfg(feature = "sync")]
        pub no_replace_unsupported: std::sync::atomic::AtomicBool,
        pub fail_writes: AtomicUsize,
        pub ok_writes: AtomicUsize,
        pub panic_write_at: AtomicUsize,
        pub fail_sync_dirs: AtomicUsize,
        pub fail_appends: AtomicUsize,
        pub fail_removes: AtomicUsize,
        pub ok_removes: AtomicUsize,
        pub real_delays: bool,
        pub full_above: AtomicUsize,
    }

    impl FaultFs {
        fn before_rename(&self, _to: &Path) -> io::Result<()> {
            self.rename_calls.fetch_add(1, Ordering::SeqCst);
            #[cfg(feature = "sync")]
            {
                let mut race = self.race_before_rename.lock().unwrap();
                if let Some((target, _, skip)) = race.as_mut()
                    && target == _to
                {
                    if *skip == 0 {
                        let (target, bytes, _) = race.take().unwrap();
                        std::fs::write(target, bytes)?;
                    } else {
                        *skip -= 1;
                    }
                }
            }
            if !take(&self.ok_renames) && take(&self.fail_renames) {
                return Err(io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "injected sharing violation (os error 32)",
                ));
            }
            Ok(())
        }

        pub fn failing_renames(n: usize) -> Self {
            let fs = Self::default();
            fs.fail_renames.store(n, Ordering::SeqCst);
            fs
        }

        pub fn renames(&self) -> usize {
            self.rename_calls.load(Ordering::SeqCst)
        }
    }

    fn take(counter: &AtomicUsize) -> bool {
        counter
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
    }

    impl ProjectFs for FaultFs {
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            self.plain_reads.lock().unwrap().push(path.to_path_buf());
            if take(&self.fail_reads) {
                return Err(io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "injected sharing violation on read (os error 32)",
                ));
            }
            StdFs.read(path)
        }
        fn read_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
            if take(&self.fail_reads) {
                return Err(io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "injected sharing violation on read (os error 32)",
                ));
            }
            StdFs.read_max(path, max)
        }
        fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            if self.panic_write_at.load(Ordering::SeqCst) > 0
                && self.panic_write_at.fetch_sub(1, Ordering::SeqCst) == 1
            {
                panic!("FaultFs: injected panic on write");
            }
            if !take(&self.ok_writes) && take(&self.fail_writes) {
                return Err(io::Error::other("injected write failure"));
            }
            let room = self.full_above.load(Ordering::SeqCst);
            if room > 0 && data.len() > room {
                return Err(io::Error::from(io::ErrorKind::StorageFull));
            }
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().contains(".csv"))
                && take(&self.fail_appends)
            {
                return Err(io::Error::other("injected stats write failure"));
            }
            #[cfg(feature = "sync")]
            if let Some((entered, release)) = self.stall_next_write.lock().unwrap().take() {
                entered.send(()).unwrap();
                let _ = release.recv_timeout(Duration::from_millis(175));
            }
            #[cfg(feature = "sync")]
            if let Some((entered, release)) = self.hold_next_write.lock().unwrap().take() {
                let _ = entered.send(());
                let _ = release.recv();
            }
            StdFs.write_synced(path, data)?;
            #[cfg(feature = "sync")]
            if path
                .as_os_str()
                .as_encoded_bytes()
                .ends_with(TMP_SUFFIX.as_bytes())
                && let Some((target, bytes)) = self.race_after_tmp_write.lock().unwrap().take()
            {
                std::fs::write(target, bytes)?;
            }
            Ok(())
        }
        fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()> {
            #[cfg(feature = "sync")]
            {
                let mut race = self.race_before_remove.lock().unwrap();
                if race.as_ref().is_some_and(|(target, _)| target == from) {
                    let (target, bytes) = race.take().unwrap();
                    std::fs::write(target, bytes)?;
                }
            }
            self.before_rename(to)?;
            StdFs.rename_once(from, to)
        }
        #[cfg(feature = "sync")]
        fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.before_rename(to)?;
            if self.no_replace_unsupported.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::Unsupported.into());
            }
            StdFs.rename_new_once(from, to)
        }
        #[cfg(feature = "sync")]
        fn link_new_once(&self, tmp: &Path, to: &Path) -> io::Result<()> {
            if self.no_replace_unsupported.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::Unsupported.into());
            }
            StdFs.link_new_once(tmp, to)
        }
        fn sync_dir(&self, dir: &Path) -> io::Result<()> {
            if take(&self.fail_sync_dirs) {
                return Err(io::Error::other("injected sync_dir failure"));
            }
            StdFs.sync_dir(dir)
        }
        fn create_dir_all(&self, path: &Path) -> io::Result<()> {
            StdFs.create_dir_all(path)
        }
        fn append(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            if take(&self.fail_appends) {
                return Err(io::Error::other("injected append failure"));
            }
            StdFs.append(path, data)
        }
        fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
            if self.fail_list_at.lock().unwrap().as_deref() == Some(dir) {
                return Err(io::Error::other("injected directory listing failure"));
            }
            StdFs.list(dir)
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            #[cfg(feature = "sync")]
            {
                let mut race = self.race_before_remove.lock().unwrap();
                if race.as_ref().is_some_and(|(target, _)| target == path) {
                    let (target, bytes) = race.take().unwrap();
                    std::fs::write(target, bytes)?;
                }
            }
            if !take(&self.ok_removes) && take(&self.fail_removes) {
                return Err(io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "injected sharing violation on remove (os error 32)",
                ));
            }
            StdFs.remove_file(path)
        }
        fn remove_dir(&self, path: &Path) -> io::Result<()> {
            StdFs.remove_dir(path)
        }
        fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
            StdFs.stat(path)
        }
        fn is_link(&self, path: &Path) -> io::Result<bool> {
            StdFs.is_link(path)
        }
        fn remove_link(&self, path: &Path) -> io::Result<()> {
            StdFs.remove_link(path)
        }
        fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
            StdFs.watch(root, on_change)
        }
        fn retry_delays(&self) -> &[Duration] {
            if self.real_delays {
                &RETRY_DELAYS
            } else {
                &[Duration::ZERO; 4]
            }
        }
    }

    pub struct NoSyncFs;

    impl ProjectFs for NoSyncFs {
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            StdFs.read(path)
        }
        fn read_max(&self, path: &Path, max: u64) -> io::Result<Vec<u8>> {
            StdFs.read_max(path, max)
        }
        fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            std::fs::write(path, data)
        }
        fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()> {
            StdFs.rename_once(from, to)
        }
        #[cfg(feature = "sync")]
        fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
            StdFs.rename_new_once(from, to)
        }
        #[cfg(feature = "sync")]
        fn link_new_once(&self, tmp: &Path, to: &Path) -> io::Result<()> {
            StdFs.link_new_once(tmp, to)
        }
        fn sync_dir(&self, dir: &Path) -> io::Result<()> {
            if cfg!(unix) {
                std::fs::File::open(dir)
                    .map(|_| ())
                    .map_err(super::dir_open_error)
            } else {
                Ok(())
            }
        }
        fn create_dir_all(&self, path: &Path) -> io::Result<()> {
            StdFs.create_dir_all(path)
        }
        fn append(&self, path: &Path, data: &[u8]) -> io::Result<()> {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?
                .write_all(data)
        }
        fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
            StdFs.list(dir)
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            StdFs.remove_file(path)
        }
        fn remove_dir(&self, path: &Path) -> io::Result<()> {
            StdFs.remove_dir(path)
        }
        fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
            StdFs.stat(path)
        }
        fn is_link(&self, path: &Path) -> io::Result<bool> {
            StdFs.is_link(path)
        }
        fn remove_link(&self, path: &Path) -> io::Result<()> {
            StdFs.remove_link(path)
        }
        fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
            StdFs.watch(root, on_change)
        }
    }
}

#[cfg(all(test, feature = "sync", target_os = "linux"))]
#[test]
fn sync_payload_priority_is_scoped_to_large_writes() {
    let original = ThreadIoPriority::get();
    assert!(original >= 0);
    let baseline = 2 << ThreadIoPriority::CLASS_SHIFT | 4;
    assert!(ThreadIoPriority::set(baseline));
    let _original = ThreadIoPriority(original);
    let mut file = tempfile::tempfile().unwrap();

    for (size, kind, expected) in [
        (LARGE_WRITE + 1, WriteKind::Regular, baseline),
        (LARGE_WRITE, WriteKind::SyncPayload, baseline),
        (
            LARGE_WRITE + 1,
            WriteKind::SyncPayload,
            ThreadIoPriority::IDLE,
        ),
    ] {
        let error = with_write_priority(&mut file, size, kind, |_| {
            assert_eq!(ThreadIoPriority::get(), expected);
            Err(io::Error::other("write failed"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "write failed");
        assert_eq!(ThreadIoPriority::get(), baseline);
    }
}

#[cfg(all(test, feature = "sync", target_os = "linux"))]
#[test]
fn l3_c2a_priority_git_turn_is_idle_and_restores_the_worker() {
    let original = ThreadIoPriority::get();
    assert!(original >= 0);
    let baseline = 2 << ThreadIoPriority::CLASS_SHIFT | 4;
    assert!(ThreadIoPriority::set(baseline));
    let _original = ThreadIoPriority(original);
    with_background_io(|| assert_eq!(ThreadIoPriority::get(), ThreadIoPriority::IDLE));
    assert_eq!(ThreadIoPriority::get(), baseline);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    use super::fault::FaultFs;
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn real_watcher_ignores_reads_and_reports_writes() {
        use std::sync::mpsc;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.md");
        std::fs::write(&path, b"scene").unwrap();
        let (tx, rx) = mpsc::channel();
        let _guard = StdFs
            .watch(
                dir.path(),
                Box::new(move |paths| {
                    let _ = tx.send(paths);
                }),
            )
            .unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"scene");
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(1)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));

        std::fs::write(&path, b"new text").unwrap();
        assert!(
            rx.recv_timeout(Duration::from_secs(5))
                .expect("external write notification")
                .contains(&path)
        );
    }

    #[test]
    fn write_atomic_replaces_and_leaves_no_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        StdFs.write_atomic(&p, b"one").unwrap();
        StdFs.write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        let names: Vec<_> = StdFs
            .list(dir.path())
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["a.md"]);
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_refuses_a_linked_tmp_and_replaces_a_stale_one() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        let victim = dir.path().join("victim.txt");
        std::fs::write(&victim, b"keep me").unwrap();
        std::os::unix::fs::symlink(&victim, tmp_path(&p)).unwrap();
        assert!(StdFs.write_atomic(&p, b"attack").is_err());
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
        assert!(!p.exists());

        std::fs::remove_file(tmp_path(&p)).unwrap();
        std::fs::write(tmp_path(&p), b"stale leftover").unwrap();
        StdFs.write_atomic(&p, b"fresh").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"fresh");
        assert!(!tmp_path(&p).exists());
    }

    #[cfg(unix)]
    #[test]
    fn read_regular_max_refuses_links_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        std::fs::write(&file, vec![b'a'; 100]).unwrap();
        assert_eq!(StdFs.read_regular_max(&file, 10).unwrap().len(), 11);
        assert_eq!(StdFs.read_regular_max(&file, 100).unwrap().len(), 100);
        let link = dir.path().join("link.md");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(StdFs.read_regular_max(&link, 100).is_err());
        assert!(StdFs.read_regular_max(dir.path(), 100).is_err());
    }

    #[test]
    fn three_busy_renames_still_save() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        let fs = FaultFs::failing_renames(3);
        fs.write_atomic(&p, b"saved").unwrap();
        assert_eq!(fs.renames(), 4);
        assert_eq!(std::fs::read(&p).unwrap(), b"saved");
    }

    #[test]
    fn six_busy_renames_return_busy_and_keep_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        std::fs::write(&p, b"old").unwrap();
        let fs = FaultFs::failing_renames(6);
        let err = fs.write_atomic(&p, b"new").unwrap_err();
        assert!(matches!(err, Error::Busy(_)), "{err:?}");
        assert_eq!(fs.renames(), 5, "5 tries, then give up");
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
        assert!(!tmp_path(&p).exists(), "tmp file cleaned up");
    }

    #[test]
    #[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
    fn real_backoff_takes_about_half_a_second() {
        let dir = tempfile::tempdir().unwrap();
        let fs = FaultFs {
            real_delays: true,
            ..FaultFs::failing_renames(10)
        };
        let tmp = dir.path().join("a.md.kalem-tmp");
        std::fs::write(&tmp, b"x").unwrap();
        let t = Instant::now();
        let err = fs.rename(&tmp, &dir.path().join("a.md")).unwrap_err();
        let ms = t.elapsed().as_millis();
        assert!(matches!(err, Error::Busy(_)));
        assert!((450..1500).contains(&ms), "took {ms} ms");
    }

    #[test]
    fn failed_tmp_write_is_io_error_and_target_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        std::fs::write(&p, b"old").unwrap();
        let fs = FaultFs::default();
        fs.fail_writes.store(1, Ordering::SeqCst);
        assert!(matches!(
            fs.write_atomic(&p, b"new").unwrap_err(),
            Error::Io { .. }
        ));
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
    }

    #[test]
    fn other_rename_errors_are_not_retried() {
        let dir = tempfile::tempdir().unwrap();
        let fs = FaultFs::default();
        let err = fs
            .rename(&dir.path().join("missing"), &dir.path().join("b"))
            .unwrap_err();
        assert!(matches!(err, Error::Io { .. }));
        assert_eq!(fs.renames(), 1);
    }

    #[test]
    fn append_creates_then_appends() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.csv");
        StdFs.append(&p, b"a\n").unwrap();
        StdFs.append(&p, b"b\n").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"a\nb\n");
    }

    #[test]
    fn read_max_stops_one_byte_past_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        std::fs::write(&p, vec![b'a'; 100]).unwrap();
        assert_eq!(StdFs.read_max(&p, 10).unwrap().len(), 11);
        assert_eq!(StdFs.read_max(&p, 100).unwrap().len(), 100);
        assert_eq!(StdFs.read_max(&p, u64::MAX).unwrap().len(), 100);
    }

    #[test]
    fn list_and_stat_say_what_is_a_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("d")).unwrap();
        let kinds: Vec<_> = StdFs
            .list(dir.path())
            .unwrap()
            .into_iter()
            .map(|e| (e.name, e.is_dir, e.is_file))
            .collect();
        assert_eq!(
            kinds,
            [("d".into(), true, false), ("f".into(), false, true)]
        );
        assert!(StdFs.stat(&dir.path().join("f")).unwrap().unwrap().is_file);
        assert!(!StdFs.stat(dir.path()).unwrap().unwrap().is_file);
    }

    #[test]
    fn stat_missing_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(StdFs.stat(&dir.path().join("nope")).unwrap(), None);
        assert!(StdFs.stat(dir.path()).unwrap().unwrap().is_dir);
    }

    #[test]
    fn list_survives_tmp_files_renamed_away_mid_scan() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("scene.md");
        std::fs::write(&target, b"v").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let (s2, t2) = (stop.clone(), target.clone());
        let writer = std::thread::spawn(move || {
            let tmp = tmp_path(&t2);
            while !s2.load(Ordering::Relaxed) {
                std::fs::write(&tmp, b"v").unwrap();
                let _ = std::fs::rename(&tmp, &t2);
            }
        });
        for _ in 0..5000 {
            let names: Vec<String> = StdFs
                .list(dir.path())
                .unwrap()
                .into_iter()
                .map(|e| e.name)
                .collect();
            assert!(names.contains(&"scene.md".to_string()), "{names:?}");
        }
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
    }

    struct RecordingSink {
        calls: Vec<String>,
        fail_data_on: Option<usize>,
        data_calls: usize,
    }

    impl RecordingSink {
        fn new() -> Self {
            Self {
                calls: Vec::new(),
                fail_data_on: None,
                data_calls: 0,
            }
        }
    }

    impl SyncSink for RecordingSink {
        fn sink_write(&mut self, data: &[u8]) -> io::Result<()> {
            self.calls.push(format!("W{}", data.len()));
            Ok(())
        }
        fn sink_sync_data(&mut self) -> io::Result<()> {
            self.data_calls += 1;
            self.calls.push("D".to_owned());
            if self.fail_data_on == Some(self.data_calls) {
                return Err(io::Error::other("injected step sync failure"));
            }
            Ok(())
        }
        fn sink_sync_all(&mut self) -> io::Result<()> {
            self.calls.push("A".to_owned());
            Ok(())
        }
    }

    const STEP: usize = 8 * 1024 * 1024;

    #[test]
    fn a_large_write_syncs_in_8mib_steps() {
        let mut sink = RecordingSink::new();
        write_in_steps(&mut sink, &vec![7u8; 2 * STEP + 1], Some(STEP)).unwrap();
        assert_eq!(
            sink.calls,
            [
                format!("W{STEP}"),
                "D".to_owned(),
                format!("W{STEP}"),
                "D".to_owned(),
                "W1".to_owned(),
                "D".to_owned(),
                "A".to_owned(),
            ]
        );
    }

    #[test]
    fn a_write_of_one_step_or_less_syncs_once() {
        for len in [1, STEP] {
            let mut sink = RecordingSink::new();
            write_in_steps(&mut sink, &vec![7u8; len], Some(STEP)).unwrap();
            assert_eq!(sink.calls, [format!("W{len}"), "A".to_owned()], "len {len}");
        }
        let mut sink = RecordingSink::new();
        write_in_steps(&mut sink, &vec![7u8; 2 * STEP + 1], None).unwrap();
        assert_eq!(sink.calls, [format!("W{}", 2 * STEP + 1), "A".to_owned()]);
    }

    #[test]
    fn a_failed_step_sync_ends_the_write() {
        let mut sink = RecordingSink::new();
        sink.fail_data_on = Some(1);
        let err = write_in_steps(&mut sink, &vec![7u8; 2 * STEP + 1], Some(STEP)).unwrap_err();
        assert_eq!(err.to_string(), "injected step sync failure");
        assert_eq!(sink.calls, [format!("W{STEP}"), "D".to_owned()]);
    }

    #[test]
    fn sync_steps_only_on_linux_and_android() {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert_eq!(SYNC_STEP, Some(8 * 1024 * 1024));
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        assert_eq!(SYNC_STEP, None);
    }

    #[test]
    fn write_synced_round_trips_across_step_edges() {
        let dir = tempfile::tempdir().unwrap();
        for len in [STEP - 1, STEP, STEP + 1, 3 * STEP + 5] {
            let data: Vec<u8> = (0..len as u64)
                .map(|i| (i.wrapping_mul(31) >> 8) as u8)
                .collect();
            let p = dir.path().join(format!("edge-{len}"));
            StdFs.write_synced(&p, &data).unwrap();
            assert_eq!(std::fs::read(&p).unwrap(), data, "len {len}");
        }
    }
}

#[cfg(all(test, feature = "sync"))]
mod no_replace_tests {
    use std::sync::atomic::AtomicU64;

    use super::fault::FaultFs;
    use super::*;

    #[test]
    fn rename_new_refuses_an_existing_target() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        std::fs::write(&from, b"source").unwrap();
        std::fs::write(&to, b"target").unwrap();
        assert!(matches!(StdFs.rename_new(&from, &to), Err(Error::AlreadyExists(p)) if p == to));
        assert_eq!(std::fs::read(from).unwrap(), b"source");
        assert_eq!(std::fs::read(to).unwrap(), b"target");
    }

    #[test]
    fn rename_new_moves_onto_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        std::fs::write(&from, b"source").unwrap();
        StdFs.rename_new(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(std::fs::read(to).unwrap(), b"source");
    }

    struct RecordingInstall {
        rename: io::Result<()>,
        link: io::Result<()>,
        recheck: Result<()>,
        calls: Vec<&'static str>,
    }

    impl NoReplace for RecordingInstall {
        fn try_rename(&mut self) -> io::Result<()> {
            self.calls.push("rename");
            std::mem::replace(&mut self.rename, Ok(()))
        }

        fn try_link(&mut self) -> io::Result<()> {
            self.calls.push("link");
            std::mem::replace(&mut self.link, Ok(()))
        }

        fn recheck_and_rename(&mut self) -> Result<()> {
            self.calls.push("degraded");
            self.calls.push("recheck");
            std::mem::replace(&mut self.recheck, Ok(()))
        }
    }

    #[test]
    fn no_replace_chain_falls_back_only_on_unsupported() {
        use io::ErrorKind::{AlreadyExists, NotFound, PermissionDenied, Unsupported};

        let unsupported = || Err(Unsupported.into());
        let from = Path::new("from");
        let to = Path::new("to");

        let mut link = RecordingInstall {
            rename: unsupported(),
            link: Ok(()),
            recheck: Ok(()),
            calls: vec![],
        };
        no_replace(&mut link, from, to, true).unwrap();
        assert_eq!(link.calls, ["rename", "link"]);

        let mut degraded = RecordingInstall {
            rename: unsupported(),
            link: Err(link_new_error(PermissionDenied.into())),
            recheck: Ok(()),
            calls: vec![],
        };
        no_replace(&mut degraded, from, to, true).unwrap();
        assert_eq!(degraded.calls, ["rename", "link", "degraded", "recheck"]);

        for (rename, link, recheck, calls) in [
            (Err(AlreadyExists.into()), Ok(()), Ok(()), &["rename"][..]),
            (
                unsupported(),
                Err(AlreadyExists.into()),
                Ok(()),
                &["rename", "link"],
            ),
            (
                unsupported(),
                unsupported(),
                Err(Error::AlreadyExists(to.into())),
                &["rename", "link", "degraded", "recheck"],
            ),
        ] {
            let mut install = RecordingInstall {
                rename,
                link,
                recheck,
                calls: vec![],
            };
            assert!(
                matches!(no_replace(&mut install, from, to, true), Err(Error::AlreadyExists(p)) if p == to)
            );
            assert_eq!(install.calls, calls);
        }

        let mut failure = RecordingInstall {
            rename: Err(NotFound.into()),
            link: Ok(()),
            recheck: Ok(()),
            calls: vec![],
        };
        assert!(matches!(no_replace(&mut failure, from, to, true),
            Err(Error::Io { path, source }) if path == from && source.kind() == NotFound));
        assert_eq!(failure.calls, ["rename"]);

        let mut live = RecordingInstall {
            rename: unsupported(),
            link: Ok(()),
            recheck: Ok(()),
            calls: vec![],
        };
        no_replace(&mut live, from, to, false).unwrap();
        assert_eq!(live.calls, ["rename", "degraded", "recheck"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_unsupported_rename_errors_fall_back_to_link() {
        for errno in [libc::EINVAL, libc::ENOSYS, libc::EOPNOTSUPP] {
            let mut install = RecordingInstall {
                rename: Err(linux_rename_new_error(io::Error::from_raw_os_error(errno))),
                link: Ok(()),
                recheck: Ok(()),
                calls: vec![],
            };
            no_replace(&mut install, Path::new("from"), Path::new("to"), true).unwrap();
            assert_eq!(install.calls, ["rename", "link"], "errno {errno}");
        }
    }

    #[cfg(target_os = "android")]
    #[test]
    fn android_no_replace_install_uses_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("temp");
        let to = dir.path().join("target");
        std::fs::write(&from, b"source").unwrap();
        assert_eq!(
            StdFs.rename_new_once(&from, &to).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        StdFs.install_new(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(std::fs::read(to).unwrap(), b"source");
    }

    #[test]
    fn install_new_retries_a_busy_rename() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("to");
        let fs = FaultFs::failing_renames(3);
        let tmp = dir.path().join("temp");
        std::fs::write(&tmp, b"source").unwrap();
        fs.install_new(&tmp, &to).unwrap();
        assert_eq!(fs.renames(), 4);
        assert!(!tmp.exists());
        assert_eq!(std::fs::read(to).unwrap(), b"source");
    }

    #[test]
    fn install_new_cleans_up_after_exhausting_busy_renames() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("to");
        let fs = FaultFs::failing_renames(6);
        assert!(
            matches!(fs.write_sync_payload_new_atomic(&to, b"source"), Err(Error::Busy(p)) if p == to)
        );
        assert_eq!(fs.renames(), 5);
        assert!(dir.path().read_dir().unwrap().next().is_none());
    }

    #[test]
    fn a_no_replace_temp_name_is_never_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("a".repeat(240));
        let live = dir.path().join("live");
        std::fs::write(&live, b"earlier install").unwrap();
        let nonce = AtomicU64::new(0);
        let first = nonce_tmp_path(&to, 0);
        std::fs::hard_link(&live, &first).unwrap();
        let next = unused_tmp_path(&StdFs, &to, &nonce).unwrap();
        assert_eq!(next, nonce_tmp_path(&to, 1));
        StdFs.write_sync_payload(&next, b"new write").unwrap();
        StdFs.install_new(&next, &to).unwrap();
        assert_eq!(std::fs::read(first).unwrap(), b"earlier install");
        assert_eq!(std::fs::read(live).unwrap(), b"earlier install");
        assert_eq!(std::fs::read(to).unwrap(), b"new write");
    }

    #[test]
    fn rename_guarded_asks_before_every_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        std::fs::write(&from, b"source").unwrap();
        let fs = FaultFs::failing_renames(1);
        let mut guards = 0;
        let ran = fs
            .rename_guarded(&from, &to, &mut || {
                guards += 1;
                guards == 1
            })
            .unwrap();
        assert!(!ran);
        assert_eq!(guards, 2);
        assert_eq!(fs.renames(), 1);
        assert!(from.exists());
        assert!(!to.exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_sync_payload_guarded_atomic_refuses_a_linked_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        let target = dir.path().join("scene.md");
        std::fs::write(&outside, b"untouched").unwrap();
        std::fs::write(&target, b"original").unwrap();
        let tmp = tmp_path(&target);
        std::os::unix::fs::symlink(&outside, &tmp).unwrap();
        let err = StdFs
            .write_sync_payload_guarded_atomic(&target, b"incoming", &mut || true)
            .unwrap_err();
        assert!(matches!(err, Error::Io { .. }));
        assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        assert!(StdFs.is_link(&tmp).unwrap());
    }
}
