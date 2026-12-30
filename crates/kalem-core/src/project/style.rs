use super::{Inner, Project};
use crate::store::hash;
use crate::style::{
    MAX_STYLE_BYTES, STYLE_FILE, StyleFile, StyleReadResult, StyleStatus, normalize_words,
    parse_style_yaml, serialize_style_yaml,
};
use crate::{Error, Result};

impl Project {
    pub fn style_read(&self) -> Result<StyleReadResult> {
        self.lock().style_read()
    }

    pub fn style_write(
        &mut self,
        expected_instance: &str,
        expected_rev: Option<&str>,
        words: Vec<String>,
    ) -> Result<StyleReadResult> {
        self.lock()
            .style_write(expected_instance, expected_rev, words)
    }
}

impl Inner {
    pub(super) fn style_read(&self) -> Result<StyleReadResult> {
        let raw = match self.disk.read_regular_max_opt(STYLE_FILE, MAX_STYLE_BYTES) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(StyleReadResult::empty()),
            Err(Error::BackupTooLarge) => {
                return Ok(StyleReadResult::invalid(
                    None,
                    format!("{STYLE_FILE} exceeds maximum size ({MAX_STYLE_BYTES} bytes)"),
                ));
            }
            Err(e) => {
                return Ok(StyleReadResult::invalid(None, self.disk.shown_err(&e)));
            }
        };
        let rev = Some(hash(&raw));
        match parse_style_yaml(&raw) {
            Ok(file) => Ok(StyleReadResult {
                status: StyleStatus::Ok,
                words: file.words,
                rev,
                error: None,
            }),
            Err(message) => {
                let shown = if self.disk.kalem_sync {
                    "style.yaml could not be read".into()
                } else {
                    message
                };
                Ok(StyleReadResult::invalid(rev, shown))
            }
        }
    }

    pub(super) fn style_write(
        &mut self,
        expected_instance: &str,
        expected_rev: Option<&str>,
        words: Vec<String>,
    ) -> Result<StyleReadResult> {
        if self.open.instance != expected_instance {
            return Err(Error::NoProject);
        }
        let cleaned = normalize_words(&words).map_err(Error::Invalid)?;
        let current_raw = self
            .disk
            .read_regular_max_opt(STYLE_FILE, MAX_STYLE_BYTES)?;
        let current_rev = current_raw.as_deref().map(hash);
        if current_rev.as_deref() != expected_rev {
            return Err(Error::Conflict(STYLE_FILE.into()));
        }
        let existing = match current_raw.as_deref() {
            None => StyleFile::default(),
            Some(bytes) => {
                parse_style_yaml(bytes).map_err(|m| self.disk.format_err(STYLE_FILE, m))?
            }
        };
        if cleaned.is_empty() && existing.extra.is_empty() && current_raw.is_none() {
            return Ok(StyleReadResult::empty());
        }
        let next = StyleFile {
            words: cleaned,
            extra: existing.extra,
        };
        let bytes = serialize_style_yaml(&next).map_err(Error::Invalid)?;
        if current_raw.as_deref() != Some(bytes.as_slice()) {
            match expected_rev {
                None => match self.disk.write_new(STYLE_FILE, &bytes) {
                    Ok(()) => {}
                    Err(Error::AlreadyExists(_)) => return Err(Error::Conflict(STYLE_FILE.into())),
                    Err(e) => return Err(e),
                },
                Some(exp) => {
                    let abs = self.disk.checked_abs(STYLE_FILE)?;
                    let fs = self.disk.fs.clone();
                    let moved = fs.write_guarded_atomic(&abs, &bytes, &mut || {
                        fs.read_regular_max(&abs, MAX_STYLE_BYTES)
                            .ok()
                            .filter(|b| (b.len() as u64) <= MAX_STYLE_BYTES)
                            .is_some_and(|b| hash(&b) == exp)
                    })?;
                    if !moved {
                        return Err(Error::Conflict(STYLE_FILE.into()));
                    }
                    self.disk.record_write(STYLE_FILE, abs, &bytes);
                }
            }
        }
        Ok(StyleReadResult {
            status: StyleStatus::Ok,
            words: next.words,
            rev: Some(hash(&bytes)),
            error: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use tempfile::tempdir;

    #[test]
    fn style_round_trip_instance_rev_and_extra_preservation() {
        let dir = tempdir().unwrap();
        let mut p = Project::create(dir.path(), "Test Book").unwrap();
        let inst = p.snapshot().unwrap().open.unwrap().instance;

        let initial = p.style_read().unwrap();
        assert_eq!(initial, StyleReadResult::empty());
        assert!(!dir.path().join(STYLE_FILE).exists());

        let noop = p.style_write(&inst, None, vec![]).unwrap();
        assert_eq!(noop, StyleReadResult::empty());
        assert!(!dir.path().join(STYLE_FILE).exists());

        assert!(matches!(
            p.style_write("wrong-instance", None, vec!["just".into()]),
            Err(Error::NoProject)
        ));

        let saved = p
            .style_write(&inst, None, vec!["just".into(), "really".into()])
            .unwrap();
        assert_eq!(saved.status, StyleStatus::Ok);
        assert_eq!(saved.words, vec!["just", "really"]);
        assert!(saved.rev.is_some());

        assert!(matches!(
            p.style_write(&inst, None, vec!["other".into()]),
            Err(Error::Conflict(_))
        ));

        std::fs::write(
            dir.path().join(STYLE_FILE),
            "words:\n  - just\nfuture_key:\n  enabled: true\n",
        )
        .unwrap();
        let read_with_extra = p.style_read().unwrap();
        assert_eq!(read_with_extra.status, StyleStatus::Ok);
        let updated = p
            .style_write(
                &inst,
                read_with_extra.rev.as_deref(),
                vec!["just".into(), "suddenly".into()],
            )
            .unwrap();
        assert_eq!(updated.words, vec!["just", "suddenly"]);
        let raw = std::fs::read_to_string(dir.path().join(STYLE_FILE)).unwrap();
        assert!(raw.contains("future_key"));
    }

    #[test]
    fn malformed_and_oversized_style_files_never_overwrite() {
        let dir = tempdir().unwrap();
        let mut p = Project::create(dir.path(), "Test Book").unwrap();
        let inst = p.snapshot().unwrap().open.unwrap().instance;
        let path = dir.path().join(STYLE_FILE);

        let broken = b"words: [unclosed\n";
        std::fs::write(&path, broken).unwrap();
        let read = p.style_read().unwrap();
        assert_eq!(read.status, StyleStatus::Invalid);
        assert!(read.error.is_some());
        assert!(matches!(
            p.style_write(&inst, read.rev.as_deref(), vec!["just".into()]),
            Err(Error::Format { .. })
        ));
        assert_eq!(std::fs::read(&path).unwrap(), broken);

        std::fs::write(&path, vec![b'a'; (MAX_STYLE_BYTES as usize) + 10]).unwrap();
        let big = p.style_read().unwrap();
        assert_eq!(big.status, StyleStatus::Invalid);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_style_file_is_rejected() {
        use std::os::unix::fs::symlink;
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let target = outside.path().join("secret.yaml");
        std::fs::write(&target, "words:\n  - secret\n").unwrap();

        let mut p = Project::create(dir.path(), "Test Book").unwrap();
        let inst = p.snapshot().unwrap().open.unwrap().instance;
        symlink(&target, dir.path().join(STYLE_FILE)).unwrap();

        let read = p.style_read().unwrap();
        assert_eq!(read.status, StyleStatus::Invalid);
        assert!(read.words.is_empty());
        assert!(p.style_write(&inst, None, vec!["just".into()]).is_err());
    }

    #[test]
    fn style_backup_round_trip_and_malformed_export_recovery() {
        use crate::project::backup::{export_project_zip_with_skipped, import_project_zip};
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        let dir = tempdir().unwrap();
        let mut p = Project::create(dir.path(), "Backup Book").unwrap();
        let inst = p.snapshot().unwrap().open.unwrap().instance;
        p.style_write(&inst, None, vec!["just".into(), "tiba-tiba".into()])
            .unwrap();

        let staging = tempdir().unwrap();
        let zip_path = staging.path().join("book.zip");
        let skipped = export_project_zip_with_skipped(dir.path(), &zip_path).unwrap();
        assert!(skipped.is_empty());

        let restore_parent = tempdir().unwrap();
        let restored = import_project_zip(&zip_path, restore_parent.path(), staging.path(), |_| {
            Ok(false)
        })
        .unwrap();
        let p2 = Project::open(&restored).unwrap();
        let read2 = p2.style_read().unwrap();
        assert_eq!(read2.status, StyleStatus::Ok);
        assert_eq!(read2.words, vec!["just", "tiba-tiba"]);

        std::fs::write(dir.path().join(STYLE_FILE), b"words: [unclosed\n").unwrap();
        let zip_bad = staging.path().join("book-recovery.zip");
        let skipped_bad = export_project_zip_with_skipped(dir.path(), &zip_bad).unwrap();
        assert!(skipped_bad.iter().any(|s| s == STYLE_FILE));

        #[cfg(unix)]
        {
            let outside = tempdir().unwrap();
            let secret = outside.path().join("secret.yaml");
            std::fs::write(&secret, "words:\n  - leak\n").unwrap();
            std::fs::remove_file(dir.path().join(STYLE_FILE)).unwrap();
            std::os::unix::fs::symlink(&secret, dir.path().join(STYLE_FILE)).unwrap();
            let zip_link = staging.path().join("book-link.zip");
            let skipped_link = export_project_zip_with_skipped(dir.path(), &zip_link).unwrap();
            assert!(skipped_link.iter().any(|s| s == STYLE_FILE));
        }

        let hostile_zip = staging.path().join("hostile-style.zip");
        {
            let src = std::fs::File::open(&zip_bad).unwrap();
            let mut reader = zip::ZipArchive::new(src).unwrap();
            let dst = std::fs::File::create(&hostile_zip).unwrap();
            let mut writer = zip::ZipWriter::new(dst);
            for i in 0..reader.len() {
                let entry = reader.by_index(i).unwrap();
                writer.raw_copy_file(entry).unwrap();
            }
            writer
                .start_file(STYLE_FILE, SimpleFileOptions::default())
                .unwrap();
            writer
                .write_all(b"a: &a [x, x]\nwords: [*a, *a]\n")
                .unwrap();
            writer.finish().unwrap();
        }
        let restore_bad = tempdir().unwrap();
        assert!(
            import_project_zip(&hostile_zip, restore_bad.path(), staging.path(), |_| {
                Ok(false)
            })
            .is_err()
        );

        let oversized_zip = staging.path().join("oversized-style.zip");
        {
            let src = std::fs::File::open(&zip_bad).unwrap();
            let mut reader = zip::ZipArchive::new(src).unwrap();
            let dst = std::fs::File::create(&oversized_zip).unwrap();
            let mut writer = zip::ZipWriter::new(dst);
            for i in 0..reader.len() {
                let entry = reader.by_index(i).unwrap();
                writer.raw_copy_file(entry).unwrap();
            }
            writer
                .start_file(STYLE_FILE, SimpleFileOptions::default())
                .unwrap();
            let big = format!("words:\n  - {}\n", "a".repeat(70_000));
            writer.write_all(big.as_bytes()).unwrap();
            writer.finish().unwrap();
        }
        assert!(crate::project::backup::validate_backup_zip(&oversized_zip).is_err());
        let restore_over = tempdir().unwrap();
        assert!(
            import_project_zip(&oversized_zip, restore_over.path(), staging.path(), |_| {
                Ok(false)
            })
            .is_err()
        );

        let oversized_live = format!("words:\n  - {}\n", "b".repeat(70_000));
        let _ = std::fs::remove_file(dir.path().join(STYLE_FILE));
        std::fs::write(dir.path().join(STYLE_FILE), oversized_live).unwrap();
        let zip_over = staging.path().join("book-over.zip");
        let skipped_over = export_project_zip_with_skipped(dir.path(), &zip_over).unwrap();
        assert!(skipped_over.iter().any(|s| s == STYLE_FILE));
    }

    #[cfg(unix)]
    #[test]
    fn fifo_style_file_never_blocks_read_or_history_restore() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let dir = tempdir().unwrap();
        let repos = tempdir().unwrap();
        let mut p = Project::create(dir.path(), "Fifo Book").unwrap();
        p.set_history(crate::project::HistoryConfig::new(
            repos.path().to_path_buf(),
        ));
        let inst = p.snapshot().unwrap().open.unwrap().instance;
        p.style_write(&inst, None, vec!["suddenly".into()]).unwrap();
        let snap = p.history_snapshot(Some("with-style")).unwrap();

        let style_path = dir.path().join(STYLE_FILE);
        std::fs::remove_file(&style_path).unwrap();
        let c_path = CString::new(style_path.as_os_str().as_bytes()).unwrap();
        // SAFETY: c_path is a valid NUL-terminated path and mode 0o600 creates a FIFO for testing.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);

        let read = p.style_read().unwrap();
        assert_eq!(read.status, StyleStatus::Invalid);
        assert!(p.history_restore(None, &snap.id).is_err());
    }

    #[test]
    fn conflict_resolution_for_style_emits_style_event() {
        use crate::model::Resolution;
        use crate::watch::CoreEvent;
        use std::sync::{Arc, Mutex};

        let dir = tempdir().unwrap();
        let mut p = Project::create(dir.path(), "Conflict Style").unwrap();
        let inst = p.snapshot().unwrap().open.unwrap().instance;
        p.style_write(&inst, None, vec!["mine".into()]).unwrap();

        let conflicts_dir = dir.path().join(".kalem").join("conflicts");
        std::fs::create_dir_all(&conflicts_dir).unwrap();
        let copy_name = "style.dropbox.1767088800.theirs.yaml";
        std::fs::write(conflicts_dir.join(copy_name), "words:\n  - theirs\n").unwrap();
        std::fs::write(
            conflicts_dir.join(format!("{copy_name}.json")),
            r#"{"path":"style.yaml","source":"dropbox","found_at":"2026-12-30T10:00:00+00:00"}"#,
        )
        .unwrap();

        let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        p.set_sink(Arc::new(move |ev| {
            sink_events.lock().unwrap().push(ev);
        }));

        let list = p.conflicts_list().unwrap();
        let style_conflict = list
            .iter()
            .find(|c| c.path == STYLE_FILE)
            .expect("style.yaml conflict detected");
        let resolved = p
            .conflict_resolve(&style_conflict.id, &Resolution::Theirs)
            .unwrap();
        assert_eq!(resolved.wrote_target, Some(true));
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, CoreEvent::Style))
        );
        let after = p.style_read().unwrap();
        assert_eq!(after.words, vec!["theirs".to_string()]);
    }

    #[test]
    fn style_watch_event_and_history_restore_emit_style_event() {
        use crate::watch::CoreEvent;
        use std::sync::{Arc, Mutex};

        let dir = tempdir().unwrap();
        let repos = tempdir().unwrap();
        let mut p = Project::create(dir.path(), "Events Book").unwrap();
        p.set_history(crate::project::HistoryConfig::new(
            repos.path().to_path_buf(),
        ));
        let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        p.set_sink(Arc::new(move |ev| {
            sink_events.lock().unwrap().push(ev);
        }));

        let v_before = p.history_snapshot(Some("before-style")).unwrap();

        let style_path = dir.path().join(STYLE_FILE);
        std::fs::write(&style_path, "words:\n  - suddenly\n").unwrap();
        let watched = p.handle_fs_events(std::slice::from_ref(&style_path));
        assert!(watched.iter().any(|e| matches!(e, CoreEvent::Style)));
        let synced = p.external_changed(std::slice::from_ref(&style_path));
        assert!(synced.iter().any(|e| matches!(e, CoreEvent::Style)));

        p.history_snapshot(Some("with-style")).unwrap();
        events.lock().unwrap().clear();
        p.history_restore(None, &v_before.id).unwrap();
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, CoreEvent::Style))
        );
        assert_eq!(p.style_read().unwrap(), StyleReadResult::empty());
    }
}
