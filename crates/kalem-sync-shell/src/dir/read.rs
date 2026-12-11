use kalem_sync_engine::remote::{Change, Listed, Prefix};

use super::*;

impl DirRemote {
    fn listed(&self, key: &Key, entry: &ObjectEntry) -> Listed {
        Listed {
            key: key.clone(),
            version: Version::new(entry.v.clone()),
            size: entry.size,
            hash: match self.dialect {
                Dialect::Hosted => Some(entry.sha),
                Dialect::ListOnly => None,
            },
            parts: entry.parts,
        }
    }

    pub(super) fn list(&self, index: &Index, prefix: Prefix, after: Option<&Key>) -> Reply {
        let limit = index.page_len.max(1);
        let mut items = Vec::new();
        let mut last: Option<Key> = None;
        let mut exhausted = true;
        for (name, entry) in &index.objects {
            let key = must_parse(name);
            if !prefix.matches(&key) {
                continue;
            }
            if after.is_some_and(|after| key <= *after) {
                continue;
            }
            if items.len() == limit {
                exhausted = false;
                break;
            }
            items.push(self.listed(&key, entry));
            last = Some(key);
        }
        Reply::Listed {
            items,
            next: if exhausted { None } else { last },
            cursor: if after.is_none() {
                let from = index.next_seq - 1;
                let epoch = index.epoch;
                Some(Cursor::new(format!("v1.{epoch}.{from}.0")))
            } else {
                None
            },
        }
    }

    pub(super) fn changes(
        &self,
        index: &Index,
        since: Option<&Cursor>,
        prefix: Prefix,
    ) -> Result<Reply, Fault> {
        if self.dialect == Dialect::ListOnly {
            return Err(Fault::Refused(501));
        }
        let (epoch, seq) = match since {
            None => (index.epoch, 0),
            Some(cursor) => decode_cursor(cursor).ok_or(Fault::CursorExpired)?,
        };
        if epoch != index.epoch {
            return Err(Fault::CursorExpired);
        }
        let mut latest: BTreeMap<&str, &LogEntry> = BTreeMap::new();
        for entry in &index.log {
            if entry.seq <= seq {
                continue;
            }
            if !prefix.matches(&must_parse(&entry.key)) {
                continue;
            }
            latest.insert(entry.key.as_str(), entry);
        }
        let mut ordered: Vec<&&LogEntry> = latest.values().collect();
        ordered.sort_by_key(|entry| entry.seq);
        let mut items = Vec::new();
        let mut examined = seq;
        for entry in ordered.iter().take(index.page_len) {
            examined = examined.max(entry.seq);
            if entry.live {
                let key = must_parse(&entry.key);
                if let Some(stored) = index.objects.get(entry.key.as_str()) {
                    items.push(Change::Now(self.listed(&key, stored)));
                }
            } else {
                items.push(Change::Gone(must_parse(&entry.key)));
            }
        }
        if index.page_len == 0
            && examined == seq
            && let Some(first) = ordered.first()
        {
            examined = first.seq;
        }
        let more = ordered.iter().any(|entry| entry.seq > examined);
        Ok(Reply::Changes {
            items,
            cursor: Cursor::new(format!("v1.{epoch}.{examined}.0")),
            more,
        })
    }

    pub(super) fn get(&self, index: &Index, key: &Key) -> Result<Reply, Fault> {
        let entry = index.objects.get(key.as_str()).ok_or(Fault::NotFound)?;
        let bytes = fs::read(self.object_path(key))
            .expect("dir-remote: an object its index names is missing");
        Ok(Reply::Object {
            version: Version::new(entry.v.clone()),
            parts: entry.parts,
            body: Body::inline(bytes),
        })
    }

    pub(super) fn get_range(
        &self,
        index: &Index,
        key: &Key,
        start: u64,
        end: u64,
    ) -> Result<Reply, Fault> {
        let entry = index.objects.get(key.as_str()).ok_or(Fault::NotFound)?;
        let bytes = fs::read(self.object_path(key))
            .expect("dir-remote: an object its index names is missing");
        let size = bytes.len() as u64;
        if start >= size {
            return Err(Fault::NoResend {
                status: 416,
                max: None,
            });
        }
        let end = end.min(size - 1);
        let body = bytes[start as usize..=end as usize].to_vec();
        Ok(Reply::Range {
            version: Version::new(entry.v.clone()),
            total: size,
            parts: entry.parts,
            hash: entry.sha,
            body: Body::inline(body),
        })
    }

    pub(super) fn current(&self, index: &Index, key: &Key) -> Current {
        match self.dialect {
            Dialect::Hosted => Current::Known(
                index
                    .objects
                    .get(key.as_str())
                    .map(|entry| self.listed(key, entry)),
            ),
            Dialect::ListOnly => Current::Unknown,
        }
    }
}
