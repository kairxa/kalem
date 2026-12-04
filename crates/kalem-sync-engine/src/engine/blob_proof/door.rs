use super::super::*;
use super::Statement;

enum PageEntry<'a> {
    Row(&'a remote::Listed),
    Gone(&'a Key),
}

impl Engine {
    pub(in crate::engine) fn observe_reply(
        &mut self,
        out: &Outstanding,
        result: &Result<Reply, Fault>,
    ) {
        match (out, result) {
            (Outstanding::List, Ok(Reply::Listed { items, .. })) => {
                self.observe_page(items.iter().map(PageEntry::Row));
            }
            (Outstanding::Changes, Ok(Reply::Changes { items, .. })) => {
                self.observe_page(items.iter().map(|entry| match entry {
                    remote::Change::Now(listed) => PageEntry::Row(listed),
                    remote::Change::Gone(key) => PageEntry::Gone(key),
                }));
            }
            (Outstanding::Get(slot), _) => {
                let key = match slot {
                    GetSlot::VerifyBlob => self.sending_blob_key(),
                    GetSlot::Blob { meta, .. } => {
                        meta.blob.as_ref().and_then(|blob| blob_key(&blob.id))
                    }
                    GetSlot::Fetch(key) | GetSlot::Confirm(key) => Some(key.clone()),
                    GetSlot::After412 => None,
                };
                self.observe_get_reply(key.as_ref(), result);
            }
            (
                Outstanding::HistoryWrite(RemoteOp::Get { key })
                | Outstanding::HistoryGet(RemoteOp::Get { key }),
                _,
            ) => self.observe_get_reply(Some(key), result),
            (
                Outstanding::Put {
                    slot: PutSlot::Blob,
                    ..
                },
                Ok(Reply::Precondition {
                    current: Current::Known(Some(row)),
                }),
            ) => {
                if let Some(bid) = self
                    .sending
                    .as_ref()
                    .filter(|sending| sending.epoch.is_some())
                    .and_then(|sending| sending.blob_bid.clone())
                {
                    self.observe_412(&bid, row);
                }
            }
            (
                Outstanding::HistoryWrite(RemoteOp::HistoryBlobCreate { key, .. }),
                Ok(Reply::Precondition {
                    current: Current::Known(Some(row)),
                }),
            ) => self.observe_412(key.id(), row),
            (
                Outstanding::List
                | Outstanding::Changes
                | Outstanding::HistoryGet(_)
                | Outstanding::HistoryWrite(_)
                | Outstanding::Put { .. }
                | Outstanding::EpochCleanup
                | Outstanding::Scan
                | Outstanding::ReadAll
                | Outstanding::ReadPush
                | Outstanding::StageFirstSync { .. }
                | Outstanding::CleanFirstSync(_)
                | Outstanding::ReadCycle
                | Outstanding::Apply
                | Outstanding::HistoryLocal(_)
                | Outstanding::Persist(_),
                _,
            ) => {}
        }
    }

    fn observe_page<'a>(&mut self, entries: impl Iterator<Item = PageEntry<'a>>) {
        let fetch = self.fetch.as_ref();
        let mut page: BTreeMap<&Key, Option<RowVer>> = BTreeMap::new();
        let mut disputed: BTreeSet<&Key> = BTreeSet::new();
        let mut statements = Vec::new();
        for entry in entries {
            match entry {
                PageEntry::Row(row) if row.key.is_blob() => {
                    let key = &row.key;
                    if let Some(hash) = row.hash {
                        statements.push((
                            key.clone(),
                            Statement::Contradicts(row.version.clone(), hash),
                        ));
                    }
                    let prior = match page.get(key) {
                        Some(prior) => prior.as_ref(),
                        None => fetch.and_then(|fetch| fetch.blob_rows.get(key)),
                    };
                    let known = disputed.contains(key)
                        || fetch.is_some_and(|fetch| fetch.blob_disputed.contains(key));
                    if !known
                        && prior.is_some_and(|prior| {
                            FetchState::second_row(prior, &row.version, row.hash)
                        })
                    {
                        disputed.insert(key);
                        statements.push((key.clone(), Statement::TwoRows));
                    }
                    page.insert(key, Some(RowVer::of(row)));
                }
                PageEntry::Gone(key) if key.is_blob() => {
                    statements.push((key.clone(), Statement::Gone));
                    page.insert(key, None);
                }
                PageEntry::Row(_) | PageEntry::Gone(_) => {}
            }
        }
        for (key, statement) in statements {
            self.observe_blob(key.id(), statement);
        }
    }
}
