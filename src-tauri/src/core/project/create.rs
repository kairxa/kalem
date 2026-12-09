#[cfg(feature = "sync")]
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

#[cfg(feature = "sync")]
use kalem_sync_engine::local::Opaque;

use super::format::{
    self, FOLDER_FILE, FolderFile, Front, GITATTRIBUTES, GITIGNORE, KALEM_DIR, MANUSCRIPT,
    PROJECT_FILE, ProjectFile, TRASH,
};
use super::{Disk, Project, anchor_new_root, ids, storyboard, syncroot};
use crate::core::fs::{ProjectFs, StdFs};
use crate::core::model::ProjectTemplate;
use crate::core::{Error, Result};

impl Project {
    pub fn create(root: &Path, title: &str) -> Result<Project> {
        Self::create_with_options(Arc::new(StdFs), root, title, None, None)
    }

    pub fn create_options(
        root: &Path,
        title: &str,
        template: Option<ProjectTemplate>,
        lang: Option<&str>,
    ) -> Result<Project> {
        Self::create_with_options(Arc::new(StdFs), root, title, template, lang)
    }

    pub fn create_with(fs: Arc<dyn ProjectFs>, root: &Path, title: &str) -> Result<Project> {
        Self::create_with_options(fs, root, title, None, None)
    }

    pub fn create_with_options(
        fs: Arc<dyn ProjectFs>,
        root: &Path,
        title: &str,
        template: Option<ProjectTemplate>,
        lang: Option<&str>,
    ) -> Result<Project> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Invalid("the title is empty".into()));
        }
        let mut disk = Disk::new(fs, root);
        match disk.stat("")? {
            Some(e) if !e.is_dir || !disk.list("")?.is_empty() => {
                return Err(Error::AlreadyExists(root.to_path_buf()));
            }
            Some(_) => {}
            None => {
                disk.mkdir("")?;
                anchor_new_root(&disk.fs, root);
            }
        }
        let mut config = ProjectFile::new(ids::new_id(|_| false), title);
        let resolved_lang = match lang.map(str::trim).filter(|s| !s.is_empty()) {
            Some("id") => "id",
            _ => "en",
        };
        if lang.is_some() {
            config.lang = resolved_lang.into();
        }
        let mut manuscript_order = Vec::new();
        let starter_chapter = (template == Some(ProjectTemplate::Comic)).then(|| {
            let (ch_id, path, bytes) = storyboard::seed_comic_project(&mut config, resolved_lang);
            manuscript_order.push(ch_id);
            (path, bytes)
        });
        let ms_id = ids::new_id(|s| s == config.id || manuscript_order.iter().any(|x| x == s));
        let manuscript = FolderFile {
            front: Front {
                id: Some(ms_id),
                title: Some("Manuscript".into()),
                ..Default::default()
            },
            order: manuscript_order,
        };
        disk.write(PROJECT_FILE, format::to_yaml(&config).as_bytes())?;
        disk.mkdir(MANUSCRIPT)?;
        disk.write(
            &format!("{MANUSCRIPT}/{FOLDER_FILE}"),
            &manuscript.to_bytes(),
        )?;
        if let Some((path, bytes)) = starter_chapter {
            disk.write(&path, &bytes)?;
        }
        disk.mkdir(TRASH)?;
        disk.write(".gitignore", GITIGNORE.as_bytes())?;
        disk.write(".gitattributes", GITATTRIBUTES.as_bytes())?;
        disk.mkdir(KALEM_DIR)?;
        disk.onedrive =
            syncroot::onedrive_root(root, &|k| std::env::var(k).ok(), cfg!(windows)).is_some();
        Self::open_disk(
            disk,
            #[cfg(feature = "sync")]
            Opaque::new(),
            #[cfg(feature = "sync")]
            BTreeMap::new(),
        )
    }
}
