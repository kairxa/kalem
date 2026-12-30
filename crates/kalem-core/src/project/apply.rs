use super::{Inner, Project, Shared, frontmatter};
use crate::model::{CheckpointReason, DocChange, Version, VersionKind};
use crate::store::hash;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub change: Option<DocChange>,
    pub checkpoint: Option<Version>,
    pub version: Option<Version>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppliedMany {
    pub changes: Vec<DocChange>,
    pub checkpoint: Option<Version>,
    pub version: Option<Version>,
}

impl Inner {
    fn expect_body(&mut self, id: &str, base_hash: &str) -> Result<()> {
        let node = self.node_fresh(id)?;
        node.doc()?;
        let path = node.path.clone();
        let bytes = self
            .disk
            .read_opt(&path)?
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        if hash(frontmatter::split_doc(&bytes).body) == base_hash {
            Ok(())
        } else {
            Err(Error::Conflict(id.to_string()))
        }
    }
}

impl Shared {
    pub fn apply_body(
        &self,
        id: &str,
        base_hash: &str,
        body: &str,
        version: Option<(&str, &str)>,
    ) -> Result<Applied> {
        let many = self.apply_bodies(&[(id, base_hash, body)], version)?;
        Ok(Applied {
            change: many.changes.into_iter().next(),
            checkpoint: many.checkpoint,
            version: many.version,
        })
    }

    pub fn apply_bodies(
        &self,
        docs: &[(&str, &str, &str)],
        version: Option<(&str, &str)>,
    ) -> Result<AppliedMany> {
        let out = self.apply_now(docs, version);
        self.emit_codex();
        out
    }

    fn apply_now(
        &self,
        docs: &[(&str, &str, &str)],
        version: Option<(&str, &str)>,
    ) -> Result<AppliedMany> {
        let mut slot = self.store();
        {
            let mut g = self.inner();
            for (id, base, _) in docs {
                g.expect_body(id, base)?;
            }
        }
        let checkpoint = match version {
            Some(_) if !docs.is_empty() => {
                self.checkpoint_if_on(&mut slot, CheckpointReason::BeforeApply)?
            }
            _ => None,
        };
        let mut changes = Vec::new();
        {
            let mut g = self.inner();
            for (id, base, _) in docs {
                g.expect_body(id, base)?;
            }
            for (id, _, body) in docs {
                changes.extend(g.write_body(id, body.as_bytes())?);
            }
        }
        let version = match version {
            Some((origin, title)) if !changes.is_empty() => {
                self.commit_origin_if_on(&mut slot, origin, title)?
            }
            _ => None,
        };
        Ok(AppliedMany {
            changes,
            checkpoint,
            version,
        })
    }

    pub fn commit_apply(&self, origin: &str, title: &str) -> Result<Option<Version>> {
        let mut slot = self.store();
        self.commit_origin_if_on(&mut slot, origin, title)
    }

    fn commit_origin_if_on(
        &self,
        slot: &mut super::history::Slot,
        origin: &str,
        title: &str,
    ) -> Result<Option<Version>> {
        let title = title.trim();
        let title = (!title.is_empty()).then_some(title);
        match slot {
            super::history::Slot::Off(_) => Ok(None),
            super::history::Slot::On(_) => {
                self.inner().flush_past_rows();
                self.commit_with(
                    slot,
                    VersionKind::Apply,
                    None,
                    title,
                    (Some(origin), false),
                    None,
                )
            }
        }
    }
}

impl Project {
    pub fn apply_body(
        &self,
        id: &str,
        base_hash: &str,
        body: &str,
        version: Option<(&str, &str)>,
    ) -> Result<Applied> {
        self.shared.apply_body(id, base_hash, body, version)
    }

    pub fn apply_bodies(
        &self,
        docs: &[(&str, &str, &str)],
        version: Option<(&str, &str)>,
    ) -> Result<AppliedMany> {
        self.shared.apply_bodies(docs, version)
    }

    pub fn commit_apply(&self, origin: &str, title: &str) -> Result<Option<Version>> {
        self.shared.commit_apply(origin, title)
    }
}
