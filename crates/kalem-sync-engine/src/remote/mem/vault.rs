use super::*;

impl Default for VaultModel {
    fn default() -> Self {
        Self::new()
    }
}

impl VaultModel {
    #[must_use]
    pub fn new() -> Self {
        Self {
            objects: BTreeMap::new(),
            prev: BTreeMap::new(),
            log: Vec::new(),
            next_seq: FIRST_SEQ,
            epoch: 0,
        }
    }

    #[cfg(any(test, feature = "sim"))]
    pub(super) fn stored_bytes(&self) -> u64 {
        self.objects
            .values()
            .map(|stored| stored.bytes.len() as u64)
            .sum()
    }

    pub(crate) fn seq(&self) -> u64 {
        self.next_seq
    }

    pub(super) fn listed(key: &Key, stored: &Stored) -> Listed {
        Listed {
            key: key.clone(),
            version: stored.version.clone(),
            size: stored.bytes.len() as u64,
            hash: Some(stored.sha),
            parts: stored.parts,
        }
    }

    pub(super) fn current(&self, key: &Key) -> Current {
        Current::Known(
            self.objects
                .get(key)
                .map(|stored| Self::listed(key, stored)),
        )
    }

    pub(crate) fn check(&self, key: &Key, cond: &Cond) -> Result<(), Current> {
        match cond {
            Cond::IfMatch(wanted) => match self.objects.get(key) {
                Some(stored) if stored.version == *wanted => Ok(()),
                _ => Err(self.current(key)),
            },
            Cond::IfNoneMatchAny => {
                if self.objects.contains_key(key) {
                    Err(self.current(key))
                } else {
                    Ok(())
                }
            }
        }
    }

    pub fn put(
        &mut self,
        key: &Key,
        cond: &Cond,
        version: Version,
        bytes: Vec<u8>,
    ) -> Result<Version, Current> {
        self.commit(key, cond, version, bytes, 1, None)
    }

    pub fn put_multipart(
        &mut self,
        key: &Key,
        cond: &Cond,
        version: Version,
        bytes: Vec<u8>,
        parts: u32,
        hash: [u8; 32],
    ) -> Result<Version, Current> {
        self.commit(key, cond, version, bytes, parts, Some(hash))
    }

    pub(super) fn commit(
        &mut self,
        key: &Key,
        cond: &Cond,
        version: Version,
        bytes: Vec<u8>,
        parts: u32,
        hash: Option<[u8; 32]>,
    ) -> Result<Version, Current> {
        self.check(key, cond)?;
        let seq = self.next_seq;
        self.next_seq += 1;
        if let Some(old) = self.objects.get(key) {
            self.prev.insert(key.clone(), old.clone());
        }
        let sha = hash.unwrap_or_else(|| part_hash(&bytes));
        self.objects.insert(
            key.clone(),
            Stored {
                version: version.clone(),
                sha,
                parts,
                bytes,
                seq,
            },
        );
        self.log.push(LogEntry {
            seq,
            key: key.clone(),
            live: true,
        });
        Ok(version)
    }

    pub fn get(&self, key: &Key) -> Option<(Listed, &[u8])> {
        self.objects.get(key).map(|stored| {
            let listed = Self::listed(key, stored);
            (listed, stored.bytes.as_slice())
        })
    }

    pub(crate) fn server_delete(&mut self, key: &Key) -> bool {
        let Some(removed) = self.objects.remove(key) else {
            return false;
        };
        self.prev.insert(key.clone(), removed);
        let seq = self.next_seq;
        self.next_seq += 1;
        self.log.push(LogEntry {
            seq,
            key: key.clone(),
            live: false,
        });
        true
    }

    pub(crate) fn damage(&mut self, key: &Key) -> bool {
        let Some(stored) = self.objects.get_mut(key) else {
            return false;
        };
        if let Some(first) = stored.bytes.first_mut() {
            *first ^= 1;
        }
        stored.sha = part_hash(&stored.bytes);
        stored.parts = 1;
        true
    }

    pub(crate) fn replace(&mut self, key: &Key, bytes: Vec<u8>) -> bool {
        let Some(stored) = self.objects.get_mut(key) else {
            return false;
        };
        stored.sha = part_hash(&bytes);
        stored.parts = 1;
        stored.bytes = bytes;
        true
    }

    pub fn expire_cursors(&mut self) {
        self.epoch += 1;
    }

    pub fn list(
        &self,
        prefix: Prefix,
        after: Option<&Key>,
        limit: usize,
    ) -> (Vec<Listed>, Option<Key>, Option<Cursor>) {
        self.list_where(prefix, after, limit, None, &|_| false)
    }

    pub(super) fn resolve(&self, key: &Key, cap: u64) -> Option<Listed> {
        if let Some(stored) = self.objects.get(key)
            && stored.seq < cap
        {
            return Some(Self::listed(key, stored));
        }
        if let Some(stored) = self.prev.get(key)
            && stored.seq < cap
        {
            return Some(Self::listed(key, stored));
        }
        None
    }

    pub(crate) fn list_where(
        &self,
        prefix: Prefix,
        after: Option<&Key>,
        limit: usize,
        cap: Option<u64>,
        skip: &dyn Fn(&Key) -> bool,
    ) -> (Vec<Listed>, Option<Key>, Option<Cursor>) {
        let limit = limit.max(1);
        let mut items = Vec::new();
        let mut last: Option<Key> = None;
        let mut exhausted = true;
        let mut keys: BTreeSet<&Key> = self.objects.keys().collect();
        if cap.is_some() {
            keys.extend(self.prev.keys());
        }
        for key in keys {
            if !prefix.matches(key) || skip(key) {
                continue;
            }
            if after.is_some_and(|after| key <= after) {
                continue;
            }
            let Some(listed) = (match cap {
                None => self
                    .objects
                    .get(key)
                    .map(|stored| Self::listed(key, stored)),
                Some(cap) => self.resolve(key, cap),
            }) else {
                continue;
            };
            if items.len() == limit {
                exhausted = false;
                break;
            }
            items.push(listed);
            last = Some(key.clone());
        }
        let next = if exhausted { None } else { last };
        let cursor = if after.is_none() {
            Some(encode_cursor(self.epoch, self.next_seq - 1, 0))
        } else {
            None
        };
        (items, next, cursor)
    }

    pub fn changes(
        &self,
        since: Option<&Cursor>,
        prefix: Prefix,
        limit: usize,
    ) -> Result<(Vec<Change>, Cursor, bool), Fault> {
        self.changes_where(since, prefix, limit, None, &|_| false)
    }

    pub(crate) fn changes_where(
        &self,
        since: Option<&Cursor>,
        prefix: Prefix,
        limit: usize,
        cap: Option<u64>,
        skip: &dyn Fn(&Key) -> bool,
    ) -> Result<(Vec<Change>, Cursor, bool), Fault> {
        let (epoch, seq, _taken) = match since {
            None => (self.epoch, 0, 0),
            Some(cursor) => decode_cursor(cursor).ok_or(Fault::CursorExpired)?,
        };
        if epoch != self.epoch {
            return Err(Fault::CursorExpired);
        }
        let mut latest: BTreeMap<&Key, &LogEntry> = BTreeMap::new();
        for entry in &self.log {
            if entry.seq <= seq || cap.is_some_and(|cap| entry.seq >= cap) {
                continue;
            }
            if !prefix.matches(&entry.key) || skip(&entry.key) {
                continue;
            }
            latest.insert(&entry.key, entry);
        }
        let mut ordered: Vec<&LogEntry> = latest.into_values().collect();
        ordered.sort_by_key(|entry| entry.seq);
        let mut items = Vec::new();
        let mut examined = seq;
        for entry in ordered.iter().take(limit) {
            examined = examined.max(entry.seq);
            if entry.live {
                let shown = match cap {
                    None => self
                        .objects
                        .get(&entry.key)
                        .map(|stored| Self::listed(&entry.key, stored)),
                    Some(cap) => self.resolve(&entry.key, cap),
                };
                if let Some(listed) = shown {
                    items.push(Change::Now(listed));
                }
            } else {
                items.push(Change::Gone(entry.key.clone()));
            }
        }
        if limit == 0
            && examined == seq
            && let Some(first) = ordered.first()
        {
            examined = first.seq;
        }
        let more = ordered.iter().any(|entry| entry.seq > examined);
        Ok((items, encode_cursor(epoch, examined, 0), more))
    }
}

fn encode_cursor(epoch: u64, seq: u64, taken: usize) -> Cursor {
    Cursor::new(format!("v1.{epoch}.{seq}.{taken}"))
}
