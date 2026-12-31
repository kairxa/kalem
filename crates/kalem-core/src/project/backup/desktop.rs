use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use super::validate::{is_allowed_project_path, is_excluded_temp_or_conflict, is_os_junk};
use super::zip_check::MAX_BACKUP_ZIP_BYTES;
use super::{StagingGuard, import_project_zip_reserved, random_hex16};
use crate::lifecycle::{ProjectLifecycle, RootReservation};
use crate::project::format::PROJECT_FILE;
use crate::project::naming;
use crate::safe_io::{OpenRegularOutcome, VerifiedExternalDest, open_regular_no_follow};
use crate::{Error, Result};

pub fn store_only_ext(rel: &str) -> bool {
    let ext = crate::research::ext_of(rel.rsplit('/').next().unwrap_or(rel));
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "avif"
            | "heic"
            | "heif"
            | "pdf"
            | "zip"
            | "docx"
            | "xlsx"
            | "pptx"
            | "odt"
            | "ods"
            | "odp"
            | "epub"
            | "kra"
            | "mp3"
            | "m4a"
            | "ogg"
            | "oga"
            | "opus"
            | "aac"
            | "mp4"
            | "m4v"
            | "mov"
            | "webm"
            | "mkv"
    )
}

pub fn safe_restore_slug(title: &str) -> String {
    let raw = naming::safe_part(title);
    if raw.is_empty()
        || raw == "x" && !title.trim().eq_ignore_ascii_case("x")
        || !naming::plain_segment(&raw, true)
    {
        "restored-book".to_owned()
    } else {
        raw
    }
}

pub fn is_ignored_root_entry(name: &str) -> bool {
    matches!(name, ".git" | ".gitignore" | ".gitattributes")
        || is_os_junk(name)
        || is_excluded_temp_or_conflict(name)
}

pub fn is_allowed_root_name(name: &str) -> bool {
    is_allowed_project_path(name, true) || is_allowed_project_path(name, false)
}

fn is_hex16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_owned_staging_entry(name: &OsStr, is_dir: bool) -> bool {
    let Some(s) = name.to_str() else {
        return false;
    };
    if is_dir {
        s.strip_prefix("job-").is_some_and(is_hex16)
    } else {
        s.strip_prefix("export-")
            .or_else(|| s.strip_prefix("import-"))
            .and_then(|rest| rest.strip_suffix(".zip"))
            .is_some_and(is_hex16)
    }
}

pub fn create_verified_dir(path: &Path) -> Result<StagingGuard> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    #[cfg(unix)]
    {
        let id = crate::safe_io::dir_identity(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(StagingGuard::dir_verified(path.to_path_buf(), id))
    }
    #[cfg(not(unix))]
    Ok(StagingGuard::dir(path.to_path_buf()))
}

fn strip_verbatim(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

pub fn normalize_for_compare(path: &Path) -> PathBuf {
    let raw = strip_verbatim(path);
    let mut existing = raw.as_path();
    let mut tail: Vec<Component<'_>> = Vec::new();
    while fs::symlink_metadata(existing).is_err() {
        let Some(parent) = existing.parent() else {
            break;
        };
        if let Some(last) = existing.components().next_back() {
            tail.push(last);
        } else {
            break;
        }
        existing = parent;
    }
    let mut base = fs::canonicalize(existing)
        .map(|p| strip_verbatim(&p))
        .unwrap_or_else(|_| existing.to_path_buf());
    for comp in tail.into_iter().rev() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                base.pop();
            }
            other => base.push(other.as_os_str()),
        }
    }
    #[cfg(windows)]
    {
        base = PathBuf::from(base.to_string_lossy().to_lowercase());
    }
    base
}

pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    let na = normalize_for_compare(a);
    let nb = normalize_for_compare(b);
    na.starts_with(&nb) || nb.starts_with(&na)
}

fn has_project_ancestor(path: &Path) -> Result<bool> {
    let mut cur = Some(path);
    while let Some(dir) = cur {
        let marker = dir.join(PROJECT_FILE);
        match fs::symlink_metadata(&marker) {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(Error::Io {
                    path: marker,
                    source,
                });
            }
        }
        cur = dir.parent();
    }
    Ok(false)
}

pub fn verify_export_containment(
    project_root: &Path,
    canon_dest: &Path,
    app_staging_root: Option<&Path>,
) -> Result<()> {
    let norm_root = normalize_for_compare(project_root);
    let norm_dest = normalize_for_compare(canon_dest);
    if norm_dest.starts_with(&norm_root) {
        return Err(Error::Invalid(
            "choose a folder outside this book so the backup isn't saved inside itself".into(),
        ));
    }
    if let Some(staging) = app_staging_root
        && paths_overlap(canon_dest, staging)
    {
        return Err(Error::Invalid(
            "choose a folder outside Kalem's temporary staging directory".into(),
        ));
    }
    Ok(())
}

pub fn verify_export_dest(
    project_root: &Path,
    dest: &Path,
    app_staging_root: Option<&Path>,
) -> Result<VerifiedExternalDest> {
    let verified = VerifiedExternalDest::prepare(dest).map_err(|source| match source.kind() {
        io::ErrorKind::InvalidInput => Error::Invalid(source.to_string()),
        _ => Error::Io {
            path: dest.to_path_buf(),
            source,
        },
    })?;
    verify_export_containment(project_root, &verified.path(), app_staging_root)?;
    Ok(verified)
}

pub fn verify_restore_parent(
    dest_parent: &Path,
    app_staging_root: Option<&Path>,
) -> Result<PathBuf> {
    let canon = fs::canonicalize(dest_parent).map_err(|source| Error::Io {
        path: dest_parent.to_path_buf(),
        source,
    })?;
    let meta = fs::metadata(&canon).map_err(|source| Error::Io {
        path: canon.clone(),
        source,
    })?;
    if !meta.is_dir() {
        return Err(Error::Invalid("restore target must be a folder".into()));
    }
    if let Some(staging) = app_staging_root
        && normalize_for_compare(&canon).starts_with(normalize_for_compare(staging))
    {
        return Err(Error::Invalid(
            "choose a folder outside Kalem's temporary staging directory".into(),
        ));
    }
    if has_project_ancestor(&canon)? {
        return Err(Error::Invalid(
            "choose a folder outside existing Kalem books".into(),
        ));
    }
    Ok(canon)
}

pub fn verify_restore_final_root(
    candidate: &Path,
    open_project_root: Option<&Path>,
    app_staging_root: Option<&Path>,
) -> Result<()> {
    if let Some(open_root) = open_project_root
        && paths_overlap(candidate, open_root)
    {
        return Err(Error::Invalid(
            "cannot restore into or above the currently open book".into(),
        ));
    }
    if let Some(staging) = app_staging_root
        && paths_overlap(candidate, staging)
    {
        return Err(Error::Invalid(
            "cannot restore into Kalem's temporary staging directory".into(),
        ));
    }
    if let Some(parent) = candidate.parent()
        && has_project_ancestor(parent)?
    {
        return Err(Error::Invalid(
            "cannot restore inside an existing Kalem book".into(),
        ));
    }
    Ok(())
}

pub fn copy_zip_bounded(src_zip: &Path, staged_zip: &Path) -> Result<()> {
    let opened =
        open_regular_no_follow(src_zip, MAX_BACKUP_ZIP_BYTES).map_err(|source| Error::Io {
            path: src_zip.to_path_buf(),
            source,
        })?;
    let mut reader = match opened {
        OpenRegularOutcome::File { file, .. } => file,
        OpenRegularOutcome::TooBig => return Err(Error::BackupTooLarge),
        OpenRegularOutcome::NotRegular | OpenRegularOutcome::NotDownloaded => {
            return Err(Error::Invalid(
                "backup source must be a local regular .zip file".into(),
            ));
        }
    };
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut out = opts.open(staged_zip).map_err(|source| Error::Io {
        path: staged_zip.to_path_buf(),
        source,
    })?;
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|source| {
            if source.kind() == io::ErrorKind::InvalidData {
                Error::BackupTooLarge
            } else {
                Error::Io {
                    path: src_zip.to_path_buf(),
                    source,
                }
            }
        })?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > MAX_BACKUP_ZIP_BYTES {
            return Err(Error::BackupTooLarge);
        }
        out.write_all(&buf[..n]).map_err(|source| Error::Io {
            path: staged_zip.to_path_buf(),
            source,
        })?;
    }
    out.sync_all().map_err(|source| Error::Io {
        path: staged_zip.to_path_buf(),
        source,
    })?;
    Ok(())
}

fn create_private_staging_dir(parent: &Path) -> Result<StagingGuard> {
    for _ in 0..16 {
        let cand = parent.join(format!(".kalem-restore-{}", random_hex16()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&cand) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    let id = crate::safe_io::dir_identity(&cand).map_err(|source| Error::Io {
                        path: cand.clone(),
                        source,
                    })?;
                    return Ok(StagingGuard::dir_verified(cand, id));
                }
                #[cfg(not(unix))]
                return Ok(StagingGuard::dir(cand));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(Error::Io { path: cand, source });
            }
        }
    }
    Err(Error::AlreadyExists(parent.to_path_buf()))
}

pub fn import_project_zip_desktop<F>(
    src_zip: &Path,
    dest_parent: &Path,
    open_project_root: Option<&Path>,
    app_staging_root: Option<&Path>,
    lifecycle: Option<&Arc<ProjectLifecycle>>,
    mut is_sync_bound: F,
) -> Result<(PathBuf, Option<RootReservation>)>
where
    F: FnMut(&Path) -> Result<bool>,
{
    let canon_parent = verify_restore_parent(dest_parent, app_staging_root)?;
    let staging = create_private_staging_dir(&canon_parent)?;
    let staged_zip = staging.path().join("source.zip");
    copy_zip_bounded(src_zip, &staged_zip)?;

    let res = import_project_zip_reserved(
        &staged_zip,
        staging.path(),
        &canon_parent,
        lifecycle,
        |cand| {
            if let Some(open_root) = open_project_root
                && paths_overlap(cand, open_root)
            {
                return Ok(true);
            }
            verify_restore_final_root(cand, open_project_root, app_staging_root)?;
            is_sync_bound(cand)
        },
    )?;
    #[cfg(unix)]
    let _ = crate::safe_io::sync_dir_path(&canon_parent);
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use crate::project::backup::{export_project_zip_with_skipped, sweep_stale_staging};

    #[test]
    fn safe_restore_slug_rejects_windows_reserved_device_names_and_non_ascii_fallback() {
        assert_eq!(safe_restore_slug("CON"), "restored-book");
        assert_eq!(safe_restore_slug("prn"), "restored-book");
        assert_eq!(safe_restore_slug("NUL"), "restored-book");
        assert_eq!(safe_restore_slug("LPT1"), "restored-book");
        assert_eq!(safe_restore_slug("星と海"), "restored-book");
        assert_eq!(safe_restore_slug("My Novel"), "MyNovel");
    }

    #[test]
    fn verify_export_dest_refuses_inside_project_staging_and_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("Book");
        let staging = tmp.path().join(".kalem-backup-staging");
        fs::create_dir(&staging).unwrap();
        Project::create(&proj, "Book").unwrap().close().unwrap();

        assert!(verify_export_dest(&proj, &proj.join("backup.zip"), Some(&staging)).is_err());
        assert!(verify_export_dest(&proj, &proj.join("manuscript/b.zip"), Some(&staging)).is_err());
        assert!(verify_export_dest(&proj, &staging.join("b.zip"), Some(&staging)).is_err());
        assert!(verify_export_dest(&proj, &tmp.path().join("backup.zip"), Some(&staging)).is_ok());

        #[cfg(unix)]
        {
            let real = tmp.path().join("real.zip");
            fs::write(&real, b"old").unwrap();
            let link = tmp.path().join("link.zip");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(verify_export_dest(&proj, &link, Some(&staging)).is_err());
        }
    }

    #[test]
    fn desktop_restore_allows_sibling_refuses_inside_project_and_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let open_dir = tmp.path().join("MyBook");
        let staging = tmp.path().join(".kalem-backup-staging");
        fs::create_dir(&staging).unwrap();
        Project::create(&open_dir, "MyBook")
            .unwrap()
            .close()
            .unwrap();
        let zip_path = tmp.path().join("mybook.zip");
        let skipped = export_project_zip_with_skipped(&open_dir, &zip_path).unwrap();
        assert!(skipped.is_empty());

        assert!(
            import_project_zip_desktop(
                &zip_path,
                &open_dir,
                Some(&open_dir),
                Some(&staging),
                None,
                |_| Ok(false)
            )
            .is_err()
        );
        assert!(
            import_project_zip_desktop(
                &zip_path,
                &staging,
                Some(&open_dir),
                Some(&staging),
                None,
                |_| Ok(false)
            )
            .is_err()
        );

        let (restored, _) = import_project_zip_desktop(
            &zip_path,
            tmp.path(),
            Some(&open_dir),
            Some(&staging),
            None,
            |_| Ok(false),
        )
        .unwrap();
        assert_ne!(
            normalize_for_compare(&restored),
            normalize_for_compare(&open_dir)
        );
        assert_eq!(restored.file_name().unwrap(), "MyBook-2");
        assert!(restored.join(PROJECT_FILE).is_file());
    }

    #[test]
    fn sweep_stale_staging_ignores_unrecognized_and_non_hex_entries_even_when_stale() {
        use std::time::{Duration, SystemTime};
        let tmp = tempfile::tempdir().unwrap();
        let staging = tmp.path().join(".kalem-backup-staging");
        fs::create_dir(&staging).unwrap();
        let stale_time = SystemTime::now() - Duration::from_secs(7200);

        let user_book = staging.join("UserBook");
        fs::create_dir(&user_book).unwrap();
        fs::write(user_book.join("keep.txt"), b"safe").unwrap();
        fs::File::open(&user_book)
            .unwrap()
            .set_modified(stale_time)
            .unwrap();

        let job_novel = staging.join("job-novel");
        fs::create_dir(&job_novel).unwrap();
        fs::write(job_novel.join("ch1.md"), b"draft").unwrap();
        fs::File::open(&job_novel)
            .unwrap()
            .set_modified(stale_time)
            .unwrap();

        let owned_stale = staging.join("export-0123456789abcdef.zip");
        let f = fs::File::create(&owned_stale).unwrap();
        f.set_modified(stale_time).unwrap();
        drop(f);

        let fake_zip_dir = staging.join("export-fedcba9876543210.zip");
        fs::create_dir(&fake_zip_dir).unwrap();
        fs::File::open(&fake_zip_dir)
            .unwrap()
            .set_modified(stale_time)
            .unwrap();

        assert!(!is_owned_staging_entry(OsStr::new("UserBook"), true));
        assert!(!is_owned_staging_entry(OsStr::new("job-novel"), true));
        assert!(!is_owned_staging_entry(
            OsStr::new("export-fedcba9876543210.zip"),
            true
        ));
        assert!(is_owned_staging_entry(
            OsStr::new("job-0123456789abcdef"),
            true
        ));
        assert!(is_owned_staging_entry(
            OsStr::new("export-0123456789abcdef.zip"),
            false
        ));

        sweep_stale_staging(&staging);
        assert_eq!(fs::read(user_book.join("keep.txt")).unwrap(), b"safe");
        assert_eq!(fs::read(job_novel.join("ch1.md")).unwrap(), b"draft");
        assert!(fake_zip_dir.is_dir());
        assert!(!owned_stale.exists());
    }

    #[cfg(unix)]
    #[test]
    fn verified_staging_guard_does_not_delete_swapped_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let guard = create_private_staging_dir(tmp.path()).unwrap();
        let guard_path = guard.path().to_path_buf();
        let moved = tmp.path().join("moved-staging");
        fs::rename(&guard_path, &moved).unwrap();
        fs::create_dir(&guard_path).unwrap();
        fs::write(guard_path.join("precious.txt"), b"keep").unwrap();

        drop(guard);

        assert_eq!(fs::read(guard_path.join("precious.txt")).unwrap(), b"keep");
        let _ = fs::remove_dir_all(&moved);
    }

    #[test]
    fn export_reports_skipped_non_kalem_root_entries_and_omits_system_dotfiles() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("Book");
        Project::create(&proj, "Book").unwrap().close().unwrap();
        fs::write(proj.join("notes.txt"), b"personal").unwrap();
        fs::create_dir(proj.join("extras")).unwrap();
        fs::write(proj.join("extras/a.txt"), b"x").unwrap();
        fs::write(proj.join(".DS_Store"), b"junk").unwrap();
        #[cfg(unix)]
        {
            let outside = tmp.path().join("outside.txt");
            fs::write(&outside, b"secret").unwrap();
            std::os::unix::fs::symlink(&outside, proj.join("unrelated-link")).unwrap();
        }
        let zip_path = tmp.path().join("book.zip");
        let skipped = export_project_zip_with_skipped(&proj, &zip_path).unwrap();
        assert!(skipped.contains(&"notes.txt".to_owned()));
        assert!(skipped.contains(&"extras".to_owned()));
        assert!(!skipped.contains(&".gitignore".to_owned()));
        assert!(!skipped.contains(&".gitattributes".to_owned()));
        assert!(!skipped.contains(&".DS_Store".to_owned()));
        #[cfg(unix)]
        assert!(skipped.contains(&"unrelated-link".to_owned()));
    }
}
