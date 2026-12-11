use std::path::Path;

use git2::{ObjectType, Oid, Repository, Time};
use kalem_sync_engine::crypto::encoding::to_b64url;

use super::{CheckpointContext, Omissions, VersionEvidence, version_signature};
use crate::git::checkpoint_key::{
    CheckpointBinding, CheckpointSecretStore, MemorySecrets, prepare_checkpoint_key, test_binding,
};
use crate::git::{Counts, LocalOrigin, checkpoint_repository, message, test_snapshot as snapshot};

pub struct Fixture {
    pub repo: Repository,
    binding: CheckpointBinding,
    secrets: MemorySecrets,
    worktree: tempfile::TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        let worktree = tempfile::tempdir().unwrap();
        let repo = Repository::init(worktree.path()).unwrap();
        let binding = CheckpointBinding {
            repository: checkpoint_repository(worktree.path(), repo.path()).unwrap(),
            ..test_binding()
        };
        let secrets = MemorySecrets::new("capture-fixture");
        secrets
            .set("history-checkpoint-root-v1", &to_b64url(&[0x42; 32]))
            .unwrap();
        Self {
            repo,
            binding,
            secrets,
            worktree,
        }
    }

    pub fn root(&self) -> &Path {
        self.worktree.path()
    }

    pub fn context(&self, start: Option<Oid>, signed: bool) -> CheckpointContext {
        let key =
            signed.then(|| prepare_checkpoint_key(&self.secrets, &self.binding, None).unwrap());
        CheckpointContext::at(self.binding.clone(), key, start)
    }

    pub fn blob(&self, data: &[u8]) -> Oid {
        self.repo.blob(data).unwrap()
    }

    pub fn raw_tree(&self, entries: &[(&[u8], u32, Oid)]) -> Oid {
        let mut sorted: Vec<_> = entries.iter().collect();
        sorted.sort_by_key(|(name, mode, _)| {
            let mut key = name.to_vec();
            key.push(if *mode == 0o040000 { b'/' } else { 0 });
            key
        });
        let mut bytes = Vec::new();
        for &(name, mode, oid) in sorted {
            bytes.extend(format!("{mode:o} ").bytes());
            bytes.extend(name);
            bytes.push(0);
            bytes.extend(oid.as_bytes());
        }
        self.repo
            .odb()
            .unwrap()
            .write(ObjectType::Tree, &bytes)
            .unwrap()
    }

    pub fn project_tree(&self, entries: &[(&[u8], u32, Oid)]) -> Oid {
        let mut entries = entries.to_vec();
        entries.push((
            b"kalem.yaml",
            0o100644,
            self.blob(b"id: book\ntitle: Book\n"),
        ));
        self.raw_tree(&entries)
    }

    pub fn version(&self, tree: Oid, parents: &[Oid], omissions: Option<&Omissions>) -> Oid {
        let tree = self.repo.find_tree(tree).unwrap();
        let time = Time::new(1792678440, 420);
        let mut metadata = message(&snapshot(), Counts::default());
        if let Some(omissions) = omissions {
            let evidence = VersionEvidence {
                tree: &tree,
                parent: parents.first().copied(),
                time,
                message: &metadata,
            };
            let trailer = self
                .context(None, true)
                .sign_checkpoint(&self.repo, evidence, LocalOrigin::default(), omissions)
                .unwrap();
            metadata.push_str(&trailer);
        }
        let sig = version_signature(Some("desk-7f3a"), time).unwrap();
        let parents: Vec<_> = parents
            .iter()
            .map(|&oid| self.repo.find_commit(oid).unwrap())
            .collect();
        self.repo
            .commit(
                None,
                &sig,
                &sig,
                &metadata,
                &tree,
                &parents.iter().collect::<Vec<_>>(),
            )
            .unwrap()
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}
