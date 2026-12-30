pub mod docx;
pub mod markdown;
pub mod report;
pub mod rtf;
pub mod scrivener;
pub mod scrivener_extra;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::assets::{self, ASSETS_DIR, Prepared};
use crate::cuttings::{
    CUTTINGS_DIR, CuttingKind, MAX_CUTTING_FILE_BYTES, MAX_CUTTINGS_SOFT, MAX_CUTTINGS_SOFT_BYTES,
    serialize_cutting_file,
};
use crate::fs::{ProjectFs, canonical, io_err};
use crate::model::{
    Collection, CollectionKind, FieldDef, ImportIssue, ImportIssueKind, ImportKind, ImportReport,
    ImportStage, NodeKind, Targets,
};
use crate::project::collections::COLLECTIONS_FILE;
use crate::project::format::{
    FOLDER_FILE, FieldsMap, FolderFile, Front, MANUSCRIPT, PROJECT_FILE, RESERVED_FIELDS, TRASH,
    TagEntry, TargetsFile, field_entry, project_from_yaml, to_yaml,
};
use crate::project::naming::{self, stem_for_title, unique_name};
use crate::project::{Disk, Project, ids};
use crate::{Error, Result, log};

pub const RESEARCH_DIR: &str = "research";

pub const REFUSALS: &[(&str, &str)] = &[
    (
        "not_absolute",
        "the source and the new project's folder must be absolute paths",
    ),
    (
        "nested",
        "the new project can't go inside the source, or the source inside it",
    ),
    ("not_scrivener", "not a Scrivener project (a .scriv folder)"),
    ("not_folder", "not a folder"),
    ("not_docx", "not a Word document (a .docx file)"),
    (
        "legacy_or_encrypted_doc",
        "Open it in Word and save it as .docx without a password.",
    ),
    ("scrivener_2", scrivener::SCRIVENER_2),
    (
        "no_scrivx",
        "not a Scrivener 3 project: no single .scrivx file in this folder",
    ),
];

pub fn refused(code: &str) -> Error {
    let (_, m) = REFUSALS
        .iter()
        .find(|(c, _)| *c == code)
        .expect("a known refusal code");
    Error::Invalid((*m).to_string())
}

pub const MAX_EXT: usize = 10;

pub fn plain_segment(s: &str) -> bool {
    naming::plain_segment(s, true)
}

pub fn clean_ext(ext: &str) -> Option<String> {
    (!ext.is_empty() && ext.len() <= MAX_EXT && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| ext.to_ascii_lowercase())
}

pub fn through_link(fs: &dyn ProjectFs, root: &Path, rel: &[&str]) -> bool {
    let mut p = root.to_path_buf();
    rel.iter().any(|seg| {
        p.push(seg);
        fs.is_link(&p).unwrap_or(true)
    })
}

pub fn read_capped(fs: &dyn ProjectFs, path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let bytes = fs.read_regular_max(path, max)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: NodeKind,
    pub title: String,
    pub front: Front,
    pub body: String,
    pub children: Vec<Item>,
    pub source_uuid: Option<String>,
}

impl Item {
    pub fn doc(title: &str, front: Front, body: String) -> Item {
        Item {
            kind: NodeKind::Doc,
            title: title.to_string(),
            front,
            body,
            children: Vec::new(),
            source_uuid: None,
        }
    }

    pub fn doc_with_uuid(title: &str, front: Front, body: String, uuid: Option<String>) -> Item {
        Item {
            source_uuid: uuid,
            ..Self::doc(title, front, body)
        }
    }

    pub fn folder(title: &str, front: Front, children: Vec<Item>) -> Item {
        Item {
            kind: NodeKind::Folder,
            title: title.to_string(),
            front,
            body: String::new(),
            children,
            source_uuid: None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Images {
    by_hash: HashMap<String, String>,
    pub files: Vec<Prepared>,
}

impl Images {
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<String> {
        let hash = assets::source_hash(bytes);
        if let Some(f) = self.by_hash.get(&hash) {
            return Ok(f.clone());
        }
        let p = assets::prepare(name, bytes)?;
        let file = p.file_name.clone();
        self.by_hash.insert(hash, file.clone());
        self.files.push(p);
        Ok(file)
    }
}

const OPEN: &str = "\u{e000}kalem-asset:";
const CLOSE: char = '\u{e001}';

pub fn asset_image(alt: &str, file: &str) -> String {
    format!("![{alt}]({OPEN}{file}{CLOSE})")
}

fn is_asset_file(s: &str) -> bool {
    let Some((stem, ext)) = s.rsplit_once('.') else {
        return false;
    };
    let Some((slug, hash)) = stem.rsplit_once('-') else {
        return false;
    };
    matches!(ext, "png" | "jpg" | "gif")
        && hash.len() == 12
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn fill_assets(body: &str, doc_path: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(a) = rest.find(OPEN) {
        let start = a + OPEN.len();
        let file = rest[start..].find(CLOSE).map(|b| &rest[start..start + b]);
        match file {
            Some(file) if is_asset_file(file) => {
                out.push_str(&rest[..a]);
                out.push_str(&assets::relative(doc_path, &format!("{ASSETS_DIR}/{file}")));
                rest = &rest[start + file.len() + CLOSE.len_utf8()..];
            }
            _ => {
                out.push_str(&rest[..start]);
                rest = &rest[start..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Debug)]
pub struct Research {
    pub title: String,
    pub ext: Option<String>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub manuscript: Vec<Item>,
    pub trash: Vec<Item>,
    pub research: Vec<Research>,
    pub labels: Option<Vec<TagEntry>>,
    pub statuses: Option<Vec<TagEntry>>,
    pub targets: Option<Targets>,
    pub fields: Vec<FieldDef>,
    pub collections: Vec<scrivener_extra::ImportedCollection>,
    pub cuttings: Vec<scrivener_extra::ImportedCutting>,
    pub snapshots_found: usize,
    pub images: Images,
    pub issues: Vec<ImportIssue>,
}

impl Plan {
    pub fn issue(&mut self, kind: ImportIssueKind, item: &str, detail: Option<String>) {
        self.issues.push(ImportIssue {
            kind,
            item: item.to_string(),
            detail,
        });
    }
}

pub type Progress<'a> = &'a mut dyn FnMut(ImportStage, u32, u32);

pub fn import(
    fs: Arc<dyn ProjectFs>,
    kind: ImportKind,
    source: &Path,
    dest: &Path,
    lang: &str,
    progress: Progress,
) -> Result<ImportReport> {
    let entry = check(fs.as_ref(), kind, source, dest)?;
    let dest_existed = fs.stat(dest).map_err(|e| io_err(dest, e))?.is_some();
    let lang = if lang == "id" { "id" } else { "en" };
    let plan = match kind {
        ImportKind::Scrivener => scrivener::read(fs.as_ref(), source, &entry, progress)?,
        ImportKind::Markdown => markdown::read(fs.as_ref(), source, progress)?,
        ImportKind::Docx => docx::read(source, lang, progress)?,
    };
    let total = count(&plan.manuscript).0 + count(&plan.trash).0;
    progress(ImportStage::Writing, total, total);
    let title = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "Imported".into());
    let staging = make_staging_dir(fs.as_ref(), dest)?;
    match build(fs.clone(), kind, source, &staging.path, &title, plan, lang) {
        Ok(report) => {
            if let Err(e) = publish_staging(&staging, dest, dest_existed) {
                clean_staging(fs.as_ref(), &staging);
                return Err(e);
            }
            progress(ImportStage::Done, total, total);
            Ok(report)
        }
        Err(e) => {
            log(&format!("import failed, removing staging directory: {e}"));
            clean_staging(fs.as_ref(), &staging);
            Err(e)
        }
    }
}

struct StagingDir {
    path: PathBuf,
    parent: PathBuf,
    parent_ident: Option<(u64, u64)>,
    dir_ident: Option<(u64, u64)>,
}

fn regular_dir_ident(path: &Path) -> Option<(u64, u64)> {
    crate::safe_io::dir_identity(path).ok()
}

impl StagingDir {
    fn still_owned(&self) -> bool {
        self.parent_ident.is_some()
            && self.dir_ident.is_some()
            && regular_dir_ident(&self.parent) == self.parent_ident
            && regular_dir_ident(&self.path) == self.dir_ident
    }
}

fn make_staging_dir(fs: &dyn ProjectFs, dest: &Path) -> Result<StagingDir> {
    let parent = dest.parent().ok_or_else(|| refused("not_absolute"))?;
    if has_symlink_ancestor(parent) {
        return Err(Error::Invalid(
            "destination folder path contains a symbolic link".into(),
        ));
    }
    fs.create_dir_all(parent).map_err(|e| io_err(parent, e))?;
    let parent_ident = regular_dir_ident(parent).ok_or_else(|| {
        Error::Invalid("destination parent folder is not a regular directory".into())
    })?;
    for _ in 0..16 {
        use rand::RngExt;
        let bytes: [u8; 8] = rand::rng().random();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let candidate = parent.join(format!(".kalem-import-{hex}"));
        match crate::safe_io::create_exclusive_dir(&candidate) {
            Ok(()) => {
                let dir_ident = regular_dir_ident(&candidate);
                return Ok(StagingDir {
                    path: candidate,
                    parent: parent.to_path_buf(),
                    parent_ident: Some(parent_ident),
                    dir_ident,
                });
            }
            Err(e) if crate::safe_io::is_exists_err(&e) => continue,
            Err(e) => return Err(io_err(&candidate, e)),
        }
    }
    Err(Error::Invalid(
        "could not allocate a private import staging directory".into(),
    ))
}

fn publish_staging(staging: &StagingDir, dest: &Path, dest_existed: bool) -> Result<()> {
    if !staging.still_owned() {
        return Err(Error::Invalid(
            "import staging directory changed before publication".into(),
        ));
    }
    let res = if dest_existed {
        crate::safe_io::publish_dir_into_empty(&staging.path, dest)
    } else {
        crate::safe_io::rename_dir_noreplace_strict(&staging.path, dest)
    };
    match res {
        Ok(()) => {
            if let Some(parent) = dest.parent() {
                let _ = crate::fs::StdFs.sync_dir(parent);
            }
            Ok(())
        }
        Err(e) if crate::safe_io::is_exists_err(&e) => {
            Err(Error::AlreadyExists(dest.to_path_buf()))
        }
        Err(e) => Err(io_err(dest, e)),
    }
}

fn has_symlink_ancestor(path: &Path) -> bool {
    let mut cur = PathBuf::new();
    for comp in path.components() {
        cur.push(comp);
        if std::fs::symlink_metadata(&cur)
            .ok()
            .is_some_and(|m| m.file_type().is_symlink())
        {
            return true;
        }
    }
    false
}

fn check(fs: &dyn ProjectFs, kind: ImportKind, source: &Path, dest: &Path) -> Result<PathBuf> {
    if !source.is_absolute() || !dest.is_absolute() || dest.file_name().is_none() {
        return Err(refused("not_absolute"));
    }
    if fs.is_link(source).unwrap_or(false) || fs.is_link(dest).unwrap_or(false) {
        return Err(Error::Invalid(
            "symbolic links cannot be used as import source or destination".into(),
        ));
    }
    if dest.parent().is_some_and(has_symlink_ancestor)
        || source.parent().is_some_and(has_symlink_ancestor)
    {
        return Err(Error::Invalid(
            "import folder path contains a symbolic link".into(),
        ));
    }
    let src = fs
        .stat(source)
        .map_err(|e| io_err(source, e))?
        .ok_or_else(|| Error::NotFound(source.display().to_string()))?;
    let (s, d) = (resolved(source), resolved(dest));
    if d.starts_with(&s) || s.starts_with(&d) {
        return Err(refused("nested"));
    }
    if let Some(e) = fs.stat(dest).map_err(|e| io_err(dest, e))?
        && (!e.is_dir || !fs.list(dest).map_err(|e| io_err(dest, e))?.is_empty())
    {
        return Err(Error::AlreadyExists(dest.to_path_buf()));
    }
    match kind {
        ImportKind::Scrivener => {
            if !src.is_dir {
                return Err(refused("not_scrivener"));
            }
            scrivener::find_scrivx(fs, source)
        }
        ImportKind::Markdown => {
            if !src.is_dir {
                return Err(refused("not_folder"));
            }
            Ok(source.to_path_buf())
        }
        ImportKind::Docx => {
            if src.is_dir {
                return Err(refused("not_docx"));
            }
            Ok(source.to_path_buf())
        }
    }
}

fn resolved(path: &Path) -> PathBuf {
    let lexical = crate::export::lexical(path);
    if let Some(c) = canonical(&lexical) {
        return c;
    }
    match (lexical.parent(), lexical.file_name()) {
        (Some(parent), Some(name)) => resolved(parent).join(name),
        _ => lexical,
    }
}

fn count(items: &[Item]) -> (u32, u32) {
    items.iter().fold((0, 0), |(d, f), i| {
        let (cd, cf) = count(&i.children);
        match i.kind {
            NodeKind::Doc => (d + 1 + cd, f + cf),
            NodeKind::Folder => (d + cd, f + 1 + cf),
        }
    })
}

fn build(
    fs: Arc<dyn ProjectFs>,
    kind: ImportKind,
    source: &Path,
    dest: &Path,
    title: &str,
    mut plan: Plan,
    lang: &str,
) -> Result<ImportReport> {
    let (project_id, ms) = {
        let p = Project::create_with(fs.clone(), dest, title)?;
        let snap = p.snapshot()?;
        (snap.project.id, snap.tree.manuscript.id)
    };
    let mut disk = Disk::new(fs, dest);
    let mut w = Writer {
        disk: &mut disk,
        taken: HashSet::from([project_id, ms.clone()]),
        uuid_to_doc: HashMap::new(),
    };
    let order = w.items(MANUSCRIPT, &plan.manuscript, None)?;
    let ms_file = FolderFile {
        front: Front {
            id: Some(ms.clone()),
            title: Some("Manuscript".into()),
            ..Default::default()
        },
        order,
    };
    w.disk
        .write(&format!("{MANUSCRIPT}/{FOLDER_FILE}"), &ms_file.to_bytes())?;
    w.items(TRASH, &plan.trash, Some(&ms))?;
    if !plan.images.files.is_empty() {
        w.disk.mkdir(ASSETS_DIR)?;
        for p in &plan.images.files {
            w.disk
                .write(&format!("{ASSETS_DIR}/{}", p.file_name), &p.bytes)?;
        }
    }
    let mut research_names = Vec::new();
    if !plan.research.is_empty() {
        w.disk.mkdir(RESEARCH_DIR)?;
        for r in &plan.research {
            let ext = r
                .ext
                .as_deref()
                .and_then(clean_ext)
                .map_or_else(String::new, |e| format!(".{e}"));
            let file = unique_name(&stem_for_title(&r.title), &ext, &research_names);
            if !plain_segment(&file) {
                return Err(Error::Invalid(format!(
                    "unsafe research file name {file:?}"
                )));
            }
            w.disk.write(&format!("{RESEARCH_DIR}/{file}"), &r.bytes)?;
            research_names.push(file);
        }
    }
    if plan.labels.is_some()
        || plan.statuses.is_some()
        || plan.targets.is_some()
        || !plan.fields.is_empty()
    {
        let raw = w.disk.read(PROJECT_FILE)?;
        let mut config = project_from_yaml(&raw).map_err(|m| w.disk.format_err(PROJECT_FILE, m))?;
        if let Some(l) = &plan.labels {
            config.labels = l.clone();
        }
        if let Some(s) = &plan.statuses {
            config.statuses = s.clone();
        }
        if let Some(t) = &plan.targets {
            config.targets = TargetsFile {
                project: t.project,
                session: t.session,
                unit: t.unit,
                extra: std::mem::take(&mut config.targets.extra),
            };
        }
        if !plan.fields.is_empty() {
            let mut entries = config.fields.take().unwrap_or_else(|| {
                FieldsMap(
                    RESERVED_FIELDS
                        .iter()
                        .map(|(k, ft)| {
                            let def = FieldDef {
                                key: (*k).to_string(),
                                name: None,
                                field_type: *ft,
                                options: Vec::new(),
                                reserved: true,
                            };
                            ((*k).to_string(), field_entry(&def, None))
                        })
                        .collect(),
                )
            });
            for f in &plan.fields {
                if !entries.0.iter().any(|(k, _)| k == &f.key) {
                    entries.0.push((f.key.clone(), field_entry(f, None)));
                }
            }
            config.fields = Some(entries);
        }
        let bytes = to_yaml(&config).into_bytes();
        if bytes != raw {
            w.disk.write(PROJECT_FILE, &bytes)?;
        }
    }
    let collections_written = write_imported_collections(&mut w, &plan.collections)?;
    let snapshots_written = write_imported_cuttings(&mut w, &plan.cuttings)?;
    if plan.snapshots_found > snapshots_written as usize {
        plan.issue(
            ImportIssueKind::Skipped,
            "snapshots_capped",
            Some(format!("{snapshots_written}/{}", plan.snapshots_found)),
        );
    }
    let (d1, f1) = count(&plan.manuscript);
    let (d2, f2) = count(&plan.trash);
    let report = ImportReport {
        kind,
        source: source.to_string_lossy().into_owned(),
        title: title.to_string(),
        docs: d1 + d2,
        folders: f1 + f2,
        images: plan.images.files.len() as u32,
        trashed: plan.trash.len() as u32,
        research_files: plan.research.len() as u32,
        collections: collections_written,
        custom_fields: plan.fields.len() as u32,
        snapshots: snapshots_written,
        issues: plan.issues,
        saved_to: report::REPORT_PATH.to_string(),
    };
    w.disk.write(
        report::REPORT_PATH,
        report::render(&report, lang).as_bytes(),
    )?;
    Ok(report)
}

struct Writer<'d> {
    disk: &'d mut Disk,
    taken: HashSet<String>,
    uuid_to_doc: HashMap<String, (String, String)>,
}

const MAX_IMPORTED_COLLECTIONS_YAML_BYTES: usize = 512 * 1024;

fn write_imported_collections(
    w: &mut Writer<'_>,
    cols: &[scrivener_extra::ImportedCollection],
) -> Result<u32> {
    if cols.is_empty() {
        return Ok(0);
    }
    let mut built: Vec<Collection> = Vec::new();
    let mut col_ids: HashSet<String> = HashSet::new();
    let mut yaml = String::new();
    for c in cols {
        let mut items = Vec::new();
        for u in &c.uuids {
            if let Some((doc_id, _)) = w.uuid_to_doc.get(u)
                && !items.contains(doc_id)
            {
                items.push(doc_id.clone());
            }
        }
        if items.is_empty() {
            continue;
        }
        let id = ids::new_id(|s| col_ids.contains(s));
        col_ids.insert(id.clone());
        let col = Collection {
            id,
            name: c.name.clone(),
            kind: CollectionKind::Manual,
            color: c.color,
            items,
            query: None,
        };
        let mut next = built.clone();
        next.push(col.clone());
        let rendered = to_yaml(&next);
        if rendered.len() > MAX_IMPORTED_COLLECTIONS_YAML_BYTES {
            break;
        }
        yaml = rendered;
        built.push(col);
    }
    if !built.is_empty() {
        w.disk.write(COLLECTIONS_FILE, yaml.as_bytes())?;
    }
    Ok(built.len() as u32)
}

fn write_imported_cuttings(
    w: &mut Writer<'_>,
    cuttings: &[scrivener_extra::ImportedCutting],
) -> Result<u32> {
    if cuttings.is_empty() {
        return Ok(0);
    }
    let mut written = 0u32;
    let mut total_bytes = 0u64;
    let mut used_ids = HashSet::new();
    let mut made_dir = false;
    for cut in cuttings {
        if written as usize >= MAX_CUTTINGS_SOFT {
            break;
        }
        let id = format!(
            "cut_{}",
            ids::new_id(|s| used_ids.contains(&format!("cut_{s}")))
        );
        used_ids.insert(id.clone());
        let (src_id, src_title) = cut
            .source_uuid
            .as_deref()
            .and_then(|u| w.uuid_to_doc.get(u))
            .map(|(id, title)| (Some(id.as_str()), Some(title.as_str())))
            .unwrap_or((None, None));
        let Ok(bytes) = serialize_cutting_file(
            &id,
            CuttingKind::ScrivenerVersion,
            &cut.title,
            src_id,
            src_title,
            &cut.created_at,
            &cut.body,
        ) else {
            continue;
        };
        if bytes.len() as u64 > MAX_CUTTING_FILE_BYTES
            || total_bytes.saturating_add(bytes.len() as u64) > MAX_CUTTINGS_SOFT_BYTES
        {
            continue;
        }
        if !made_dir {
            w.disk.mkdir(CUTTINGS_DIR)?;
            made_dir = true;
        }
        w.disk.write(&format!("{CUTTINGS_DIR}/{id}.md"), &bytes)?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        written += 1;
    }
    Ok(written)
}

impl Writer<'_> {
    fn id(&mut self) -> String {
        let id = ids::new_id(|s| self.taken.contains(s));
        self.taken.insert(id.clone());
        id
    }

    fn items(
        &mut self,
        dir: &str,
        items: &[Item],
        trashed_from: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut names = self.disk.names(dir)?;
        let mut order = Vec::new();
        for item in items {
            let id = self.id();
            let mut front = item.front.clone();
            front.id = Some(id.clone());
            front.title = Some(item.title.clone());
            front.trashed_from = trashed_from.map(str::to_string);
            let stem = stem_for_title(&item.title);
            match item.kind {
                NodeKind::Doc => {
                    let name = unique_name(&stem, ".md", &names);
                    let path = format!("{dir}/{name}");
                    let mut body = fill_assets(&item.body, &path);
                    if !body.is_empty() && !body.ends_with('\n') {
                        body.push('\n');
                    }
                    let bytes = [front.to_block(), body.into_bytes()].concat();
                    self.disk.write(&path, &bytes)?;
                    if trashed_from.is_none()
                        && dir.starts_with(MANUSCRIPT)
                        && let Some(uuid) = &item.source_uuid
                    {
                        self.uuid_to_doc
                            .insert(uuid.clone(), (id.clone(), item.title.clone()));
                    }
                    names.push(name);
                }
                NodeKind::Folder => {
                    let name = unique_name(&stem, "", &names);
                    let path = format!("{dir}/{name}");
                    self.disk.mkdir(&path)?;
                    let order = self.items(&path, &item.children, None)?;
                    let file = FolderFile { front, order };
                    self.disk
                        .write(&format!("{path}/{FOLDER_FILE}"), &file.to_bytes())?;
                    names.push(name);
                }
            }
            order.push(id);
        }
        Ok(order)
    }
}

fn clean_staging(_fs: &dyn ProjectFs, staging: &StagingDir) {
    if !staging.still_owned() {
        log(&format!(
            "{}: staging directory identity changed; refusing cleanup",
            staging.path.display()
        ));
        return;
    }
    let Some(name) = staging.path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if let Err(e) = crate::safe_io::remove_dir_verified_in(&staging.parent, name, staging.dir_ident)
    {
        log(&format!("{} not removed: {e}", staging.path.display()));
    }
}

pub fn strip_number(title: &str) -> String {
    let digits = title.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return title.to_string();
    }
    let rest = title[digits..].trim_start_matches([' ', '.', '_', '-']);
    if rest.trim().is_empty() {
        title.to_string()
    } else {
        rest.to_string()
    }
}

pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.to_lowercase().chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((kd, t)) if *kd == d => t.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(&cb) {
        let o = match (x.0, y.0) {
            (true, true) => {
                let (tx, ty) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
                tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty))
            }
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (false, false) => x.1.cmp(&y.1),
        };
        if o.is_ne() {
            return o;
        }
    }
    ca.len().cmp(&cb.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_natural_order() {
        assert_eq!(strip_number("01 Prologue"), "Prologue");
        assert_eq!(strip_number("2 Siang"), "Siang");
        assert_eq!(strip_number("10-Pagi"), "Pagi");
        assert_eq!(strip_number("1984"), "1984");
        assert_eq!(strip_number("3. "), "3. ");
        assert_eq!(strip_number("Malam"), "Malam");
        let mut v = vec![
            "Malam.md",
            "10 Pagi.md",
            "2 Siang.md",
            "b.md",
            "A.md",
            "02 x",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            [
                "2 Siang.md",
                "02 x",
                "10 Pagi.md",
                "A.md",
                "b.md",
                "Malam.md"
            ]
        );
    }

    #[test]
    fn only_plain_names_pass_as_one_segment() {
        for good in [
            "U1",
            "4F2A-B0C1",
            "Pasted Graphic.png",
            "content.rtf",
            "a.b",
        ] {
            assert!(plain_segment(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "../../etc",
            "/etc",
            "a/b",
            "..\\secret.png",
            "C:\\Windows",
            "C:",
            "nul\0byte",
            "CON",
            "con.md",
            "COM1.md",
            "lpt9",
            "AUX.tar.gz",
            "nul .txt",
            "name.",
            "name ",
            "content.rtf.",
        ] {
            assert!(!plain_segment(bad), "{bad:?}");
        }
        for fine in ["CONSOLE.md", "com10", "Aux-notes.md", "lpt.md"] {
            assert!(plain_segment(fine), "{fine}");
        }
    }

    #[test]
    fn extensions_are_short_and_plain() {
        assert_eq!(clean_ext("PNG").as_deref(), Some("png"));
        assert_eq!(clean_ext("tiff").as_deref(), Some("tiff"));
        for bad in [
            "",
            "x/../../../pwned",
            "p.ng",
            "a\\b",
            "..",
            "ab:c",
            "abcdefghijk",
        ] {
            assert_eq!(clean_ext(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn placeholders_become_relative_paths() {
        let body = format!("a\n\n{}\n", asset_image("cap", "rain-0123456789ab.png"));
        assert_eq!(
            fill_assets(&body, "manuscript/Bagian Satu/Siang.md"),
            "a\n\n![cap](../../_assets/rain-0123456789ab.png)\n"
        );
    }

    #[test]
    fn private_use_characters_in_the_text_stay_text() {
        let doc = "manuscript/Siang.md";
        let img = asset_image("peta", "map-0123456789ab.png");
        for prose in [
            "Ikon \u{e000} di sini, lalu teks.\n\n",
            "Dua \u{e000}\u{e001} ikon.\n\n",
            "\u{e000}kalem-asset:bukan gambar\u{e001} tetap.\n\n",
            "\u{e000}kalem-asset:x-0123456789ab.png tanpa penutup ",
            "\u{e001}\u{e000}",
        ] {
            let body = format!("{prose}{img}\n");
            assert_eq!(
                fill_assets(&body, doc),
                format!("{prose}![peta](../_assets/map-0123456789ab.png)\n"),
                "{prose:?}"
            );
        }
        assert!(is_asset_file("image-0123456789ab.jpg"));
        assert!(!is_asset_file("Image-0123456789ab.jpg"));
        assert!(!is_asset_file("x-0123456789a.png"));
        assert!(!is_asset_file("x-0123456789ab.svg"));
        assert!(!is_asset_file("../x-0123456789ab.png"));
    }
}
