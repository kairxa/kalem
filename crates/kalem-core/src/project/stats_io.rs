use super::Inner;
use super::format::PROJECT_FILE;
use crate::model::{SessionMode, SessionStatus};
use crate::stats::{self, Delta, Row, STATS_DIR};
use crate::{Result, log};

impl Inner {
    pub(super) fn flush_past_rows(&mut self) {
        let now = (self.clock)();
        let rows = self.session.take_past(now);
        if let Err(rows) = self.append_rows(rows) {
            self.session.requeue(rows);
        }
    }

    pub(super) fn record_write(&mut self, id: &str, delta: Delta) {
        let now = (self.clock)();
        let rows = self.session.record(id, delta, now);
        if let Err(rows) = self.append_rows(rows) {
            self.session.requeue(rows);
        }
    }

    pub(super) fn flush_stats(&mut self) {
        self.flush_stats_with(false);
    }

    pub(super) fn flush_stats_live(&mut self) {
        self.flush_stats_with(true);
    }

    fn flush_stats_with(&mut self, requeue_on_error: bool) {
        let mut rows = self.session.drain();
        let delays = self.disk.fs.retry_delays().to_vec();
        for delay in std::iter::once(None).chain(delays.into_iter().map(Some)) {
            if let Some(d) = delay {
                std::thread::sleep(d);
            }
            match self.append_rows(rows) {
                Ok(()) => return,
                Err(failed) => rows = failed,
            }
        }
        if requeue_on_error {
            self.session.requeue(rows);
        } else {
            log(&format!("{} stats rows lost on close", rows.len()));
        }
    }

    fn append_rows(&mut self, rows: Vec<Row>) -> std::result::Result<(), Vec<Row>> {
        if rows.is_empty() {
            return Ok(());
        }
        let Some(device) = self.device.clone() else {
            return Ok(());
        };
        if !matches!(self.disk.stat(PROJECT_FILE), Ok(Some(_))) {
            log(&format!(
                "{} stats rows not written: the project folder is gone",
                rows.len()
            ));
            return Ok(());
        }
        let path = stats::csv_path(&device);
        let result = (|| -> Result<()> {
            if self
                .disk
                .stat(&path)?
                .is_some_and(|e| e.size >= stats::CSV_ROTATE)
            {
                self.rotate_csv(&device, &path)?;
            }
            let mut text = String::new();
            let existing = self.disk.read_opt(&path)?;
            match &existing {
                None => {
                    self.disk.mkdir(STATS_DIR)?;
                    text.push_str(stats::CSV_HEADER);
                }
                Some(b) if b.iter().all(u8::is_ascii_whitespace) => {
                    text.push_str(stats::CSV_HEADER)
                }
                Some(b) if !b.ends_with(b"\n") => text.push('\n'),
                Some(_) => {}
            }
            text.extend(rows.iter().map(Row::to_csv));
            let mut whole = existing.unwrap_or_default();
            whole.extend_from_slice(text.as_bytes());
            self.disk.install_appended(&path, &whole)
        })();
        match result {
            Ok(()) => {
                self.session.flushed(&rows);
                Ok(())
            }
            Err(e) => {
                log(&format!(
                    "stats rows not written to {} (kept for later): {}",
                    self.disk.shown(&path),
                    self.disk.shown_err(&e)
                ));
                Err(rows)
            }
        }
    }

    pub(super) fn rotate_csv(&mut self, device: &str, path: &str) -> Result<()> {
        let stamp = (self.clock)().format("%Y%m%d-%H%M").to_string();
        let to = (1..)
            .map(|n| match n {
                1 => stats::rotated_path(device, &stamp),
                n => stats::rotated_path(device, &format!("{stamp}-{n}")),
            })
            .find(|p| !matches!(self.disk.stat(p), Ok(Some(_))))
            .expect("an unbounded range always finds a free name");
        self.disk.rename(path, &to)
    }

    pub(super) fn session_status(&mut self, mode: SessionMode) -> Result<SessionStatus> {
        let now = (self.clock)();
        let (since, session) = match mode {
            SessionMode::AppOpened => (self.session.opened_at, self.session.since_open()),
            SessionMode::Midnight => {
                let midnight = stats::local_midnight(now);
                let flushed = match self.session.today(midnight) {
                    Some(sum) => sum,
                    None => {
                        let sum = self.csv_day(midnight)?;
                        self.session.set_today(midnight, sum);
                        sum
                    }
                };
                (midnight, flushed.plus(self.session.pending_since(midnight)))
            }
        };
        Ok(SessionStatus {
            project: self.store.manuscript_counts(),
            session: session.clamped(),
            mode,
            since: stats::iso(since),
        })
    }

    fn csv_day(&self, midnight: chrono::DateTime<chrono::FixedOffset>) -> Result<Delta> {
        let Some(device) = &self.device else {
            return Ok(Delta::default());
        };
        let mut files = vec![stats::csv_path(device)];
        let day = midnight.format("%Y%m%d").to_string();
        if self.disk.stat(STATS_DIR)?.is_some() {
            for e in self.disk.list(STATS_DIR)? {
                if stats::csv_device(&e.name) == Some(device.as_str())
                    && stats::rotated_day(&e.name).is_some_and(|d| d >= day.as_str())
                {
                    files.push(format!("{STATS_DIR}/{}", e.name));
                }
            }
        }
        let mut sum = Delta::default();
        for f in files {
            if let Some(b) = self.disk.read_opt(&f)? {
                sum = sum.plus(stats::sum_day(&String::from_utf8_lossy(&b), midnight));
            }
        }
        Ok(sum)
    }
}
