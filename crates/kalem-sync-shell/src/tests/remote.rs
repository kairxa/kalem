use super::*;

pub(super) struct NoFsyncFs {
    inner: StdFs,
    mutations: AtomicU64,
}

impl NoFsyncFs {
    pub(super) fn new() -> Self {
        Self {
            inner: StdFs,
            mutations: AtomicU64::new(0),
        }
    }

    fn counted(&self) {
        self.mutations.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn take(&self) -> u64 {
        self.mutations.swap(0, Ordering::Relaxed)
    }
}

impl ProjectFs for NoFsyncFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.inner.read(path)
    }

    fn write_synced(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        std::fs::write(path, data).inspect(|()| self.counted())
    }

    fn rename_once(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner
            .rename_once(from, to)
            .inspect(|()| self.counted())
    }

    fn sync_dir(&self, _dir: &Path) -> io::Result<()> {
        Ok(())
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        let missing = self.inner.stat(path)?.is_none();
        self.inner.create_dir_all(path).inspect(|()| {
            if missing {
                self.counted();
            }
        })
    }

    fn append(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(data))
            .inspect(|()| self.counted())
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.inner.list(dir)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.inner.remove_file(path).inspect(|()| self.counted())
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.inner.remove_dir(path).inspect(|()| self.counted())
    }

    fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
        self.inner.stat(path)
    }

    fn is_link(&self, path: &Path) -> io::Result<bool> {
        self.inner.is_link(path)
    }

    fn remove_link(&self, path: &Path) -> io::Result<()> {
        self.counted();
        self.inner.remove_link(path)
    }

    fn watch(&self, root: &Path, on_change: WatchFn) -> io::Result<WatchGuard> {
        self.inner.watch(root, on_change)
    }
}

pub(super) struct PutRecord {
    pub(super) op: usize,
    pub(super) at: u64,
    pub(super) dev: usize,
    pub(super) key: String,
    pub(super) bytes: Vec<u8>,
    pub(super) stored: bool,
}

pub(super) struct RemoteLog {
    pub(super) op: usize,
    pub(super) now: u64,
    pub(super) puts: Vec<PutRecord>,
    pub(super) reqs: Vec<RequestSeen>,
    pub(super) object_ops: u64,
}

pub(super) struct LogRemote {
    pub(super) inner: DirRemote,
    pub(super) dev: usize,
    pub(super) log: RemoteLogHandle,
}

impl RemoteExec for LogRemote {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        let (lane, key) = match op {
            RemoteOp::HistoryAppend { .. } => (Lane::Writes, None),
            RemoteOp::Put { key, .. } | RemoteOp::HistoryBlobCreate { key, .. } => {
                (Lane::Writes, Some(key.as_str().to_owned()))
            }
            RemoteOp::Get { key } => (Lane::Reads, Some(key.as_str().to_owned())),
            RemoteOp::UploadCreate { key, .. } => (Lane::Writes, Some(key.as_str().to_owned())),
            RemoteOp::GetRange { key, .. } => (Lane::Reads, Some(key.as_str().to_owned())),
            RemoteOp::List { .. } | RemoteOp::Changes { .. } => (Lane::Reads, None),
            RemoteOp::UploadPart { .. }
            | RemoteOp::UploadComplete { .. }
            | RemoteOp::UploadAbort { .. } => (Lane::Writes, None),
        };
        let put = match op {
            RemoteOp::Put { key, body, .. } => {
                Some((key.as_str().to_owned(), body.bytes().to_vec()))
            }
            _ => None,
        };
        let out = self.inner.exec(op);
        let mut log = self.log.borrow_mut();
        let (at_op, at) = (log.op, log.now);
        log.reqs.push(RequestSeen {
            op: at_op,
            at,
            dev: self.dev,
            lane,
            key,
            listing: matches!(op, RemoteOp::List { .. } | RemoteOp::Changes { .. }),
            lost: matches!(out, Err(Fault::Lost)),
        });
        if put.is_some() || matches!(op, RemoteOp::Get { .. }) {
            log.object_ops += 1;
        }
        if let Some((key, bytes)) = put {
            log.puts.push(PutRecord {
                op: at_op,
                at,
                dev: self.dev,
                key,
                bytes,
                stored: matches!(out, Ok(Reply::Stored { .. })),
            });
        }
        out
    }
}
