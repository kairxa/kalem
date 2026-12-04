use super::*;

impl Engine {
    pub(in crate::engine) fn row_ranges(&self, key: &Key) -> bool {
        self.range_forced.contains(key)
            || self
                .fetch
                .as_ref()
                .and_then(|fetch| fetch.rows.get(key))
                .is_some_and(|row| row.parts > 1)
    }

    pub(in crate::engine) fn blob_ranges(&self, key: &Key) -> bool {
        self.range_forced.contains(key)
    }

    pub(in crate::engine) fn range_op(&mut self, key: &Key) -> RemoteOp {
        let fresh = self.range.as_ref().is_none_or(|range| range.key != *key);
        if fresh {
            self.range = Some(RangeProgress {
                key: key.clone(),
                first: None,
                buf: Vec::new(),
            });
        }
        self.reemit_range(key).expect("progress just started")
    }

    pub(in crate::engine) fn reemit_range(&self, key: &Key) -> Option<RemoteOp> {
        let range = self.range.as_ref().filter(|range| range.key == *key)?;
        let start = range.buf.len() as u64;
        let mut end = start.saturating_add(self.caps.part_size).saturating_sub(1);
        if let Some(first) = range.first.as_ref() {
            end = end.min(first.total.saturating_sub(1));
        }
        Some(RemoteOp::GetRange {
            key: key.clone(),
            start,
            end,
        })
    }

    pub(in crate::engine) fn accumulate_range(
        &mut self,
        key: &Key,
        version: Version,
        total: u64,
        parts: u32,
        hash: [u8; 32],
        body: &[u8],
    ) -> RangeStep {
        if self.range.as_ref().is_none_or(|range| range.key != *key) {
            return self.restart_range(key);
        }
        let progress = self.range.as_ref().filter(|range| range.key == *key);
        let start = progress.map_or(0, |range| range.buf.len() as u64);
        let first = progress.and_then(|range| range.first.clone());
        let tail = total.saturating_sub(start);
        let want = self.caps.part_size.min(tail);
        let spanned = total > start && parts > 0 && body.len() as u64 == want;
        let enveloped = match first {
            None => true,
            Some(first) => {
                first.version == version
                    && first.total == total
                    && first.parts == parts
                    && first.hash == hash
            }
        };
        if !spanned || !enveloped {
            return self.restart_range(key);
        }
        let range = self.range.as_mut().expect("progress for the key");
        range.buf.extend_from_slice(body);
        if range.buf.len() as u64 != total {
            if range.first.is_none() {
                range.first = Some(RangeFirst {
                    version,
                    total,
                    parts,
                    hash,
                });
            }
            return RangeStep::More;
        }
        let verified = if parts == 1 {
            part_hash(&range.buf) == hash
        } else {
            parts as u64 == total.div_ceil(self.caps.part_size)
                && slice_parts(
                    &range.buf,
                    usize::try_from(self.caps.part_size).unwrap_or(usize::MAX),
                )
                .as_deref()
                .and_then(parts_hash)
                .is_some_and(|assembled| assembled == hash)
        };
        if !verified {
            return self.restart_range(key);
        }
        let version = range
            .first
            .as_ref()
            .map(|first| first.version.clone())
            .unwrap_or(version);
        let bytes = std::mem::take(&mut range.buf);
        self.range = None;
        RangeStep::Done {
            version,
            bytes,
            hash,
        }
    }

    pub(in crate::engine) fn restart_range(&mut self, key: &Key) -> RangeStep {
        self.range = None;
        if self.range_restarted.insert(key.clone()) {
            RangeStep::Restart
        } else {
            RangeStep::Wait
        }
    }
}
