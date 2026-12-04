use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{FixedOffset, TimeZone};
use git2::{ObjectType, Oid, Repository, Time, Tree};

use super::checkpoint_key::{CheckpointBinding, CheckpointKey};
use super::staging::{MAX_OMISSION_PATH, MAX_OMISSIONS};
pub use super::staging::{Omission, OmissionKind, Omissions};
use super::{Counts, LocalOrigin, NewVersion, VersionKind, enum_from, version_signature};
use crate::core::project::format::{PROJECT_FILE, project_from_yaml};

const TRAILER: &str = "Kalem-Checkpoint: v1.";
const DOMAIN: &[u8] = b"kalem history checkpoint v1\0";
const MAX_MESSAGE: usize = 16 * 1024;
const MAX_CONFIG: usize = 256 * 1024;
const MAX_WIRE_FACTS: usize = 400_000;

pub struct CheckpointContext {
    binding: CheckpointBinding,
    start: Option<Oid>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    key: Option<CheckpointKey>,
}

impl CheckpointContext {
    #[cfg(test)]
    pub fn new(binding: CheckpointBinding, key: Option<CheckpointKey>) -> Self {
        Self::at(binding, key, None)
    }

    pub fn at(binding: CheckpointBinding, key: Option<CheckpointKey>, start: Option<Oid>) -> Self {
        Self {
            start,
            wake: None,
            key: key.filter(|key| key.binding() == &binding),
            binding,
        }
    }

    pub(crate) fn with_waker(mut self, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.wake = Some(wake);
        self
    }

    pub(super) fn wake_worker(&self) {
        if let Some(wake) = &self.wake {
            #[cfg(test)]
            crate::sync::command_timing_tests::at_phase(
                crate::sync::command_timing_tests::Phase::Wake,
            );
            wake();
        }
    }

    pub(super) fn sign_checkpoint(
        &self,
        repo: &Repository,
        version: VersionEvidence<'_>,
        origin: LocalOrigin,
        omissions: &Omissions,
    ) -> Option<String> {
        let key = self.key.as_ref()?;
        if self.start.is_some() && version.parent.is_none() {
            return None;
        }
        valid_metadata(version.message)?;
        same_project(repo, version.tree, &self.binding).then_some(())?;
        #[cfg(test)]
        crate::sync::command_timing_tests::at_phase(crate::sync::command_timing_tests::Phase::Sign);
        let facts = CheckpointFacts {
            origin: origin.number(),
            omissions: omissions.clone(),
        };
        facts.valid().then(|| signed_line(key, version, &facts))
    }

    pub(crate) fn repository(&self) -> &str {
        &self.binding.repository
    }

    pub(crate) fn start(&self) -> Option<Oid> {
        self.start
    }

    pub fn verify(
        &self,
        repo: &Repository,
        commit: &git2::Commit<'_>,
    ) -> Result<CheckpointFacts, CheckpointProofError> {
        let key = self.key.as_ref().ok_or(CheckpointProofError::Unprovable)?;
        verify(repo, commit, key).ok_or(CheckpointProofError::Invalid)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CheckpointProofError {
    Unprovable,
    Invalid,
}

#[derive(Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct CheckpointFacts {
    pub origin: Option<u64>,
    pub omissions: Omissions,
}

impl CheckpointFacts {
    fn valid(&self) -> bool {
        let entries = &self.omissions.omissions;
        self.origin != Some(0)
            && entries.len() <= MAX_OMISSIONS
            && entries.windows(2).all(|pair| pair[0] < pair[1])
            && entries.iter().all(|entry| path_valid(&entry.path))
            && self
                .omissions
                .overflow_scope
                .as_ref()
                .is_none_or(|scope| scope.is_empty() || path_valid(scope))
    }
}

fn path_valid(path: &[u8]) -> bool {
    path.len() <= MAX_OMISSION_PATH
        && !path.contains(&0)
        && path
            .split(|&c| c == b'/')
            .all(|part| !matches!(part, b"" | b"." | b".."))
}

#[derive(Clone, Copy)]
pub(super) struct VersionEvidence<'a> {
    pub(super) tree: &'a Tree<'a>,
    pub(super) parent: Option<Oid>,
    pub(super) time: Time,
    pub(super) message: &'a str,
}

fn canonical(
    key: &CheckpointKey,
    version: VersionEvidence<'_>,
    facts: &CheckpointFacts,
) -> Vec<u8> {
    #[derive(serde::Serialize)]
    struct Claims<'a> {
        tree: String,
        parent: Option<String>,
        binding: &'a CheckpointBinding,
        key_id: String,
        time: [i64; 2],
        message: &'a str,
        facts: &'a CheckpointFacts,
    }
    let mut bytes = DOMAIN.to_vec();
    serde_json::to_writer(
        &mut bytes,
        &Claims {
            tree: version.tree.id().to_string(),
            parent: version.parent.map(|id| id.to_string()),
            binding: key.binding(),
            key_id: key.id().to_string(),
            time: [
                version.time.seconds(),
                i64::from(version.time.offset_minutes()),
            ],
            message: version.message,
            facts,
        },
    )
    .expect("checkpoint claims serialize");
    bytes
}

fn signed_line(
    key: &CheckpointKey,
    version: VersionEvidence<'_>,
    facts: &CheckpointFacts,
) -> String {
    let raw = serde_json::to_vec(facts).expect("checkpoint facts serialize");
    let mac = key.mac(&canonical(key, version, facts));
    format!("{TRAILER}{}.{mac}\n", URL_SAFE_NO_PAD.encode(raw))
}

fn split_trailer(full: &str) -> Option<(&str, &str)> {
    let (message, trailer) = full.strip_suffix('\n')?.rsplit_once('\n')?;
    Some((full.get(..message.len() + 1)?, trailer))
}

fn verify(
    repo: &Repository,
    commit: &git2::Commit<'_>,
    key: &CheckpointKey,
) -> Option<CheckpointFacts> {
    if commit.parent_count() > 1
        || commit.message_raw_bytes().len() > MAX_MESSAGE + MAX_WIRE_FACTS + 100
    {
        return None;
    }
    let full = std::str::from_utf8(commit.message_raw_bytes()).ok()?;
    let (message, trailer) = split_trailer(full)?;
    let (encoded, hex) = trailer.strip_prefix(TRAILER)?.split_once('.')?;
    if encoded.len() > MAX_WIRE_FACTS {
        return None;
    }
    let mac = blake3::Hash::from_hex(hex).ok()?;
    if mac.to_hex().as_str() != hex {
        return None;
    }
    let raw = URL_SAFE_NO_PAD.decode(encoded).ok()?;
    let facts: CheckpointFacts = serde_json::from_slice(&raw).ok()?;
    if !facts.valid()
        || URL_SAFE_NO_PAD.encode(&raw) != encoded
        || serde_json::to_vec(&facts).ok()? != raw
    {
        return None;
    }
    let device = valid_metadata(message)?;
    let tree = commit.tree().ok()?;
    let version = VersionEvidence {
        tree: &tree,
        parent: commit.parent_id(0).ok(),
        time: commit.time(),
        message,
    };
    if !same_project(repo, &tree, key.binding()) || key.mac(&canonical(key, version, &facts)) != mac
    {
        return None;
    }
    let sig = version_signature(device, version.time).ok()?;
    let parent = version
        .parent
        .map(|id| repo.find_commit(id))
        .transpose()
        .ok()?;
    let parents: Vec<_> = parent.iter().collect();
    let buffer = repo
        .commit_create_buffer(&sig, &sig, full, &tree, &parents)
        .ok()?;
    (Oid::hash_object(ObjectType::Commit, &buffer).ok()? == commit.id()).then_some(facts)
}

fn same_project(repo: &Repository, tree: &Tree<'_>, binding: &CheckpointBinding) -> bool {
    let Some(entry) = tree.get_name(PROJECT_FILE) else {
        return false;
    };
    matches!(entry.filemode(), 0o100644 | 0o100755)
        && repo
            .odb()
            .and_then(|odb| odb.read_header(entry.id()))
            .is_ok_and(|(size, kind)| size <= MAX_CONFIG && kind == ObjectType::Blob)
        && repo
            .find_blob(entry.id())
            .ok()
            .and_then(|blob| project_from_yaml(blob.content()).ok())
            .is_some_and(|config| !config.id.trim().is_empty() && config.id == binding.project_id)
}

fn valid_metadata(message: &str) -> Option<Option<&str>> {
    if message.len() > MAX_MESSAGE {
        return None;
    }
    let (_, block) = message.split_once("\n\n")?;
    let mut lines = block.lines().map(|line| line.split_once(": "));
    let mut next = lines.next().flatten();
    let mut field = |key| match next {
        Some((name, value)) if name == key => {
            next = lines.next().flatten();
            Some(value)
        }
        _ => None,
    };
    let kind = enum_from(field("Kalem-Kind")?)?;
    let reason = field("Kalem-Reason")
        .map(|raw| enum_from(raw).map(Some))
        .unwrap_or(Some(None))?;
    if (kind == VersionKind::Checkpoint) != reason.is_some() {
        return None;
    }
    let device = field("Kalem-Device");
    let counts = Counts {
        words: field("Kalem-Words")?.parse().ok()?,
        chars: field("Kalem-Chars")?.parse().ok()?,
    };
    let title = field("Kalem-Title");
    let origin = field("Kalem-Origin");
    let time = FixedOffset::east_opt(0)?.timestamp_opt(0, 0).single()?;
    let v = NewVersion {
        kind,
        reason,
        title,
        device,
        origin,
        time,
        always: false,
    };
    (super::message(&v, counts) == message).then_some(device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::git::Store;
    use crate::core::git::checkpoint_key::{prepare_checkpoint_key, test_binding};
    use crate::core::git::l3_tests::{local_store, snapshot};
    use crate::core::model::CheckpointReason;
    use crate::sync::keys::{MemorySecrets, SecretStore};

    fn context(binding: CheckpointBinding) -> CheckpointContext {
        let secrets = MemorySecrets::new("profile");
        secrets
            .set(
                "history-checkpoint-root-v1",
                &URL_SAFE_NO_PAD.encode([0x42; 32]),
            )
            .unwrap();
        let key = prepare_checkpoint_key(&secrets, &binding, None);
        CheckpointContext::new(binding, key)
    }

    fn commit(store: &mut Store, v: &NewVersion<'_>, origin: LocalOrigin) -> Oid {
        store
            .commit_version(v, Some(origin), &|| true)
            .unwrap()
            .unwrap()
    }

    fn fixture() -> (tempfile::TempDir, Store, Oid, Oid) {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = local_store(tmp.path());
        std::fs::write(tmp.path().join(PROJECT_FILE), b"id: book\n").unwrap();
        let parent = store.commit(&snapshot()).unwrap().unwrap();
        store.set_checkpoint_for_test(context(test_binding()));
        let id = commit(&mut store, &snapshot(), LocalOrigin::default());
        assert!(
            context(test_binding())
                .verify(&store.repo, &store.repo.find_commit(id).unwrap())
                .is_ok()
        );
        (tmp, store, parent, id)
    }

    fn recreate(
        repo: &Repository,
        from: &git2::Commit<'_>,
        message: &str,
        parents: &[&git2::Commit<'_>],
    ) -> Oid {
        repo.commit(
            None,
            &from.author(),
            &from.committer(),
            message,
            &from.tree().unwrap(),
            parents,
        )
        .unwrap()
    }

    #[test]
    fn l3_trailer_refuses_forgery_and_duplicate_marker() {
        let (_tmp, store, parent, id) = fixture();
        let repo = &store.repo;
        let parent = repo.find_commit(parent).unwrap();
        let signed = repo.find_commit(id).unwrap();
        let full = std::str::from_utf8(signed.message_raw_bytes()).unwrap();
        let (prefix, tail) = full.rsplit_once('.').unwrap();
        let alternate = if tail.starts_with('0') { '1' } else { '0' };
        let forged = format!("{prefix}.{alternate}{}", &tail[1..]);
        let trailer = full.lines().last().unwrap();
        for message in [forged, format!("{full}{trailer}\n"), format!("{full}junk")] {
            let id = recreate(repo, &signed, &message, &[&parent]);
            let forged = repo.find_commit(id).unwrap();
            assert_eq!(
                context(test_binding()).verify(repo, &forged),
                Err(CheckpointProofError::Invalid)
            );
        }
    }

    #[test]
    fn l3_trailer_refuses_a_copy_under_another_binding() {
        let (tmp, _, _, id) = fixture();
        let copy = tempfile::tempdir().unwrap();
        let repo = Repository::clone(tmp.path().to_str().unwrap(), copy.path()).unwrap();
        let signed = repo.find_commit(id).unwrap();
        let other = CheckpointBinding {
            repository: "another-repository".into(),
            ..test_binding()
        };
        assert_eq!(
            context(other).verify(&repo, &signed),
            Err(CheckpointProofError::Invalid)
        );
        let other = CheckpointBinding {
            rpid: "another-vault".into(),
            ..test_binding()
        };
        assert_eq!(
            context(other).verify(&repo, &signed),
            Err(CheckpointProofError::Invalid)
        );
    }

    #[test]
    fn l3_trailer_refuses_wrong_project_even_with_valid_mac() {
        let (tmp, mut store, _, _) = fixture();
        std::fs::write(tmp.path().join(PROJECT_FILE), b"id: another\n").unwrap();
        let unsigned = commit(&mut store, &snapshot(), LocalOrigin::default());
        let canonical_context = context(test_binding());
        let key = canonical_context.key.as_ref().unwrap();
        let repo = &store.repo;
        let unsigned = repo.find_commit(unsigned).unwrap();
        let message = std::str::from_utf8(unsigned.message_raw_bytes()).unwrap();
        assert!(!message.contains(TRAILER));
        let tree = unsigned.tree().unwrap();
        let version = VersionEvidence {
            tree: &tree,
            parent: unsigned.parent_id(0).ok(),
            time: unsigned.time(),
            message,
        };
        let facts = CheckpointFacts {
            origin: None,
            omissions: Omissions::default(),
        };
        let forged = format!("{message}{}", signed_line(key, version, &facts));
        let id = recreate(repo, &unsigned, &forged, &[&unsigned.parent(0).unwrap()]);
        assert_eq!(
            canonical_context.verify(repo, &repo.find_commit(id).unwrap()),
            Err(CheckpointProofError::Invalid)
        );
    }

    #[test]
    fn l3_trailer_refuses_a_second_or_changed_parent() {
        let (_tmp, store, parent, id) = fixture();
        let repo = &store.repo;
        let parent = repo.find_commit(parent).unwrap();
        let signed = repo.find_commit(id).unwrap();
        let message = std::str::from_utf8(signed.message_raw_bytes()).unwrap();
        for parents in [vec![&parent, &signed], vec![&signed], vec![]] {
            let id = recreate(repo, &signed, message, &parents);
            assert_eq!(
                context(test_binding()).verify(repo, &repo.find_commit(id).unwrap()),
                Err(CheckpointProofError::Invalid)
            );
        }
    }

    #[test]
    fn l3_trailer_missing_key_is_unprovable_and_stays_local() {
        let (_tmp, mut store, _, id) = fixture();
        store.set_checkpoint_for_test(CheckpointContext::new(test_binding(), None));
        let new = commit(&mut store, &snapshot(), LocalOrigin::default());
        let signed = store.repo.find_commit(id).unwrap();
        assert_eq!(
            store
                .checkpoint
                .as_ref()
                .unwrap()
                .signing
                .verify(&store.repo, &signed),
            Err(CheckpointProofError::Unprovable)
        );
        let now = store.repo.find_commit(new).unwrap();
        assert_eq!(store.head(), Some(new));
        assert_eq!(
            now.message_raw_bytes(),
            crate::core::git::message(&snapshot(), Counts::default()).as_bytes()
        );
    }

    #[test]
    fn l3_trailer_canonical_bytes_and_origin() {
        let (tmp, mut store, _, sample) = fixture();
        std::fs::write(tmp.path().join("excluded.kalem-tmp"), b"ignored").unwrap();
        let mut origin = LocalOrigin::default();
        origin.advance();
        let checkpoint = NewVersion {
            kind: VersionKind::Checkpoint,
            reason: Some(CheckpointReason::BeforeSync),
            ..snapshot()
        };
        let id = commit(&mut store, &checkpoint, origin);
        let duplicate = commit(&mut store, &checkpoint, origin);
        let explicit = commit(&mut store, &snapshot(), origin);
        let binding = context(test_binding());
        let repo = &store.repo;
        let signed = repo.find_commit(id).unwrap();
        let facts = binding.verify(repo, &signed).unwrap();
        assert_eq!(facts.origin, Some(1));
        assert_eq!(
            facts.omissions.omissions,
            [Omission {
                path: b"excluded.kalem-tmp".to_vec(),
                kind: OmissionKind::Excluded
            }]
        );
        assert!(
            binding
                .verify(repo, &repo.find_commit(duplicate).unwrap())
                .is_err()
        );
        assert!(
            binding
                .verify(repo, &repo.find_commit(explicit).unwrap())
                .is_ok()
        );
        let sample = repo.find_commit(sample).unwrap();
        let full = std::str::from_utf8(sample.message_raw_bytes()).unwrap();
        let (message, trailer) = split_trailer(full).unwrap();
        let version = VersionEvidence {
            tree: &sample.tree().unwrap(),
            parent: sample.parent_id(0).ok(),
            time: sample.time(),
            message,
        };
        let sample_facts = binding.verify(repo, &sample).unwrap();
        let claims = canonical(binding.key.as_ref().unwrap(), version, &sample_facts);
        let expected = concat!(
            "kalem history checkpoint v1\0",
            include_str!("l3-canonical-checkpoint.json")
        );
        assert_eq!(claims, expected.as_bytes());
        assert_eq!(trailer, include_str!("l3-canonical-trailer.txt"));
    }
}

#[cfg(test)]
pub(crate) mod capture_fixture;
