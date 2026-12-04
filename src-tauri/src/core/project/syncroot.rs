use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::core::fs::ProjectFs;
use crate::core::sync_model::SyncRootTool;

const MARKERS: &[(&str, SyncRootTool)] = &[
    (".dropbox", SyncRootTool::Dropbox),
    (".dropbox.cache", SyncRootTool::Dropbox),
    (".stfolder", SyncRootTool::Syncthing),
    (".tmp.drivedownload", SyncRootTool::GoogleDrive),
    (".tmp.driveupload", SyncRootTool::GoogleDrive),
    (".shortcut-targets-by-id", SyncRootTool::GoogleDrive),
    (".owncloudsync.log", SyncRootTool::Nextcloud),
    (".csync_journal.db", SyncRootTool::Nextcloud),
];

const STREAM_DIRS: &[&str] = &["my drive", "shared drives", "other computers"];
const HOME_DIRS: &[&str] = &[
    "my drive",
    "google drive",
    "iclouddrive",
    "icloud drive",
    "box",
];
pub const ONEDRIVE_VARS: &[&str] = &["OneDrive", "OneDriveConsumer", "OneDriveCommercial"];

const CLOUD_DIRS: &[&str] = &["Mobile Documents", "CloudStorage"];

pub type EnvFn = dyn Fn(&str) -> Option<String> + Send + Sync;

static REGISTRY_ROOTS: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());

pub fn set_registry_roots(roots: Vec<PathBuf>) {
    *REGISTRY_ROOTS.write().unwrap_or_else(|p| p.into_inner()) = roots;
}

pub fn registry_roots() -> Vec<PathBuf> {
    REGISTRY_ROOTS
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

pub fn detect(
    fs: &dyn ProjectFs,
    project: &Path,
    env: &EnvFn,
    onedrive: &[PathBuf],
    windows: bool,
) -> Option<PathBuf> {
    detect_root(fs, project, env, onedrive, windows).map(|(root, _)| root)
}

#[cfg(any(feature = "sync", test))]
pub fn detect_tool(
    fs: &dyn ProjectFs,
    project: &Path,
    env: &EnvFn,
    onedrive: &[PathBuf],
    windows: bool,
) -> Option<SyncRootTool> {
    let resolved = std::fs::canonicalize(project).ok();
    let ordinary = resolved.as_deref().filter(|_| windows).and_then(|path| {
        let path = path.to_str()?;
        if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
            return Some(PathBuf::from(format!(r"\\{unc}")));
        }
        let drive = path.strip_prefix(r"\\?\")?;
        (drive.as_bytes().get(1) == Some(&b':')).then(|| PathBuf::from(drive))
    });
    let paths = resolved
        .as_deref()
        .filter(|path| *path != project)
        .into_iter()
        .chain(ordinary.as_deref())
        .chain(std::iter::once(project));
    paths
        .clone()
        .find_map(|path| detect_root(fs, path, env, onedrive, windows).map(|(_, tool)| tool))
        .or_else(|| {
            paths.filter_map(Path::parent).find_map(|path| {
                path.components().rev().find_map(|part| {
                    match part.as_os_str().to_str()?.to_ascii_lowercase().as_str() {
                        "dropbox" => Some(SyncRootTool::Dropbox),
                        "syncthing" => Some(SyncRootTool::Syncthing),
                        "onedrive" => Some(SyncRootTool::Onedrive),
                        "google drive" => Some(SyncRootTool::GoogleDrive),
                        "icloud drive" | "iclouddrive" => Some(SyncRootTool::Icloud),
                        "nextcloud" | "owncloud" => Some(SyncRootTool::Nextcloud),
                        _ => None,
                    }
                })
            })
        })
}

fn detect_root(
    fs: &dyn ProjectFs,
    project: &Path,
    env: &EnvFn,
    onedrive: &[PathBuf],
    windows: bool,
) -> Option<(PathBuf, SyncRootTool)> {
    for dir in project.ancestors() {
        for &(marker, tool) in MARKERS {
            if fs.stat(&dir.join(marker)).is_ok_and(|e| e.is_some()) {
                return Some((dir.to_path_buf(), tool));
            }
        }
    }
    let home = env("HOME").map(PathBuf::from);
    let resolved = std::fs::canonicalize(project).ok();
    if let Some(root) = cloud_folder_root(project, home.as_deref()).or_else(|| {
        resolved
            .as_deref()
            .and_then(|p| cloud_folder_root(p, home.as_deref()))
    }) {
        let provider = root.file_name()?.to_string_lossy().to_ascii_lowercase();
        let tool = if root.parent()?.ends_with("Mobile Documents") || provider.starts_with("icloud")
        {
            SyncRootTool::Icloud
        } else if provider.starts_with("googledrive") {
            SyncRootTool::GoogleDrive
        } else if provider.starts_with("onedrive") {
            SyncRootTool::Onedrive
        } else if provider.starts_with("dropbox") {
            SyncRootTool::Dropbox
        } else if provider.starts_with("nextcloud") || provider.starts_with("owncloud") {
            SyncRootTool::Nextcloud
        } else {
            SyncRootTool::Other
        };
        return Some((root, tool));
    }
    if let Some(root) = onedrive_root_in(project, env, onedrive, windows) {
        return Some((root, SyncRootTool::Onedrive));
    }
    if !windows {
        return None;
    }
    let root = windows_cloud_root(project, env("USERPROFILE").as_deref())?;
    let text = root.to_string_lossy().to_ascii_lowercase();
    let tool = match text.rsplit('\\').next()? {
        "icloud drive" | "iclouddrive" => SyncRootTool::Icloud,
        "box" => SyncRootTool::Other,
        _ => SyncRootTool::GoogleDrive,
    };
    Some((root, tool))
}

pub fn windows_cloud_root(project: &Path, home: Option<&str>) -> Option<PathBuf> {
    let text = project.to_string_lossy();
    let parts: Vec<&str> = text.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    let lower: Vec<String> = parts.iter().map(|p| p.to_lowercase()).collect();
    let root = |n: usize| Some(PathBuf::from(parts[..n].join("\\")));
    let is_drive =
        |p: &str| p.len() == 2 && p.ends_with(':') && p.as_bytes()[0].is_ascii_alphabetic();
    if lower.len() >= 2 && is_drive(&lower[0]) && STREAM_DIRS.contains(&lower[1].as_str()) {
        return root(2);
    }
    let home: Vec<String> = home?
        .split(['\\', '/'])
        .filter(|p| !p.is_empty())
        .map(str::to_lowercase)
        .collect();
    if home.len() < 2 || lower.len() <= home.len() || lower[..home.len()] != home[..] {
        return None;
    }
    HOME_DIRS
        .contains(&lower[home.len()].as_str())
        .then(|| root(home.len() + 1))
        .flatten()
}

pub fn cloud_folder_root(project: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let library = home?.join("Library");
    CLOUD_DIRS.iter().find_map(|dir| {
        let base = library.join(dir);
        let first = project.strip_prefix(&base).ok()?.components().next()?;
        Some(base.join(first))
    })
}

pub fn onedrive_root(project: &Path, env: &EnvFn, windows: bool) -> Option<PathBuf> {
    onedrive_root_in(project, env, &registry_roots(), windows)
}

pub fn onedrive_root_in(
    project: &Path,
    env: &EnvFn,
    extra: &[PathBuf],
    windows: bool,
) -> Option<PathBuf> {
    let norm = |p: &Path| -> PathBuf {
        let s = p.to_string_lossy();
        let s = if windows {
            s.replace('\\', "/").to_lowercase()
        } else {
            s.into_owned()
        };
        PathBuf::from(s.trim_end_matches('/'))
    };
    let project_n = norm(project);
    ONEDRIVE_VARS
        .iter()
        .filter_map(|v| env(v))
        .chain(extra.iter().map(|p| p.to_string_lossy().into_owned()))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .find(|s| {
            let root = norm(Path::new(s));
            root.components().count() > 1 && project_n.starts_with(root)
        })
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::core::fs::StdFs;

    #[test]
    fn root_check_names_the_tool() {
        let home = |key: &str| match key {
            "HOME" => Some("/Users/writer".to_owned()),
            "USERPROFILE" => Some(r"C:\Users\writer".to_owned()),
            _ => None,
        };
        let registry = [PathBuf::from(r"D:\Renamed cloud")];
        for (root, windows, expected) in [
            (
                r"d:\renamed CLOUD\Books",
                true,
                Some(SyncRootTool::Onedrive),
            ),
            (
                r"G:\Shared drives\Books",
                true,
                Some(SyncRootTool::GoogleDrive),
            ),
            (
                r"C:\Users\writer\iCloudDrive\Books",
                true,
                Some(SyncRootTool::Icloud),
            ),
            (
                r"C:\Users\writer\Box\Books",
                true,
                Some(SyncRootTool::Other),
            ),
            (
                "/Users/writer/Library/Mobile Documents/com~apple~CloudDocs/Books",
                false,
                Some(SyncRootTool::Icloud),
            ),
            (
                "/Users/writer/Library/CloudStorage/Dropbox/Books",
                false,
                Some(SyncRootTool::Dropbox),
            ),
            (
                "/Users/writer/Library/CloudStorage/Unknown/Books",
                false,
                Some(SyncRootTool::Other),
            ),
            (
                "/Users/writer/ownCloud/Books",
                false,
                Some(SyncRootTool::Nextcloud),
            ),
            ("/Users/writer/ownCloudNotes/Books", false, None),
        ] {
            assert_eq!(
                detect_tool(&StdFs, Path::new(root), &home, &registry, windows),
                expected,
                "{root}"
            );
        }
    }

    #[test]
    fn root_check_excludes_the_book_name_and_partial_ancestor_names() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["Dropbox", "Dropbox-notes/Book"] {
            let project = tmp.path().join(name);
            std::fs::create_dir_all(&project).unwrap();
            assert_eq!(detect_tool(&StdFs, &project, &no_env, &[], false), None);
        }
        let project = tmp.path().join("Dropbox/Book");
        std::fs::create_dir_all(&project).unwrap();
        assert_eq!(
            detect_tool(&StdFs, &project, &no_env, &[], false),
            Some(SyncRootTool::Dropbox)
        );
    }

    #[cfg(unix)]
    #[test]
    fn root_check_follows_a_link_into_a_synced_ancestor() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("Sync/Book");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir(tmp.path().join("Sync/.stfolder")).unwrap();
        let link = tmp.path().join("Outside");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            detect_tool(&StdFs, &link, &no_env, &[], false),
            Some(SyncRootTool::Syncthing)
        );
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn macos_cloud_folders_by_location() {
        let home = Path::new("/Users/sumi");
        let icloud = home.join("Library/Mobile Documents/com~apple~CloudDocs");
        assert_eq!(
            cloud_folder_root(&icloud.join("Novels/Kapal"), Some(home)),
            Some(icloud.clone())
        );
        let drive = home.join("Library/CloudStorage/GoogleDrive-sumi@example.com");
        assert_eq!(
            cloud_folder_root(&drive.join("My Drive/Kapal"), Some(home)),
            Some(drive)
        );
        assert_eq!(
            cloud_folder_root(&home.join("Novels/Kapal"), Some(home)),
            None
        );
        assert_eq!(
            cloud_folder_root(&home.join("Library/Mobile Documents"), Some(home)),
            None
        );
        assert_eq!(cloud_folder_root(&icloud.join("Novels"), None), None);
    }

    #[test]
    fn a_folder_that_is_icloud_underneath_counts_once_resolved() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let real = home.join("Library/Mobile Documents/com~apple~CloudDocs/Documents");
        std::fs::create_dir_all(real.join("Kapal")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, home.join("Documents")).unwrap();
        #[cfg(unix)]
        {
            let h = home.to_string_lossy().into_owned();
            let env = move |k: &str| (k == "HOME").then(|| h.clone());
            let root = detect(&StdFs, &home.join("Documents/Kapal"), &env, &[], false).unwrap();
            assert_eq!(
                std::fs::canonicalize(root).unwrap(),
                std::fs::canonicalize(home.join("Library/Mobile Documents/com~apple~CloudDocs"))
                    .unwrap()
            );
        }
    }

    #[test]
    fn markers_in_any_ancestor() {
        for &(marker, tool) in MARKERS {
            let tmp = tempfile::tempdir().unwrap();
            let project = tmp.path().join("Sync/Novels/Hoshizora");
            std::fs::create_dir_all(&project).unwrap();
            assert_eq!(detect(&StdFs, &project, &no_env, &[], false), None);
            let root = tmp.path().join("Sync");
            if marker.ends_with("cache") || marker == ".stfolder" {
                std::fs::create_dir(root.join(marker)).unwrap();
            } else {
                std::fs::write(root.join(marker), b"").unwrap();
            }
            assert_eq!(
                detect(&StdFs, &project, &no_env, &[], false),
                Some(root),
                "{marker}"
            );
            assert_eq!(
                detect_tool(&StdFs, &project, &no_env, &[], false),
                Some(tool)
            );
        }
    }

    #[test]
    fn windows_cloud_folders_by_location() {
        let home = Some(r"C:\Users\Sumi");
        let found = |p: &str| windows_cloud_root(Path::new(p), home);
        assert_eq!(
            found(r"G:\My Drive\Novels\Kapal"),
            Some(PathBuf::from(r"G:\My Drive"))
        );
        assert_eq!(
            found(r"h:\shared drives\Team\Kapal"),
            Some(PathBuf::from(r"h:\shared drives"))
        );
        assert_eq!(
            found("G:/Other computers/Laptop/Kapal"),
            Some(PathBuf::from(r"G:\Other computers"))
        );
        assert_eq!(
            found(r"C:\Users\Sumi\My Drive\Kapal"),
            Some(PathBuf::from(r"C:\Users\Sumi\My Drive"))
        );
        assert_eq!(
            found(r"c:\users\sumi\Google Drive\Kapal"),
            Some(PathBuf::from(r"c:\users\sumi\Google Drive"))
        );
        assert!(found(r"C:\Users\Sumi\iCloudDrive\Kapal").is_some());
        assert!(found(r"C:\Users\Sumi\Box\Kapal").is_some());
        assert_eq!(found(r"D:\Novels\My Drive\Kapal"), None);
        assert_eq!(found(r"C:\Users\Sumi\Documents\Box\Kapal"), None);
        assert_eq!(found(r"C:\Users\Sumi\My Drives\Kapal"), None);
        assert_eq!(found(r"C:\Users\Sumi\Documents\Kapal"), None);
        assert_eq!(found(r"C:\Users\Sumi"), None);
        assert_eq!(
            windows_cloud_root(Path::new(r"C:\Box\Kapal"), Some(r"C:\")),
            None
        );
        assert!(windows_cloud_root(Path::new(r"G:\My Drive\Kapal"), None).is_some());
        let env = |k: &str| (k == "USERPROFILE").then(|| r"C:\Users\Sumi".to_string());
        let mirrored = Path::new(r"C:\Users\Sumi\My Drive\Kapal");
        assert!(detect(&StdFs, mirrored, &env, &[], true).is_some());
        assert!(detect(&StdFs, mirrored, &env, &[], false).is_none());
        assert!(detect(&StdFs, Path::new(r"G:\My Drive\Kapal"), &no_env, &[], true).is_some());
    }

    #[test]
    fn onedrive_from_the_environment() {
        let env: HashMap<&str, &str> = [("OneDriveCommercial", r"C:\Users\Kai\OneDrive - Acme")]
            .into_iter()
            .collect();
        let env = move |k: &str| env.get(k).map(|s| s.to_string());
        let inside = Path::new(r"c:\users\kai\onedrive - acme\Documents\Novel");
        let outside = Path::new(r"C:\Users\Kai\OneDrive - Acme2\Novel");
        assert!(detect(&StdFs, inside, &env, &[], true).is_some());
        assert!(detect(&StdFs, outside, &env, &[], true).is_none());
        assert!(detect(&StdFs, inside, &env, &[], false).is_none());
    }

    #[test]
    fn onedrive_from_the_registry() {
        let stale = |k: &str| (k == "OneDrive").then(|| r"C:\Users\Kai\OneDrive".to_string());
        let project = Path::new(r"D:\OneDrive\Documents\KalemData\860");
        let roots = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        let found = |p: &Path, extra: &[PathBuf]| onedrive_root_in(p, &stale, extra, true);

        assert_eq!(found(project, &[]), None);
        assert_eq!(
            found(project, &roots(&[r"D:\OneDrive"])),
            Some(PathBuf::from(r"D:\OneDrive"))
        );
        let both = roots(&[r"D:\OneDrive", r"E:\OneDrive - Acme"]);
        assert!(found(Path::new(r"E:\OneDrive - Acme\Novel"), &both).is_some());
        assert!(found(project, &both).is_some());
        assert_eq!(found(project, &roots(&["", "   "])), None);
        assert_eq!(found(Path::new(r"C:\Novel"), &roots(&["", r"C:\"])), None);
        assert_eq!(
            found(Path::new(r"D:\OneDriveX\Novel"), &roots(&[r"D:\OneDrive"])),
            None
        );
        assert_eq!(
            found(Path::new(r"D:\OneDrive2"), &roots(&[r"D:\OneDrive"])),
            None
        );
        assert!(
            found(
                Path::new(r"d:\onedrive\Documents"),
                &roots(&[r"D:\ONEDRIVE\"])
            )
            .is_some()
        );
        assert!(found(Path::new(r"D:\OneDrive\"), &roots(&[r"d:\OneDrive"])).is_some());
        assert_eq!(
            onedrive_root_in(
                Path::new("/home/kai/onedrive/Novel"),
                &no_env,
                &roots(&["/home/kai/OneDrive"]),
                false
            ),
            None
        );
        assert!(detect(&StdFs, project, &stale, &roots(&[r"D:\OneDrive"]), true).is_some());
    }
}
