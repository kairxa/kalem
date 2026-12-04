use super::*;

impl MemLocal {
    pub(super) fn apply(&mut self, batch: &ApplyBatch) -> Vec<Outcome> {
        let checkpointing = batch.checkpoint
            && batch
                .ops
                .iter()
                .any(|op| !matches!(op, ApplyOp::Copy { .. }));
        if checkpointing {
            self.checkpoints.push(
                self.files
                    .iter()
                    .map(|(path, file)| (path.clone(), file.bytes.clone()))
                    .collect(),
            );
        }
        let mut outcomes = Vec::with_capacity(batch.ops.len());
        for op in &batch.ops {
            let displacement = match op {
                ApplyOp::Write {
                    path,
                    expect: Expect::Is(hash),
                    ..
                }
                | ApplyOp::Remove {
                    path, expect: hash, ..
                } => Some((path, hash)),
                _ => None,
            };
            if let Some((path, hash)) = displacement
                && let Some(original) = batch.first_sync_prior.get(path)
                && let Some(file) = self.files.get(path)
                && !file.locked
                && B3::of(&file.bytes) == *hash
            {
                if std::mem::take(&mut self.fail_first_sync_protection) {
                    outcomes.push(Outcome::Failed(LocalFail::Protection));
                    continue;
                }
                let covered = self.history
                    && checkpointing
                    && self
                        .checkpoints
                        .last()
                        .and_then(|tree| tree.get(original))
                        .is_some_and(|old| {
                            old == &file.bytes && old.len() as u64 <= KEEP_MAX_DELETE
                        });
                if !covered {
                    let body = Body::inline(file.bytes.clone());
                    self.apply_copy(path, &body, self.now.as_u64() / 1000);
                }
            }
            outcomes.push(self.apply_one(op, &batch.first_sync_prior));
        }
        self.batch_opaque = batch.opaque.clone();
        outcomes
    }

    fn apply_one(&mut self, op: &ApplyOp, prior: &BTreeMap<String, String>) -> Outcome {
        match op {
            ApplyOp::Copy {
                original,
                bytes,
                secs,
                ..
            } => self.apply_copy(original, bytes, *secs),
            ApplyOp::Rename { from, to, expect } => self.apply_rename(from, to, *expect),
            ApplyOp::Remove {
                path,
                expect,
                proof,
            } => {
                let _ = proof;
                self.apply_remove(path, *expect, prior.contains_key(path))
            }
            ApplyOp::Write {
                path,
                bytes,
                expect,
            } => self.apply_write(path, bytes, *expect),
        }
    }

    fn apply_copy(&mut self, original: &str, bytes: &Body, secs: u64) -> Outcome {
        let hash = B3::of(bytes.bytes());
        if self.copies.contains_key(&(original.to_owned(), hash)) {
            return Outcome::Done(Some(hash));
        }
        let (stem, ext) = copy_name(original, secs);
        let taken: BTreeSet<String> = self
            .files
            .keys()
            .filter_map(|path| path.strip_prefix(".kalem/conflicts/"))
            .map(str::to_lowercase)
            .collect();
        let name = (1..)
            .map(|n| match n {
                1 => format!("{stem}{ext}"),
                n => format!("{stem}-{n}{ext}"),
            })
            .find(|name| !taken.contains(&name.to_lowercase()))
            .expect("a free conflict name");
        let path = format!(".kalem/conflicts/{name}");
        self.files.insert(
            path.clone(),
            MemFile {
                bytes: bytes.bytes().to_vec(),
                locked: false,
            },
        );
        self.dirty.insert(path.clone());
        let sidecar = format!("{path}.json");
        let body = format!("{{\"path\":{original:?},\"source\":\"kalem-sync\"}}");
        self.files.insert(
            sidecar.clone(),
            MemFile {
                bytes: body.into_bytes(),
                locked: false,
            },
        );
        self.dirty.insert(sidecar);
        self.copies.insert((original.to_owned(), hash), path);
        Outcome::Done(Some(hash))
    }

    fn apply_rename(&mut self, from: &str, to: &str, expect: B3) -> Outcome {
        let current = self.files.get(from).map(|file| B3::of(&file.bytes));
        if current != Some(expect) {
            return Outcome::Stale(current);
        }
        if self.files[from].locked {
            return Outcome::Failed(LocalFail::Locked);
        }
        let to = self.respell(to);
        if to != from && self.files.contains_key(&to) {
            return Outcome::Failed(LocalFail::TargetOccupied);
        }
        if to != from {
            let file = self.files.remove(from).expect("a checked file");
            self.files.insert(to.clone(), file);
            self.dirty.insert(from.to_owned());
            self.dirty.insert(to.clone());
            if let Some(prev) = self.prev.as_mut()
                && let Some(node) = prev.remove(from)
            {
                prev.insert(to, node);
            }
        }
        Outcome::Done(Some(expect))
    }

    fn apply_remove(&mut self, path: &str, expect: B3, protected: bool) -> Outcome {
        let current = self.files.get(path).map(|file| B3::of(&file.bytes));
        if current != Some(expect) {
            return Outcome::Stale(current);
        }
        let file = &self.files[path];
        if file.locked {
            return Outcome::Failed(LocalFail::Locked);
        }
        let held = self
            .checkpoints
            .last()
            .is_some_and(|snapshot| snapshot.contains_key(path));
        let size = file.bytes.len() as u64;
        if protected || (self.history && held && size <= KEEP_MAX_DELETE && !never_sync(path)) {
            self.files.remove(path);
        } else {
            let kept = format!(".kalem/kept/{}/{}", self.kept_seq, path);
            self.kept_seq += 1;
            let file = self.files.remove(path).expect("a checked file");
            self.files.insert(kept, file);
        }
        self.dirty.insert(path.to_owned());
        if let Some(prev) = self.prev.as_mut() {
            prev.remove(path);
            let below = format!("{path}/");
            prev.retain(|entry, _| !entry.starts_with(&below));
        }
        Outcome::Done(None)
    }

    fn apply_write(&mut self, path: &str, bytes: &Body, expect: Expect) -> Outcome {
        let path = self.respell(path);
        let current = self.files.get(&path).map(|file| B3::of(&file.bytes));
        match expect {
            Expect::Absent if current.is_some() => return Outcome::Stale(current),
            Expect::Is(wanted) if current != Some(wanted) => return Outcome::Stale(current),
            _ => {}
        }
        if self.files.get(&path).is_some_and(|file| file.locked) {
            return Outcome::Failed(LocalFail::Locked);
        }
        let hash = B3::of(bytes.bytes());
        self.files.insert(
            path.clone(),
            MemFile {
                bytes: bytes.bytes().to_vec(),
                locked: false,
            },
        );
        self.dirty.insert(path);
        Outcome::Done(Some(hash))
    }
}
