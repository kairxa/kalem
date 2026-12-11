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
    pub no_replace_unsupported: std::sync::atomic::AtomicBool,
    pub fail_writes: AtomicUsize,
    pub fail_mid_write_full: AtomicUsize,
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
        if !take(&self.ok_writes) {
            if take(&self.fail_mid_write_full) {
                return write_fresh_tmp(path, false, |file| {
                    let partial = (data.len() / 2).max(1).min(data.len());
                    if partial > 0 {
                        file.write_all(&data[..partial])?;
                    }
                    Err(io::Error::from(io::ErrorKind::StorageFull))
                });
            }
            if take(&self.fail_writes) {
                return Err(io::Error::other("injected write failure"));
            }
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
    fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.before_rename(to)?;
        if self.no_replace_unsupported.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        StdFs.rename_new_once(from, to)
    }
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
    fn rename_new_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        StdFs.rename_new_once(from, to)
    }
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
