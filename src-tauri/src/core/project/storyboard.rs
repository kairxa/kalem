use super::format::{
    COMIC_STATUSES, COMPILE_KEY, Front, MANUSCRIPT, PROJECT_FILE, ProjectFile, TYPE_KEY, TagEntry,
    project_from_yaml,
};
use super::{Inner, Project, ids, parse_config};
use crate::core::model::{BinderNode, ComicFormat, NodeKind, PrevChapterEnd, StoryboardDefaults};
use crate::core::storyboard::{self, config};
use crate::core::{Error, Result, log};

pub(super) fn seed_comic_project(
    config: &mut ProjectFile,
    resolved_lang: &str,
) -> (String, String, Vec<u8>) {
    config.statuses = COMIC_STATUSES
        .iter()
        .map(|s| TagEntry::Id((*s).to_string()))
        .collect();
    config.extra.insert(
        config::STORYBOARD_KEY.into(),
        config::to_json_value(&StoryboardDefaults::default()),
    );
    let ch_id = ids::new_id(|s| s == config.id);
    let (ch_title, ch_file, body) = if resolved_lang == "id" {
        (
            "Bab 1",
            "bab-1.md",
            "\n## Page — Pembuka\n\n### Panel\n[wide] Adegan pembuka bab.\n\n## Page\n\n### Panel\n\n",
        )
    } else {
        (
            "Chapter 1",
            "chapter-1.md",
            "\n## Page — Opening\n\n### Panel\n[wide] Opening beat of the chapter.\n\n## Page\n\n### Panel\n\n",
        )
    };
    let mut ch_front = Front {
        id: Some(ch_id.clone()),
        title: Some(ch_title.into()),
        status: Some("outline".into()),
        ..Default::default()
    };
    ch_front
        .extra
        .insert(TYPE_KEY.into(), serde_json::Value::String("comic".into()));
    ch_front
        .extra
        .insert(COMPILE_KEY.into(), serde_json::Value::Bool(false));
    let mut bytes = ch_front.to_block();
    bytes.extend_from_slice(body.as_bytes());
    (ch_id, format!("{MANUSCRIPT}/{ch_file}"), bytes)
}

impl Project {
    pub fn storyboard_set(&mut self, defaults: &StoryboardDefaults) -> Result<StoryboardDefaults> {
        self.lock().storyboard_set(defaults)
    }

    pub fn storyboard_prev_chapter_end(&self, doc_id: &str) -> Result<Option<PrevChapterEnd>> {
        self.lock().storyboard_prev_chapter_end(doc_id)
    }
}

impl Inner {
    fn storyboard_set(&mut self, defaults: &StoryboardDefaults) -> Result<StoryboardDefaults> {
        let want = config::validate(defaults)?;
        let raw = self.disk.read(PROJECT_FILE)?;
        let file = parse_config(&self.disk, &raw)?;
        let reads_back = |bytes: &Vec<u8>| {
            project_from_yaml(bytes).is_ok_and(|back| {
                let mut a = back.clone();
                let mut b = file.clone();
                let strip_known = |f: &mut super::format::ProjectFile| {
                    if let Some(serde_json::Value::Object(m)) =
                        f.extra.get_mut(config::STORYBOARD_KEY)
                    {
                        m.remove("format");
                        m.remove("first_page_side");
                        m.remove("page_target");
                        if m.is_empty() {
                            f.extra.remove(config::STORYBOARD_KEY);
                        }
                    } else {
                        f.extra.remove(config::STORYBOARD_KEY);
                    }
                };
                strip_known(&mut a);
                strip_known(&mut b);
                a == b && config::read(&back) == Some(want.clone())
            })
        };
        let bytes = config::edit(&raw, &want)
            .filter(reads_back)
            .unwrap_or_else(|| {
                log("kalem.yaml: storyboard lines not editable in place, rewriting the file");
                config::reserialise(&file, &want)
            });
        if bytes != raw {
            self.disk.write(PROJECT_FILE, &bytes)?;
        }
        self.config = parse_config(&self.disk, &bytes)?;
        Ok(config::read(&self.config).unwrap_or(want))
    }

    fn storyboard_prev_chapter_end(&self, doc_id: &str) -> Result<Option<PrevChapterEnd>> {
        self.store.get(doc_id)?;
        let tree = self.store.tree();
        let mut docs: Vec<&BinderNode> = Vec::new();
        collect_manuscript_docs(&tree.manuscript, &mut docs);
        let Some(pos) = docs.iter().position(|n| n.id == doc_id) else {
            return Ok(None);
        };
        let Some(prev) = docs[..pos]
            .iter()
            .rev()
            .find(|n| n.doc_type.as_deref() == Some("comic"))
        else {
            return Ok(None);
        };
        let node = self.store.get(&prev.id)?;
        let entry = node
            .doc()
            .map_err(|_| Error::Invalid(format!("{} is not a doc", prev.id)))?;
        let project_defaults = config::read(&self.config);
        let format = prev
            .comic
            .as_ref()
            .and_then(|c| c.format)
            .or_else(|| project_defaults.as_ref().map(|d| d.format))
            .unwrap_or(ComicFormat::Manga);
        let first_page_side = prev
            .comic
            .as_ref()
            .and_then(|c| c.first_page_side)
            .or_else(|| project_defaults.as_ref().map(|d| d.first_page_side))
            .unwrap_or_else(|| config::default_first_page_side(format));
        let first_folio = prev.comic.as_ref().and_then(|c| c.first_folio).unwrap_or(1);
        let parsed = storyboard::parse(&entry.body, &[]);
        let next = storyboard::chapter_end_next(&parsed, format, first_page_side, first_folio);
        Ok(Some(PrevChapterEnd {
            title: prev.title.clone(),
            side: next.side,
            folio: next.folio,
        }))
    }
}

fn collect_manuscript_docs<'a>(node: &'a BinderNode, out: &mut Vec<&'a BinderNode>) {
    match node.kind {
        NodeKind::Doc => out.push(node),
        NodeKind::Folder => {
            for child in &node.children {
                collect_manuscript_docs(child, out);
            }
        }
    }
}
