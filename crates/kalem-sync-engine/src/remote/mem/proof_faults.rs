use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contradict {
    Hash,
    Key,
    Echo,
}

impl Contradict {
    pub const ALL: [Self; 3] = [Self::Hash, Self::Key, Self::Echo];
}

#[derive(Default)]
pub(super) struct ProofFaults {
    misstated: BTreeMap<Key, [u8; 32]>,
    replay: Vec<Listed>,
    twice: Option<(Key, bool)>,
    contradict: VecDeque<Contradict>,
    swapped: BTreeMap<Key, Vec<u8>>,
    deleted: BTreeMap<Key, Stored>,
    revert: Option<(Key, bool)>,
    wrong_version: Option<Key>,
}

#[must_use]
pub fn protocol_hash(bytes: &[u8], parts: u32, part_size: u64) -> [u8; 32] {
    let size = usize::try_from(part_size).unwrap_or(usize::MAX).max(1);
    if parts <= 1 || bytes.is_empty() {
        return part_hash(bytes);
    }
    let digests: Vec<u8> = bytes.chunks(size).flat_map(part_hash).collect();
    part_hash(&digests)
}

impl MemRemote {
    #[must_use]
    pub fn proof_part_size(&self) -> u64 {
        self.part_size
    }

    #[must_use]
    pub fn blob_keys(&self) -> Vec<Key> {
        self.model
            .objects
            .keys()
            .filter(|key| key.is_blob())
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn true_tuple(&self, key: &Key) -> Option<(Version, [u8; 32])> {
        self.model.objects.get(key).map(|stored| {
            let hash = protocol_hash(&stored.bytes, stored.parts, self.part_size);
            (stored.version.clone(), hash)
        })
    }

    #[must_use]
    pub fn true_bytes(&self, key: &Key) -> Option<Vec<u8>> {
        self.model
            .objects
            .get(key)
            .map(|stored| stored.bytes.clone())
    }

    #[must_use]
    pub fn bytes_swapped(&self, key: &Key) -> bool {
        self.proof_faults.swapped.contains_key(key)
    }

    #[must_use]
    pub fn proof_epoch(&self) -> Option<&ProofEpoch> {
        self.epoch.as_ref()
    }

    pub fn misstate_hash(&mut self, key: &Key) -> bool {
        let Some(stored) = self.model.objects.get_mut(key) else {
            return false;
        };
        match self.proof_faults.misstated.remove(key) {
            Some(truth) => stored.sha = truth,
            None => {
                self.proof_faults.misstated.insert(key.clone(), stored.sha);
                stored.sha[0] ^= 0x80;
            }
        }
        self.relist_in_place(key)
    }

    pub fn relist_in_place(&mut self, key: &Key) -> bool {
        let seq = self.model.next_seq;
        let Some(stored) = self.model.objects.get_mut(key) else {
            return false;
        };
        stored.seq = seq;
        self.model.next_seq += 1;
        self.model.log.push(LogEntry {
            seq,
            key: key.clone(),
            live: true,
        });
        true
    }

    pub fn swap_bytes_silently(&mut self, key: &Key, bytes: Vec<u8>) -> bool {
        let Some(stored) = self.model.objects.get_mut(key) else {
            return false;
        };
        let truth = std::mem::replace(&mut stored.bytes, bytes);
        self.proof_faults
            .swapped
            .entry(key.clone())
            .or_insert(truth);
        true
    }

    pub fn delete_silently(&mut self, key: &Key, replay: bool) -> bool {
        let Some(stored) = self.model.objects.remove(key) else {
            return false;
        };
        if replay {
            self.proof_faults
                .replay
                .push(self.listed(VaultModel::listed(key, &stored)));
        }
        self.proof_faults.deleted.insert(key.clone(), stored);
        true
    }

    pub(super) fn heal_proof_faults(&mut self) {
        let faults = std::mem::take(&mut self.proof_faults);
        for (key, truth) in faults.misstated {
            if let Some(stored) = self.model.objects.get_mut(&key) {
                stored.sha = truth;
                self.relist_in_place(&key);
            }
        }
        for (key, stored) in faults.deleted {
            if !self.model.objects.contains_key(&key) {
                self.model.objects.insert(key.clone(), stored);
                self.relist_in_place(&key);
            }
        }
        for (key, bytes) in faults.swapped {
            if let Some(stored) = self.model.objects.get_mut(&key) {
                stored.bytes = bytes;
            }
        }
        self.receipt_lies.clear();
    }

    pub fn feed_twice(&mut self, key: &Key, wrong_first: bool) -> bool {
        self.proof_faults.twice = Some((key.clone(), wrong_first));
        self.relist_in_place(key)
    }

    pub fn revert_tuple_once(&mut self, key: &Key, reject: bool) -> bool {
        self.proof_faults.revert = Some((key.clone(), reject));
        self.relist_in_place(key)
    }

    pub fn wrong_version_get_once(&mut self, key: &Key) -> bool {
        if !self.model.objects.contains_key(key) {
            return false;
        }
        self.proof_faults.wrong_version = Some(key.clone());
        true
    }

    #[must_use]
    pub fn lies_told(&self) -> (u64, u64) {
        self.lies_told
    }

    fn tell_lies_once(&mut self, op: &RemoteOp, reply: &mut Reply) {
        let reject = self
            .proof_faults
            .revert
            .as_ref()
            .is_some_and(|(_, reject)| *reject);
        let first_page = matches!(op, RemoteOp::List { after: None, .. });
        let mut dropped_cursor = None;
        let rows: Vec<&mut Listed> = match reply {
            Reply::Listed { items, cursor, .. } if !reject || first_page => {
                dropped_cursor = Some(cursor);
                items.iter_mut().collect()
            }
            Reply::Changes { items, .. } if !reject => items
                .iter_mut()
                .filter_map(|item| match item {
                    Change::Now(row) => Some(row),
                    Change::Gone(_) => None,
                })
                .collect(),
            Reply::Object { version, .. } => {
                if let RemoteOp::Get { key } = op
                    && self.proof_faults.wrong_version.as_ref() == Some(key)
                {
                    *version = Version::new(format!("{}-other", version.as_str()));
                    self.proof_faults.wrong_version = None;
                    self.lies_told.1 += 1;
                }
                return;
            }
            _ => return,
        };
        let Some((key, _)) = self.proof_faults.revert.clone() else {
            return;
        };
        for row in rows {
            if row.key == key
                && let Some(hash) = &mut row.hash
            {
                hash[0] ^= 0x10;
                self.proof_faults.revert = None;
                self.lies_told.0 += 1;
                if reject && let Some(cursor) = dropped_cursor {
                    *cursor = None;
                }
                return;
            }
        }
    }

    pub fn contradict_next_412(&mut self, kind: Contradict) {
        self.proof_faults.contradict.push_back(kind);
    }

    pub fn mint_long_versions(&mut self, prefix: String) {
        self.version_prefix = Some(prefix);
    }

    pub(super) fn tell_proof_lies(&mut self, op: &RemoteOp, reply: &mut Reply) {
        self.tell_lies_once(op, reply);
        match (op, reply) {
            (RemoteOp::Changes { since: Some(_), .. }, Reply::Changes { items, .. }) => {
                for row in std::mem::take(&mut self.proof_faults.replay) {
                    items.push(Change::Now(row));
                }
                self.feed_twice_in(items);
            }
            (RemoteOp::Changes { .. }, Reply::Changes { items, .. }) => self.feed_twice_in(items),
            (
                RemoteOp::Put { key, body, .. } | RemoteOp::HistoryBlobCreate { key, body, .. },
                Reply::Precondition {
                    current: Current::Known(Some(row)),
                },
            ) if key.is_blob() => {
                let Some(kind) = self.proof_faults.contradict.pop_front() else {
                    return;
                };
                match kind {
                    Contradict::Hash => {
                        if let Some(hash) = &mut row.hash {
                            hash[0] ^= 0x40;
                        }
                    }
                    Contradict::Key => {
                        let id = row.key.id();
                        let flip = if id.starts_with('a') { 'b' } else { 'a' };
                        let other = format!("b/{flip}{}", &id[1..]);
                        row.key = Key::parse_remote(&other).unwrap_or_else(|| row.key.clone());
                    }
                    Contradict::Echo => {
                        row.hash = Some(*body.sha256());
                        row.size = body.bytes().len() as u64;
                        row.parts = 1;
                    }
                }
            }
            _ => {}
        }
    }

    fn feed_twice_in(&mut self, items: &mut Vec<Change>) {
        let Some((key, wrong_first)) = &self.proof_faults.twice else {
            return;
        };
        let Some(at) = items
            .iter()
            .position(|item| matches!(item, Change::Now(row) if row.key == *key))
        else {
            return;
        };
        let Change::Now(row) = &items[at] else {
            return;
        };
        let mut wrong = row.clone();
        if let Some(hash) = &mut wrong.hash {
            hash[0] ^= 0x20;
        }
        let at = if *wrong_first { at } else { at + 1 };
        items.insert(at, Change::Now(wrong));
        self.proof_faults.twice = None;
    }
}
