use super::*;

impl HistoryProof {
    fn list_page(
        &mut self,
        dev: usize,
        (session, epoch): (u64, Option<String>),
        first: bool,
        shown: Vec<String>,
        gone: Vec<String>,
        last: bool,
    ) {
        if first {
            self.listing[dev] = Some((session, BTreeSet::new()));
        }
        let Some((_, seen)) = self.listing[dev].as_mut().filter(|(s, _)| *s == session) else {
            return;
        };
        seen.extend(shown);
        for bid in gone {
            seen.remove(&bid);
        }
        if !last {
            return;
        }
        let Some((_, seen)) = self.listing[dev].take() else {
            return;
        };
        let mut latest: BTreeMap<&str, bool> = BTreeMap::new();
        for said in &self.evidence.stated {
            if said.dev == dev && said.session == session && said.epoch == epoch {
                latest.insert(said.bid.as_str(), said.tuple.is_some());
            }
        }
        let omitted: Vec<String> = latest
            .into_iter()
            .filter(|(bid, stated)| *stated && !seen.contains(*bid))
            .map(|(bid, _)| bid.to_owned())
            .collect();
        for bid in omitted {
            self.seq += 1;
            self.evidence.stated.push(Stated {
                dev,
                bid,
                tuple: None,
                session,
                epoch: epoch.clone(),
                seq: self.seq,
            });
        }
        self.seq += 1;
        self.evidence.anchors.push(AnchorSeen {
            dev,
            session,
            epoch,
            seq: self.seq,
            shown: seen,
        });
    }
}

pub(super) type RangeParts = ((String, u64), BTreeMap<u64, Vec<u8>>);

pub(super) type TrueObject = Option<(Version, [u8; 32])>;

pub(super) struct PendingDelayedAppend {
    dev: usize,
    op: usize,
    session: u64,
    epoch: Option<String>,
    at: u64,
    seq: u64,
    skew: i64,
    dev_wall: u64,
    min_wall_skew: i64,
    max_skew: i64,
    staged: Option<StagedOrigin>,
}

type ListedPage = (bool, Vec<String>, Vec<String>, bool);

type MaterializedAppend = (
    BTreeSet<String>,
    Option<[u8; 16]>,
    Option<([u8; 32], u64)>,
    Option<&'static str>,
);

#[derive(Default)]
pub(super) struct InFlight {
    dev: usize,
    stated: Vec<Stated>,
    truth: Vec<TrueBytes>,
    reads: u64,
    echoed: Option<String>,
    misversioned: Option<String>,
    lost: Option<(u64, [u8; 32])>,
    listed: Option<ListedPage>,
    listing_seen: Option<ListingSeen>,
    read_event: Option<ReadEvent>,
    range: Option<RangeSpan>,
    session: u64,
    epoch: Option<String>,
    swapped: Option<String>,
}

type RangeSpan = (Key, (String, u64, u32, [u8; 32]), u64, Vec<u8>);

struct Stamper {
    dev: usize,
    session: u64,
    epoch: Option<String>,
    skew: i64,
    dev_wall: u64,
    wall_skew: i64,
    now: u64,
    seq: u64,
}

impl Stamper {
    fn next(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    fn said(&mut self, bid: &str, tuple: Option<(String, [u8; 32])>) -> Stated {
        Stated {
            dev: self.dev,
            bid: bid.to_owned(),
            tuple,
            session: self.session,
            epoch: self.epoch.clone(),
            seq: self.next(),
        }
    }

    fn bytes(&mut self, bid: &str, tuple: (String, [u8; 32])) -> TrueBytes {
        self.truth(bid, tuple, Truth::Held)
    }

    fn truth(&mut self, bid: &str, (version, hash): (String, [u8; 32]), kind: Truth) -> TrueBytes {
        TrueBytes {
            dev: self.dev,
            bid: bid.to_owned(),
            version,
            hash,
            session: self.session,
            skew: self.skew,
            dev_wall: self.dev_wall,
            wall_skew: self.wall_skew,
            at: self.now,
            seq: self.next(),
            kind,
        }
    }
}

type Descriptor = ([u8; 32], u64, u32);

fn sent_of(op: &RemoteOp) -> Option<(&Key, Descriptor)> {
    match op {
        RemoteOp::Put { key, body, .. } | RemoteOp::HistoryBlobCreate { key, body, .. } => {
            Some((key, (*body.sha256(), body.bytes().len() as u64, 1)))
        }
        _ => None,
    }
}

fn opens(keys: &crate::vault::VaultKeys, key: &Key, bytes: &[u8]) -> bool {
    let ctx = Context::new("blob", &keys.rpid, key.as_str());
    history::decode_blob(bytes, keys.content.expose(), &ctx).is_ok()
}

fn materialize(
    chains: &mut BTreeMap<(String, u64), history::Checkpoint>,
    decoded: Result<history::Decoded, history::Fault>,
) -> MaterializedAppend {
    let Some((decoded, place)) = decoded
        .ok()
        .and_then(|decoded| decoded.place().map(|place| (decoded, place)))
    else {
        return (BTreeSet::new(), None, None, Some("undecodable"));
    };
    let pub_id = decoded.pub_id();
    let marker = decoded.archive_marker();
    let base = decoded
        .parent()
        .filter(|_| !decoded.is_full())
        .and_then(|parent| chains.get(&(place.0.clone(), parent)));
    match decoded.checkpoint(base) {
        Ok(cut) => {
            let named = cut.blobs();
            chains.insert(place, cut);
            (named, pub_id, marker, None)
        }
        Err(history::Fault::MissingBase) => (
            BTreeSet::new(),
            pub_id,
            marker,
            Some("a delta whose base was never stored"),
        ),
        Err(_) => (BTreeSet::new(), pub_id, marker, Some("undecodable")),
    }
}

impl World {
    pub(in crate::sim::world) fn history_proof_before(&mut self, dev: usize, op: &RemoteOp) {
        if self.history_proof.is_none() {
            return;
        }
        self.record_skew_bounds(dev);
        let sent_wall = self.dev_wall(dev).unix_ms();
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        state.sent_at = self.now;
        state.sent_wall = sent_wall;
        state.sent_epoch = state.device_epoch[dev].clone();
        if matches!(op, RemoteOp::HistoryAppend { .. }) {
            state.seq += 1;
            state.sent_seq = state.seq;
            state.sent_staged = state.active_staged[dev].clone();
        } else {
            state.sent_staged = None;
        }
        let create = match op {
            RemoteOp::HistoryBlobCreate { .. } => Some(true),
            RemoteOp::Get { key } if key.is_blob() => Some(false),
            _ => None,
        };
        if let Some(create) = create {
            state.evidence.blob_requests.push(BlobRequest {
                dev,
                op: self.op,
                create,
            });
        }
        state.before = match op {
            RemoteOp::Put { key, .. } | RemoteOp::HistoryBlobCreate { key, .. } => {
                Some((key.clone(), self.remote.true_tuple(key)))
            }
            RemoteOp::HistoryAppend { key, .. } => Key::parse_remote(&key.wire_key())
                .map(|wire| (wire.clone(), self.remote.true_tuple(&wire))),
            _ => None,
        };
    }

    pub(in crate::sim::world) fn drain_delayed_history_commits(&mut self) -> BTreeSet<Key> {
        let mut drained = BTreeSet::new();
        let landed = self.remote.take_landed_delayed_history();
        if landed.is_empty() {
            return drained;
        }
        let Some(state) = self.history_proof.as_mut() else {
            return drained;
        };
        for commit in landed {
            let Some(meta) = state.pending_delayed.remove(&commit.id) else {
                debug_assert!(
                    false,
                    "delayed HistoryAppend {} landed with no send-time record",
                    commit.id
                );
                continue;
            };
            if let Some(wire) = Key::parse_remote(&commit.key.wire_key()) {
                drained.insert(wire);
            }
            let ctx = Context::new("hist", &self.keys.rpid, &commit.key.wire_key());
            let decoded = history::decode(&commit.bytes, self.keys.content.expose(), &ctx);
            let (named, pub_id, marker, broken) = materialize(&mut state.chains, decoded);
            state.evidence.counts.appends += 1;
            state.evidence.counts.late_commits += 1;
            state.evidence.appends.push(AppendSeen {
                dev: meta.dev,
                op: meta.op,
                session: meta.session,
                epoch: meta.epoch,
                at: meta.at,
                seq: meta.seq,
                skew: meta.skew,
                dev_wall: meta.dev_wall,
                min_wall_skew: meta.min_wall_skew,
                max_skew: meta.max_skew,
                staged: meta.staged,
                pub_id,
                marker,
                named,
                broken,
            });
        }
        drained
    }

    fn record_pending_delayed_history(&mut self, id: u64, dev: usize) {
        let epoch = self.remote.proof_epoch().map(|e| e.as_str().to_owned());
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        let meta = PendingDelayedAppend {
            dev,
            op: self.op,
            session: state.sessions[dev],
            epoch,
            at: state.sent_at,
            seq: state.sent_seq,
            skew: state.skew[dev],
            dev_wall: state.sent_wall,
            min_wall_skew: state.min_wall_skew[dev],
            max_skew: state.max_skew[dev],
            staged: state.sent_staged.take(),
        };
        state.pending_delayed.insert(id, meta);
    }

    pub(in crate::sim::world) fn history_proof_after(
        &mut self,
        dev: usize,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
    ) {
        self.drop_with_receipt(op, result);
        let drained_history = self.drain_delayed_history_commits();
        if let Some(id) = self.remote.take_delayed_history_id() {
            self.record_pending_delayed_history(id, dev);
        }
        if self.history_proof.is_none() {
            return;
        }
        self.record_skew_bounds(dev);
        let dev_wall = self.dev_wall(dev).unix_ms();
        let wall_skew = self.dev_wall_skew(dev);
        let Some(state) = self.history_proof.as_ref() else {
            return;
        };
        let mut stamp = Stamper {
            dev,
            session: state.sessions[dev],
            epoch: self.remote.proof_epoch().map(|e| e.as_str().to_owned()),
            skew: state.skew[dev],
            dev_wall,
            wall_skew,
            now: self.now,
            seq: state.seq,
        };
        let mut reply = self.reply_records(op, result, &mut stamp);
        let (written, append) = self.stored_records(op, &drained_history, &mut stamp);
        let written = written.or_else(|| self.uploaded(op, result, &mut stamp));
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        state.seq = stamp.seq;
        if matches!(op, RemoteOp::HistoryBlobCreate { .. }) && written.is_some() {
            state.evidence.counts.blob_creates += 1;
        }
        state.evidence.truth.extend(written);
        if let Some(append) = append {
            state.evidence.counts.appends += 1;
            state.evidence.appends.push(append);
        }
        let rejected = self.hosted && matches!(result, Ok(Reply::Listed { cursor: None, .. }));
        let no_answer = matches!(
            result,
            Err(Fault::Budget { .. }
                | Fault::Lost
                | Fault::Cancelled
                | Fault::Edge
                | Fault::UnusableResponse)
        );
        if let RemoteOp::List { after: None, .. } = op
            && !no_answer
            && !rejected
        {
            reply.listing_seen = Some(ListingSeen {
                dev,
                session: stamp.session,
                epoch: stamp.epoch,
                op: self.op,
                mismatch_relist: false,
            });
        }
        state.reply = reply;
    }

    fn drop_with_receipt(&mut self, op: &RemoteOp, result: &Result<Reply, Fault>) {
        let Some(state) = self.history_proof.as_mut().filter(|state| state.drop_next) else {
            return;
        };
        let (RemoteOp::Put { key, .. } | RemoteOp::HistoryBlobCreate { key, .. }) = op else {
            return;
        };
        if key.is_blob()
            && matches!(result, Ok(Reply::Stored { .. }))
            && self.remote.delete_silently(key, false)
        {
            state.drop_next = false;
            state.evidence.counts.dropped += 1;
        }
    }

    fn record_view_reply(
        &self,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
        flight: &mut InFlight,
        stamp: &mut Stamper,
    ) -> bool {
        let row = |flight: &mut InFlight, row: &crate::remote::Listed, stamp: &mut Stamper| {
            if let (true, Some(hash)) = (row.key.is_blob(), row.hash) {
                let tuple = (row.version.as_str().to_owned(), hash);
                flight.stated.push(stamp.said(row.key.id(), Some(tuple)));
            }
        };
        match result {
            Ok(Reply::Listed {
                items,
                next,
                cursor,
            }) => {
                for item in items {
                    row(flight, item, stamp);
                }
                if let RemoteOp::List { after, .. } = op
                    && !(self.hosted && after.is_none() && cursor.is_none())
                {
                    let shown = items
                        .iter()
                        .filter(|item| item.key.is_blob())
                        .map(|item| item.key.id().to_owned())
                        .collect();
                    flight.listed = Some((after.is_none(), shown, Vec::new(), next.is_none()));
                    let rows = items
                        .iter()
                        .filter(|item| item.key.is_file() || item.key.is_blob())
                        .map(|item| (item.key.clone(), item.version.clone()))
                        .collect();
                    flight.read_event = Some(ReadEvent::Page {
                        starts_complete: after.is_none(),
                        ends_complete: next.is_none(),
                        rows,
                        gone: Vec::new(),
                    });
                }
                true
            }
            Ok(Reply::Changes { items, more, .. }) => {
                let mut shown = Vec::new();
                let mut gone = Vec::new();
                let mut page_rows = Vec::new();
                let mut page_gone = Vec::new();
                for item in items {
                    match item {
                        Change::Now(listed) => {
                            row(flight, listed, stamp);
                            if listed.key.is_blob() && listed.hash.is_some() {
                                shown.push(listed.key.id().to_owned());
                            }
                            if listed.key.is_file() || listed.key.is_blob() {
                                page_rows.push((listed.key.clone(), listed.version.clone()));
                            }
                        }
                        Change::Gone(key) => {
                            if key.is_blob() {
                                flight.stated.push(stamp.said(key.id(), None));
                                gone.push(key.id().to_owned());
                            }
                            if key.is_file() || key.is_blob() {
                                page_gone.push(key.clone());
                            }
                        }
                    }
                }
                if let RemoteOp::Changes { since, .. } = op {
                    flight.listed = Some((since.is_none(), shown, gone, !*more));
                    flight.read_event = Some(ReadEvent::Page {
                        starts_complete: since.is_none(),
                        ends_complete: !*more,
                        rows: page_rows,
                        gone: page_gone,
                    });
                }
                true
            }
            _ => false,
        }
    }

    fn reply_records(
        &self,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
        stamp: &mut Stamper,
    ) -> InFlight {
        let mut flight = InFlight {
            dev: stamp.dev,
            session: stamp.session,
            epoch: stamp.epoch.clone(),
            ..InFlight::default()
        };
        if self.record_view_reply(op, result, &mut flight, stamp) {
            return flight;
        }
        let row = |flight: &mut InFlight, row: &crate::remote::Listed, stamp: &mut Stamper| {
            if let (true, Some(hash)) = (row.key.is_blob(), row.hash) {
                let tuple = (row.version.as_str().to_owned(), hash);
                flight.stated.push(stamp.said(row.key.id(), Some(tuple)));
            }
        };
        match result {
            Ok(Reply::Object {
                version,
                body,
                parts,
            }) => {
                if let RemoteOp::Get { key } = op {
                    if key.is_file() || key.is_blob() {
                        flight.read_event = Some(ReadEvent::Read {
                            key: key.clone(),
                            served: Some(version.clone()),
                        });
                    }
                    if key.is_blob() {
                        let hash =
                            protocol_hash(body.bytes(), *parts, self.remote.proof_part_size());
                        let tuple = (version.as_str().to_owned(), hash);
                        flight
                            .stated
                            .push(stamp.said(key.id(), Some(tuple.clone())));
                        if self.opens(key, body.bytes()) {
                            flight.truth.push(stamp.bytes(key.id(), tuple));
                        }
                        flight.reads += 1;
                        flight.swapped =
                            self.remote.bytes_swapped(key).then(|| key.id().to_owned());
                    }
                }
            }
            Ok(Reply::Range {
                version,
                total,
                parts,
                hash,
                body,
            }) => {
                if let RemoteOp::GetRange { key, start, .. } = op {
                    if key.is_file() || key.is_blob() {
                        flight.read_event = Some(ReadEvent::Read {
                            key: key.clone(),
                            served: Some(version.clone()),
                        });
                    }
                    if key.is_blob() {
                        let whole = (version.as_str().to_owned(), *total, *parts, *hash);
                        flight.range = Some((key.clone(), whole, *start, body.bytes().to_vec()));
                        flight.swapped =
                            self.remote.bytes_swapped(key).then(|| key.id().to_owned());
                    }
                }
            }
            Ok(Reply::Stored {
                version: Some(version),
                receipt: Some(receipt),
            }) if receipt.key.is_blob()
                && sent_of(op).is_some_and(|(key, sent)| receipt.states(key, sent)) =>
            {
                let tuple = (version.as_str().to_owned(), receipt.hash);
                flight
                    .stated
                    .push(stamp.said(receipt.key.id(), Some(tuple.clone())));
                flight
                    .truth
                    .push(stamp.truth(receipt.key.id(), tuple, Truth::Acknowledged));
                if self
                    .remote
                    .true_tuple(&receipt.key)
                    .is_some_and(|(held, hash)| held != *version && hash == receipt.hash)
                {
                    flight.misversioned = Some(receipt.key.id().to_owned());
                }
            }
            Ok(Reply::Stored {
                receipt: Some(receipt),
                ..
            }) if !sent_of(op).is_some_and(|(key, sent)| receipt.states(key, sent)) => {
                if let Some((key, (sent, _, _))) = sent_of(op)
                    && key.is_blob()
                {
                    flight.lost = Some((stamp.session, sent));
                }
            }
            Err(Fault::NotFound) => {
                if let RemoteOp::Get { key } | RemoteOp::GetRange { key, .. } = op {
                    if key.is_file() || key.is_blob() {
                        flight.read_event = Some(ReadEvent::Read {
                            key: key.clone(),
                            served: None,
                        });
                    }
                    if key.is_blob() {
                        flight.stated.push(stamp.said(key.id(), None));
                    }
                }
            }
            Err(Fault::Lost | Fault::Cancelled | Fault::Edge | Fault::UnusableResponse) => {
                if let Some((key, (sent, _, _))) = sent_of(op)
                    && key.is_blob()
                {
                    flight.lost = Some((stamp.session, sent));
                }
            }
            Ok(Reply::Precondition {
                current: Current::Known(Some(listed)),
            }) if listed.key.is_blob() => {
                row(&mut flight, listed, stamp);
                let Some((key, (sent, _, _))) = sent_of(op) else {
                    return flight;
                };
                let held = self.remote.true_tuple(key);
                let after_lost = self.history_proof.as_ref().is_some_and(|state| {
                    state.lost_seals.contains(&(stamp.dev, stamp.session, sent))
                });
                if listed.key == *key
                    && listed.hash == Some(sent)
                    && after_lost
                    && held.as_ref().is_some_and(|(_, held)| *held != sent)
                {
                    flight.echoed = Some(key.id().to_owned());
                    let tuple = (listed.version.as_str().to_owned(), sent);
                    flight
                        .truth
                        .push(stamp.truth(key.id(), tuple, Truth::Echoed));
                }
                if let Some((version, hash)) = held.filter(|(_, held)| *held == sent) {
                    flight
                        .truth
                        .push(stamp.bytes(key.id(), (version.as_str().to_owned(), hash)));
                }
            }
            _ => {}
        }
        flight
    }

    fn uploaded(
        &self,
        op: &RemoteOp,
        result: &Result<Reply, Fault>,
        stamp: &mut Stamper,
    ) -> Option<TrueBytes> {
        let (
            RemoteOp::UploadComplete { .. },
            Ok(Reply::Stored {
                receipt: Some(receipt),
                ..
            }),
        ) = (op, result)
        else {
            return None;
        };
        let (version, hash) = self.remote.true_tuple(&receipt.key)?;
        (receipt.key.is_blob() && hash == receipt.hash)
            .then(|| stamp.bytes(receipt.key.id(), (version.as_str().to_owned(), hash)))
    }

    fn stored_records(
        &mut self,
        op: &RemoteOp,
        drained_history: &BTreeSet<Key>,
        stamp: &mut Stamper,
    ) -> (Option<TrueBytes>, Option<AppendSeen>) {
        let Some(state) = self.history_proof.as_mut() else {
            return (None, None);
        };
        let sent_at = state.sent_at;
        let sent_wall = state.sent_wall;
        let sent_seq = state.sent_seq;
        let staged = state.sent_staged.take();
        let min_wall_skew = state.min_wall_skew[stamp.dev];
        let max_skew = state.max_skew[stamp.dev];
        let Some((key, before)) = state.before.take() else {
            return (None, None);
        };
        if drained_history.contains(&key) {
            return (None, None);
        }
        let Some((version, hash)) = self.remote.true_tuple(&key) else {
            return (None, None);
        };
        let sent = match op {
            RemoteOp::Put { body, .. }
            | RemoteOp::HistoryBlobCreate { body, .. }
            | RemoteOp::HistoryAppend { body, .. } => *body.sha256(),
            _ => return (None, None),
        };
        if before == Some((version.clone(), hash)) || hash != sent {
            return (None, None);
        }
        if key.is_blob() {
            let bytes = stamp.bytes(key.id(), (version.as_str().to_owned(), hash));
            return (Some(bytes), None);
        }
        let RemoteOp::HistoryAppend { key: at, body, .. } = op else {
            return (None, None);
        };
        let ctx = Context::new("hist", &self.keys.rpid, &at.wire_key());
        let decoded = history::decode(body.bytes(), self.keys.content.expose(), &ctx);
        let (named, pub_id, marker, broken) = materialize(&mut state.chains, decoded);
        let append = AppendSeen {
            dev: stamp.dev,
            op: self.op,
            session: stamp.session,
            epoch: stamp.epoch.clone(),
            at: sent_at,
            seq: sent_seq,
            skew: stamp.skew,
            dev_wall: sent_wall,
            min_wall_skew,
            max_skew,
            staged,
            pub_id,
            marker,
            named,
            broken,
        };
        (None, Some(append))
    }

    pub(in crate::sim::world) fn history_proof_landed(&mut self, landed: bool) {
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        let flight = std::mem::take(&mut state.reply);
        if !landed {
            if let Some(mut seen) = flight.listing_seen {
                if let Some(prior) = state
                    .sent_epoch
                    .as_ref()
                    .filter(|p| Some(*p) != seen.epoch.as_ref())
                {
                    seen.epoch = Some(prior.clone());
                }
                state.mismatches[seen.dev].claim_mismatch_relist(&mut seen);
                state.evidence.listings.push(seen);
            }
            if flight.listed.is_some() {
                state.listing[flight.dev] = None;
            }
            if matches!(flight.read_event, Some(ReadEvent::Page { .. })) {
                state.mismatches[flight.dev].abort_complete();
            }
            return;
        }
        let dev = flight.dev;
        if let Some(mut seen) = flight.listing_seen {
            state.mismatches[dev].claim_mismatch_relist(&mut seen);
            state.evidence.listings.push(seen);
        }
        if let Some(event) = flight.read_event {
            state.mismatches[dev].observe(flight.session, &flight.epoch, event);
        }
        if flight.epoch.is_some() {
            state.device_epoch[dev].clone_from(&flight.epoch);
        }
        state.evidence.stated.extend(flight.stated);
        state.evidence.truth.extend(flight.truth);
        state.evidence.counts.blob_reads += flight.reads;
        if let Some(bid) = flight.swapped {
            let session = state.sessions[dev];
            state.evidence.served_swapped.insert((dev, session, bid));
        }
        if let Some(bid) = flight.echoed {
            state.evidence.echoed.insert((dev, bid));
        }
        if let Some(bid) = flight.misversioned {
            state.evidence.misversioned.insert((dev, bid));
        }
        if let Some((session, sent)) = flight.lost {
            state.lost_seals.insert((dev, session, sent));
        }
        if let Some((first, shown, gone, last)) = flight.listed {
            state.list_page(
                dev,
                (flight.session, flight.epoch.clone()),
                first,
                shown,
                gone,
                last,
            );
        }
        if let Some(span) = flight.range {
            self.range_span(dev, (flight.session, flight.epoch), span);
        }
    }

    fn range_span(&mut self, dev: usize, (session, epoch): (u64, Option<String>), span: RangeSpan) {
        let (key, (version, total, parts, hash), start, bytes) = span;
        let part_size = self.remote.proof_part_size();
        let dev_wall = self.dev_wall(dev).unix_ms();
        let wall_skew = self.dev_wall_skew(dev);
        let Some(state) = self.history_proof.as_mut() else {
            return;
        };
        let held = state.ranges.entry((dev, key.clone())).or_default();
        if held.0 != (version.clone(), session) {
            *held = ((version.clone(), session), BTreeMap::new());
        }
        held.1.insert(start, bytes);
        let mut assembled = Vec::new();
        for (at, piece) in &held.1 {
            if *at != assembled.len() as u64 {
                return;
            }
            assembled.extend_from_slice(piece);
        }
        if assembled.len() as u64 != total {
            return;
        }
        state.ranges.remove(&(dev, key.clone()));
        let mut stamp = Stamper {
            dev,
            session,
            epoch,
            skew: state.skew[dev],
            dev_wall,
            wall_skew,
            now: self.now,
            seq: state.seq,
        };
        let tuple = (version, hash);
        state
            .evidence
            .stated
            .push(stamp.said(key.id(), Some(tuple.clone())));
        if protocol_hash(&assembled, parts, part_size) == hash
            && opens(&self.keys, &key, &assembled)
        {
            state.evidence.truth.push(stamp.bytes(key.id(), tuple));
        }
        state.seq = stamp.seq;
    }

    fn opens(&self, key: &Key, bytes: &[u8]) -> bool {
        opens(&self.keys, key, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::BlobMeta;
    use crate::model::IdentOf;
    use crate::remote::{Body, Cond};

    fn sealed_blob(world: &World, content: &[u8]) -> (Key, Vec<u8>) {
        let (row, _) = world.devices[0]
            .engine
            .history_archive_row("notes/m2.md", &IdentOf::Out, content)
            .unwrap();
        let meta = BlobMeta {
            size: content.len() as u64,
            deflate: false,
        };
        let sealed = crate::vault::seal_blob(&world.keys, &row.blob, &meta, content).unwrap();
        (row.blob, sealed.bytes().to_vec())
    }

    fn reply(world: &mut World, op: &RemoteOp, result: Result<Reply, Fault>) {
        world.history_proof_before(0, op);
        world.history_proof_after(0, op, &result);
        world.history_proof_landed(true);
    }

    fn evidence(world: &World) -> &ProofEvidence {
        world.history_proof_evidence().unwrap()
    }

    #[test]
    fn m2_a_read_is_true_only_when_the_sims_decoder_opens_it() {
        let mut world = World::new_history_proof(1, true);
        let (key, bytes) = sealed_blob(&world, b"a scene");
        let get = RemoteOp::Get { key: key.clone() };
        let object = |body: Vec<u8>| {
            Ok(Reply::Object {
                version: Version::new("7".into()),
                body: Body::inline(body),
                parts: 1,
            })
        };
        let mut other = bytes.clone();
        *other.last_mut().unwrap() ^= 1;
        reply(&mut world, &get, object(other.clone()));
        assert_eq!(
            evidence(&world).stated.len(),
            1,
            "the read states its tuple"
        );
        assert!(evidence(&world).truth.is_empty(), "bytes that do not open");
        reply(&mut world, &get, object(bytes.clone()));
        let truth = &evidence(&world).truth;
        assert_eq!(truth.len(), 1);
        assert_eq!(truth[0].hash, protocol_hash(&bytes, 1, 1));
        assert_eq!(truth[0].kind, Truth::Held);
        world.remote.set_part_size(100);
        let (key, bytes) = sealed_blob(&world, &[b'm'; 300]);
        let parts = u32::try_from(bytes.len().div_ceil(100)).unwrap();
        let get = RemoteOp::Get { key };
        let whole = Ok(Reply::Object {
            version: Version::new("9".into()),
            body: Body::inline(bytes.clone()),
            parts,
        });
        reply(&mut world, &get, whole);
        let truth = &evidence(&world).truth;
        assert_eq!(truth.len(), 2);
        assert_eq!(truth[1].hash, protocol_hash(&bytes, parts, 100));
        assert_ne!(truth[1].hash, protocol_hash(&bytes, 1, 100));
    }

    #[test]
    fn m2_a_range_read_is_true_once_its_spans_cover_the_object() {
        let mut world = World::new_history_proof(1, true);
        let (key, bytes) = sealed_blob(&world, &[b'r'; 300]);
        let part = world.remote.proof_part_size();
        let parts = u32::try_from((bytes.len() as u64).div_ceil(part)).unwrap();
        let hash = protocol_hash(&bytes, parts, part);
        let at = bytes.len() / 2;
        let span = |version: &str, start: usize, end: usize| {
            let op = RemoteOp::GetRange {
                key: key.clone(),
                start: start as u64,
                end: end as u64 - 1,
            };
            let result = Ok(Reply::Range {
                version: Version::new(version.into()),
                total: bytes.len() as u64,
                parts,
                hash,
                body: Body::inline(bytes[start..end].to_vec()),
            });
            (op, result)
        };
        let (op, result) = span("7", 0, at);
        reply(&mut world, &op, result);
        let (op, result) = span("8", at, bytes.len());
        reply(&mut world, &op, result);
        assert!(evidence(&world).truth.is_empty(), "another version's span");
        let (op, result) = span("8", 0, at);
        reply(&mut world, &op, result);
        let evidence = evidence(&world);
        assert_eq!(evidence.truth.len(), 1, "the spans cover the object");
        assert_eq!(evidence.truth[0].hash, hash);
        assert!(
            evidence
                .stated
                .iter()
                .any(|said| said.tuple == Some(("8".into(), hash)))
        );
    }

    #[test]
    fn m2_a_completed_upload_is_true_at_its_multipart_hash() {
        let mut world = World::new_history_proof(1, true);
        world.remote.set_part_size(100);
        let (key, bytes) = sealed_blob(&world, &[b'u'; 300]);
        let slices: Vec<&[u8]> = bytes.chunks(100).collect();
        let parts = u32::try_from(slices.len()).unwrap();
        let hash = protocol_hash(&bytes, parts, 100);
        let epoch = world.remote.proof_epoch().cloned();
        let created = world.remote.exec(&RemoteOp::UploadCreate {
            epoch: epoch.clone(),
            key: key.clone(),
            cond: Cond::IfNoneMatchAny,
            size: bytes.len() as u64,
            parts,
            hash,
        });
        let Ok(Reply::UploadCreated { upload, .. }) = created else {
            panic!("the upload opens: {created:?}");
        };
        for (n, slice) in slices.iter().enumerate() {
            let n = u32::try_from(n).unwrap() + 1;
            let stored = world.remote.exec(&RemoteOp::UploadPart {
                epoch: epoch.clone(),
                upload: upload.clone(),
                n,
                body: Body::inline(slice.to_vec()),
                hash: crate::crypto::multipart::part_hash(slice),
            });
            assert!(matches!(stored, Ok(Reply::PartStored { .. })), "{stored:?}");
        }
        let complete = RemoteOp::UploadComplete { epoch, upload };
        let result = world.remote.exec(&complete);
        assert!(matches!(result, Ok(Reply::Stored { .. })), "{result:?}");
        assert_eq!(world.remote.true_tuple(&key).map(|t| t.1), Some(hash));
        reply(&mut world, &complete, result);
        let truth = &evidence(&world).truth;
        assert!(
            truth
                .iter()
                .any(|t| t.kind == Truth::Held && t.hash == hash)
        );
    }
}
