use std::collections::HashSet;

use serde::Deserialize;

use super::naming::{stem_for_title, unique_name};
use super::{Inner, Project, clean_title};
use crate::core::fs::TMP_SUFFIX;
use crate::core::model::{BoardData, BoardEdge, BoardInfo, BoardNode};
use crate::core::store::hash;
use crate::core::{Error, Result, log};

pub const BOARDS_DIR: &str = "codex/boards";
pub const CANVAS_EXT: &str = ".canvas";

#[derive(Deserialize)]
struct RawCanvas {
    #[serde(default)]
    nodes: Vec<BoardNode>,
    #[serde(default)]
    edges: Vec<BoardEdge>,
}

fn check_id(id: &str) -> Result<String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.ends_with(CANVAS_EXT)
        || trimmed.chars().any(char::is_control)
    {
        return Err(Error::Invalid(format!("invalid board id: {id}")));
    }
    Ok(trimmed.to_string())
}

fn board_path(id: &str) -> Result<String> {
    let clean = check_id(id)?;
    Ok(format!("{BOARDS_DIR}/{clean}{CANVAS_EXT}"))
}

pub fn serialize_canvas(nodes: &[BoardNode], edges: &[BoardEdge]) -> Result<Vec<u8>> {
    let mut out = String::from("{\n  \"nodes\": [");
    if !nodes.is_empty() {
        out.push('\n');
        for (i, node) in nodes.iter().enumerate() {
            out.push_str("    ");
            let line = serde_json::to_string(node)
                .map_err(|e| Error::Invalid(format!("cannot serialise board node: {e}")))?;
            out.push_str(&line);
            if i + 1 < nodes.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ");
    }
    out.push_str("],\n  \"edges\": [");
    if !edges.is_empty() {
        out.push('\n');
        for (i, edge) in edges.iter().enumerate() {
            out.push_str("    ");
            let line = serde_json::to_string(edge)
                .map_err(|e| Error::Invalid(format!("cannot serialise board edge: {e}")))?;
            out.push_str(&line);
            if i + 1 < edges.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ");
    }
    out.push_str("]\n}\n");
    Ok(out.into_bytes())
}

fn parse_canvas(path: &str, bytes: &[u8]) -> Result<(Vec<BoardNode>, Vec<BoardEdge>)> {
    let raw: RawCanvas = serde_json::from_slice(bytes).map_err(|e| Error::Format {
        path: path.into(),
        message: e.to_string(),
    })?;
    Ok((raw.nodes, raw.edges))
}

impl Project {
    pub fn board_list(&mut self) -> Result<Vec<BoardInfo>> {
        self.run(false, |g| g.board_list())
    }

    pub fn board_read(&mut self, id: &str) -> Result<BoardData> {
        self.run(false, |g| g.board_read(id))
    }

    pub fn board_create(
        &mut self,
        name: &str,
        nodes: Vec<BoardNode>,
        edges: Vec<BoardEdge>,
    ) -> Result<BoardData> {
        self.run(false, |g| g.board_create(name, nodes, edges))
    }

    pub fn board_save(
        &mut self,
        id: &str,
        nodes: Vec<BoardNode>,
        edges: Vec<BoardEdge>,
        expected_rev: Option<&str>,
    ) -> Result<BoardData> {
        self.run(false, |g| g.board_save(id, nodes, edges, expected_rev))
    }

    pub fn board_rename(&mut self, id: &str, name: &str) -> Result<BoardInfo> {
        self.run(false, |g| g.board_rename(id, name))
    }

    pub fn board_delete(&mut self, id: &str) -> Result<()> {
        self.run(false, |g| g.board_delete(id))
    }
}

impl Inner {
    fn board_conflict_paths(&self) -> HashSet<String> {
        super::conflicts::list(&self.disk, &self.store, &self.clock)
            .unwrap_or_default()
            .into_iter()
            .filter(|c| c.path.starts_with("codex/boards/"))
            .map(|c| c.path)
            .collect()
    }

    fn board_info(
        id: &str,
        path: &str,
        bytes: &[u8],
        nodes: &[BoardNode],
        edges: &[BoardEdge],
        conflicts: &HashSet<String>,
    ) -> BoardInfo {
        BoardInfo {
            id: id.to_string(),
            name: id.to_string(),
            path: path.to_string(),
            node_count: u32::try_from(nodes.len()).unwrap_or(u32::MAX),
            edge_count: u32::try_from(edges.len()).unwrap_or(u32::MAX),
            rev: hash(bytes),
            has_conflict: conflicts.contains(path),
        }
    }

    pub(super) fn board_list(&self) -> Result<Vec<BoardInfo>> {
        if !self.disk.stat(BOARDS_DIR)?.is_some_and(|e| e.is_dir) {
            return Ok(Vec::new());
        }
        let conflicts = self.board_conflict_paths();
        let mut out = Vec::new();
        for e in self.disk.list(BOARDS_DIR)? {
            if e.is_dir
                || e.name.starts_with('.')
                || e.name.ends_with(TMP_SUFFIX)
                || !e.name.ends_with(CANVAS_EXT)
            {
                continue;
            }
            let Some(id) = e.name.strip_suffix(CANVAS_EXT) else {
                continue;
            };
            let path = format!("{BOARDS_DIR}/{}", e.name);
            let bytes = match self.disk.read(&path) {
                Ok(b) => b,
                Err(err) => {
                    log(&format!("{path}: could not read board: {err}"));
                    continue;
                }
            };
            match parse_canvas(&path, &bytes) {
                Ok((nodes, edges)) => {
                    out.push(Self::board_info(
                        id, &path, &bytes, &nodes, &edges, &conflicts,
                    ));
                }
                Err(err) => {
                    log(&format!("{path}: invalid JSON Canvas, skipped: {err}"));
                }
            }
        }
        out.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(out)
    }

    pub(super) fn board_read(&self, id: &str) -> Result<BoardData> {
        let clean = check_id(id)?;
        let path = board_path(&clean)?;
        let bytes = self
            .disk
            .read_opt(&path)?
            .ok_or_else(|| Error::NotFound(path.clone()))?;
        let (nodes, edges) = parse_canvas(&path, &bytes)?;
        let conflicts = self.board_conflict_paths();
        let info = Self::board_info(&clean, &path, &bytes, &nodes, &edges, &conflicts);
        Ok(BoardData { info, nodes, edges })
    }

    pub(super) fn board_create(
        &mut self,
        name: &str,
        nodes: Vec<BoardNode>,
        edges: Vec<BoardEdge>,
    ) -> Result<BoardData> {
        let title = clean_title(name)?;
        let stem = stem_for_title(&title);
        self.disk.mkdir(BOARDS_DIR)?;
        let siblings = self.disk.names(BOARDS_DIR)?;
        let file_name = unique_name(&stem, CANVAS_EXT, &siblings);
        let id = file_name
            .strip_suffix(CANVAS_EXT)
            .unwrap_or(&stem)
            .to_string();
        let path = format!("{BOARDS_DIR}/{file_name}");
        let bytes = serialize_canvas(&nodes, &edges)?;
        self.disk.write(&path, &bytes)?;
        let conflicts = self.board_conflict_paths();
        let info = Self::board_info(&id, &path, &bytes, &nodes, &edges, &conflicts);
        Ok(BoardData { info, nodes, edges })
    }

    pub(super) fn board_save(
        &mut self,
        id: &str,
        nodes: Vec<BoardNode>,
        edges: Vec<BoardEdge>,
        expected_rev: Option<&str>,
    ) -> Result<BoardData> {
        let clean = check_id(id)?;
        let path = board_path(&clean)?;
        let existing = self
            .disk
            .read_opt(&path)?
            .ok_or_else(|| Error::NotFound(path.clone()))?;
        if let Some(exp) = expected_rev {
            let current = hash(&existing);
            if current != exp {
                return Err(Error::Conflict(path));
            }
        }
        let bytes = serialize_canvas(&nodes, &edges)?;
        self.disk.write(&path, &bytes)?;
        let conflicts = self.board_conflict_paths();
        let info = Self::board_info(&clean, &path, &bytes, &nodes, &edges, &conflicts);
        Ok(BoardData { info, nodes, edges })
    }

    pub(super) fn board_rename(&mut self, id: &str, name: &str) -> Result<BoardInfo> {
        let clean = check_id(id)?;
        let old_path = board_path(&clean)?;
        let bytes = self
            .disk
            .read_opt(&old_path)?
            .ok_or_else(|| Error::NotFound(old_path.clone()))?;
        let title = clean_title(name)?;
        let new_stem = stem_for_title(&title);
        let new_file = format!("{new_stem}{CANVAS_EXT}");
        let new_path = format!("{BOARDS_DIR}/{new_file}");
        if new_path != old_path {
            let old_file = format!("{clean}{CANVAS_EXT}");
            let siblings = self.disk.names(BOARDS_DIR)?;
            let same_ci = old_file.eq_ignore_ascii_case(&new_file);
            if !same_ci && siblings.iter().any(|s| s.eq_ignore_ascii_case(&new_file)) {
                return Err(Error::AlreadyExists(new_path.into()));
            }
            self.disk.rename(&old_path, &new_path)?;
        }
        let (nodes, edges) = parse_canvas(&new_path, &bytes)?;
        let conflicts = self.board_conflict_paths();
        Ok(Self::board_info(
            &new_stem, &new_path, &bytes, &nodes, &edges, &conflicts,
        ))
    }

    pub(super) fn board_delete(&mut self, id: &str) -> Result<()> {
        let clean = check_id(id)?;
        let path = board_path(&clean)?;
        if self.disk.stat(&path)?.is_none() {
            return Err(Error::NotFound(path));
        }
        self.disk.remove_file(&path)?;
        Ok(())
    }
}
