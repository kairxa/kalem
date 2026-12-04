use super::*;
use crate::model::WallMillis;

mod door;
mod marker;
use marker::VouchedProof;

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct BlobTuple {
    version: Version,
    hash: [u8; 32],
}

impl BlobTuple {
    fn listed(version: &Version, hash: Option<[u8; 32]>) -> Option<Self> {
        Some(Self {
            version: version.clone(),
            hash: hash?,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct ByteProof {
    tuple: BlobTuple,
    at: Millis,
}

pub(super) type Descriptor = ([u8; 32], u64, u32);

pub(super) enum Expected<'a> {
    Content(&'a [u8]),
    Blake3(&'a B3),
    Size(u64),
}

pub(super) fn object_hash(bytes: &[u8], parts: u32, part_size: u64) -> Option<[u8; 32]> {
    if parts == 1 {
        return Some(part_hash(bytes));
    }
    let parts_ok = u64::from(parts) == (bytes.len() as u64).div_ceil(part_size);
    let slices = slice_parts(bytes, usize::try_from(part_size).ok()?)?;
    parts_ok.then(|| parts_hash(&slices)).flatten()
}

impl ByteProof {
    pub(super) fn of_read(
        keys: &VaultKeys,
        key: &Key,
        expected: &Expected<'_>,
        served: (Version, [u8; 32]),
        bytes: &[u8],
        now: Millis,
    ) -> Option<(Self, vault::OpenedBlob)> {
        let (version, hash) = served;
        let opened = vault::open_blob(keys, key, bytes).ok()?;
        let meets = match expected {
            Expected::Content(content) => opened.content.as_slice() == *content,
            Expected::Blake3(blake3) => B3::of(&opened.content) == **blake3,
            Expected::Size(size) => opened.meta.size == *size,
        };
        let proof = Self {
            tuple: BlobTuple { version, hash },
            at: now,
        };
        (meets && !proof.tuple.version.as_str().is_empty()).then_some((proof, opened))
    }

    pub(super) fn of_write(
        key: &Key,
        sent: Descriptor,
        said: (&Key, &Version, Descriptor),
        now: Millis,
    ) -> Option<Self> {
        let (said_key, version, descriptor) = said;
        (said_key == key && descriptor == sent && !version.as_str().is_empty()).then(|| Self {
            tuple: BlobTuple {
                version: version.clone(),
                hash: sent.0,
            },
            at: now,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum Stated {
    Tuple(BlobTuple),
    Disputed,
}

pub(super) enum Statement<'a> {
    Row(&'a Version, Option<[u8; 32]>),
    Direct(&'a Version, Option<[u8; 32]>),
    Gone,
    TwoRows,
    Contradicts(Version, [u8; 32]),
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(super) enum ProofUse {
    Live,
    History { now: Millis },
}

pub(super) const PROOF_MAX_AGE_MS: u64 = 30 * crate::gov::DAY_MS;

pub(super) fn young(age_ms: u64) -> bool {
    age_ms < PROOF_MAX_AGE_MS
}

fn fresh(at: Millis, now: Millis) -> bool {
    young(now.as_u64().saturating_sub(at.as_u64()))
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
struct OwnEntry {
    proof: ByteProof,
    wall_at: WallMillis,
}

#[cfg_attr(test, derive(Clone, Debug, PartialEq))]
pub(super) struct BlobProofs {
    ledger: BTreeMap<String, OwnEntry>,
    said: BTreeMap<String, Stated>,
    heard: BTreeMap<String, BlobTuple>,
    vouched: BTreeMap<String, VouchedProof>,
    marker_seen: BTreeMap<(crate::model::B3, u64), (Millis, u64)>,
    vouch_stale: bool,
    anchored: bool,
    anchor_asked: bool,
    lost_sends: BTreeMap<String, BTreeSet<Descriptor>>,
}

impl Default for BlobProofs {
    fn default() -> Self {
        Self {
            ledger: BTreeMap::new(),
            said: BTreeMap::new(),
            heard: BTreeMap::new(),
            vouched: BTreeMap::new(),
            marker_seen: BTreeMap::new(),
            vouch_stale: true,
            anchored: false,
            anchor_asked: false,
            lost_sends: BTreeMap::new(),
        }
    }
}

impl BlobProofs {
    #[cfg(test)]
    fn proven(&self, bid: &str) -> Option<&BlobTuple> {
        let Some(Stated::Tuple(said)) = self.said.get(bid) else {
            return None;
        };
        self.ledger
            .get(bid)
            .filter(|entry| &entry.proof.tuple == said)
            .map(|_| said)
    }

    fn contradicts(&self, bid: &str, tuple: &BlobTuple) -> Option<bool> {
        let other = match self.said.get(bid) {
            Some(Stated::Disputed) => return None,
            Some(Stated::Tuple(held)) => Some(held),
            None => self
                .ledger
                .get(bid)
                .map(|entry| &entry.proof.tuple)
                .or_else(|| self.heard.get(bid)),
        };
        Some(other.is_some_and(|other| other != tuple))
    }

    fn dispute(&mut self, bid: &str) {
        self.said.insert(bid.to_owned(), Stated::Disputed);
        self.ledger.remove(bid);
    }
}

impl Engine {
    fn head_names_bid(&self, bid: &str) -> bool {
        let Some(id) = crate::crypto::ids::decode_id(bid) else {
            return false;
        };
        self.state
            .history
            .heads
            .values()
            .any(|head| head.marker.is_some() && head.archive_bids.contains(&id))
    }

    pub(super) fn admit_blob_proof(&mut self, bid: &str, proof: ByteProof) {
        let wall_at = self.calendar.wall_at(proof.at);
        let changed = self.blob_proofs.said.get(bid) != Some(&Stated::Tuple(proof.tuple.clone()));
        let affects_vouch =
            changed && (self.blob_proofs.vouched.contains_key(bid) || self.head_names_bid(bid));
        let proofs = &mut self.blob_proofs;
        proofs.lost_sends.remove(bid);
        proofs.heard.insert(bid.to_owned(), proof.tuple.clone());
        proofs
            .said
            .insert(bid.to_owned(), Stated::Tuple(proof.tuple.clone()));
        if affects_vouch {
            proofs.vouch_stale = true;
        }
        match proofs.ledger.get_mut(bid) {
            Some(held) if held.proof.tuple == proof.tuple => {
                if proof.at > held.proof.at {
                    held.proof.at = proof.at;
                    held.wall_at = wall_at;
                }
            }
            _ => {
                proofs
                    .ledger
                    .insert(bid.to_owned(), OwnEntry { proof, wall_at });
            }
        }
    }

    pub(super) fn note_lost_blob_send(&mut self, bid: &str, sent: Descriptor) {
        self.blob_proofs
            .lost_sends
            .entry(bid.to_owned())
            .or_default()
            .insert(sent);
    }

    pub(super) fn echo_proof(
        &self,
        key: &Key,
        sent: Descriptor,
        said: (&Key, &Version, Descriptor),
        now: Millis,
    ) -> Option<ByteProof> {
        let lost = self.blob_proofs.lost_sends.get(key.id());
        if !lost.is_some_and(|lost| lost.contains(&sent)) {
            return None;
        }
        ByteProof::of_write(key, sent, said, now)
    }

    pub(super) fn observe_blob(&mut self, bid: &str, statement: Statement<'_>) {
        let direct = matches!(statement, Statement::Direct(..));
        #[cfg(test)]
        if self.publication_mutation == PublicationMutation::NoDispute {
            if let Statement::Row(version, hash) | Statement::Direct(version, hash) = statement
                && let Some(tuple) = BlobTuple::listed(version, hash)
                && (self.blob_proofs.anchored || direct)
            {
                self.blob_proofs
                    .said
                    .insert(bid.to_owned(), Stated::Tuple(tuple));
                return;
            }
            if matches!(statement, Statement::TwoRows | Statement::Contradicts(..)) {
                return;
            }
        }
        #[cfg(test)]
        if self.publication_mutation == PublicationMutation::VouchWithoutAnchor
            && let Statement::Row(version, hash) = statement
            && let Some(tuple) = BlobTuple::listed(version, hash)
            && !self.blob_proofs.said.contains_key(bid)
        {
            self.blob_proofs
                .said
                .insert(bid.to_owned(), Stated::Tuple(tuple));
            self.blob_proofs.vouch_stale = true;
            return;
        }
        let affects_vouch = self.blob_proofs.vouched.contains_key(bid) || self.head_names_bid(bid);
        let proofs = &mut self.blob_proofs;
        match statement {
            Statement::Gone => {
                if proofs.said.get(bid) != Some(&Stated::Disputed) {
                    proofs.said.remove(bid);
                }
                proofs.ledger.remove(bid);
                if affects_vouch {
                    proofs.vouch_stale = true;
                }
            }
            Statement::TwoRows => {
                proofs.dispute(bid);
                if affects_vouch {
                    proofs.vouch_stale = true;
                }
            }
            Statement::Contradicts(version, hash) => {
                let tuple = BlobTuple { version, hash };
                match proofs.contradicts(bid, &tuple) {
                    Some(true) => {
                        proofs.dispute(bid);
                        if affects_vouch {
                            proofs.vouch_stale = true;
                        }
                    }
                    Some(false) => {
                        proofs.heard.entry(bid.to_owned()).or_insert(tuple);
                    }
                    None => {}
                }
            }
            Statement::Row(version, hash) | Statement::Direct(version, hash) => {
                let Some(tuple) = BlobTuple::listed(version, hash) else {
                    return;
                };
                match proofs.contradicts(bid, &tuple) {
                    Some(true) => {
                        proofs.dispute(bid);
                        if affects_vouch {
                            proofs.vouch_stale = true;
                        }
                    }
                    Some(false) => {
                        proofs
                            .heard
                            .entry(bid.to_owned())
                            .or_insert_with(|| tuple.clone());
                        if (proofs.anchored || direct) && !proofs.said.contains_key(bid) {
                            proofs.said.insert(bid.to_owned(), Stated::Tuple(tuple));
                            if affects_vouch {
                                proofs.vouch_stale = true;
                            }
                        }
                    }
                    None => {}
                }
            }
        }
    }

    pub(super) fn observe_412(&mut self, bid: &str, row: &crate::remote::Listed) {
        if row.key.id() == bid && row.key.is_blob() {
            self.observe_blob(bid, Statement::Direct(&row.version, row.hash));
        }
    }

    pub(super) fn observe_read(&mut self, key: &Key, served: (&Version, [u8; 32])) {
        if key.is_blob() {
            self.observe_blob(key.id(), Statement::Direct(served.0, Some(served.1)));
        }
    }

    pub(super) fn observe_get_reply(&mut self, key: Option<&Key>, result: &Result<Reply, Fault>) {
        let Some(key) = key.filter(|key| key.is_blob()) else {
            return;
        };
        let said = match result {
            Err(Fault::NotFound) => Statement::Gone,
            Ok(Reply::Object {
                version,
                parts,
                body,
            }) => match object_hash(body.bytes(), *parts, self.caps.part_size) {
                Some(hash) => Statement::Direct(version, Some(hash)),
                None => return,
            },
            Ok(Reply::Range { version, hash, .. }) => Statement::Direct(version, Some(*hash)),
            _ => return,
        };
        self.observe_blob(key.id(), said);
    }

    pub(super) fn observe_fetch_blobs(&mut self) {
        let Some(fetch) = self.fetch.as_ref() else {
            return;
        };
        #[cfg(test)]
        let keep_disputed = self.publication_mutation == PublicationMutation::NoDispute;
        #[cfg(not(test))]
        let keep_disputed = false;
        #[cfg(test)]
        let keep_omitted = self.publication_mutation == PublicationMutation::KeepOmitted;
        #[cfg(not(test))]
        let keep_omitted = false;
        let rows: Vec<(Key, RowVer)> = fetch
            .blob_rows
            .iter()
            .filter(|(key, _)| keep_disputed || !fetch.blob_disputed.contains(*key))
            .map(|(key, row)| (key.clone(), row.clone()))
            .collect();
        if fetch.complete_view {
            let proofs = &mut self.blob_proofs;
            proofs.anchored = true;
            proofs.vouch_stale = true;
            let shown: BTreeSet<&str> = fetch.blob_rows.keys().map(Key::id).collect();
            proofs.said.retain(|bid, stated| {
                keep_omitted || *stated == Stated::Disputed || shown.contains(bid.as_str())
            });
        }
        for (key, row) in &rows {
            self.observe_blob(key.id(), Statement::Row(&row.version, row.hash));
        }
    }

    pub(super) fn void_blob_statements(&mut self) {
        self.blob_proofs.said.clear();
        self.blob_proofs.heard.clear();
        self.blob_proofs.vouched.clear();
        self.blob_proofs.marker_seen.clear();
        self.blob_proofs.anchored = false;
        self.blob_proofs.anchor_asked = false;
        self.blob_proofs.vouch_stale = true;
    }

    pub(super) fn blob_proven(&self, bid: &str, use_: ProofUse) -> bool {
        let Some(Stated::Tuple(said)) = self.blob_proofs.said.get(bid) else {
            return false;
        };
        let own = self
            .blob_proofs
            .ledger
            .get(bid)
            .filter(|entry| &entry.proof.tuple == said);
        #[cfg(test)]
        if self.publication_mutation == PublicationMutation::IgnoreAge {
            if own.is_some() {
                return true;
            }
            if matches!(use_, ProofUse::History { .. })
                && self
                    .blob_proofs
                    .vouched
                    .get(bid)
                    .is_some_and(|vouched| &vouched.tuple == said)
            {
                return true;
            }
        }
        match use_ {
            ProofUse::Live => own.is_some(),
            ProofUse::History { now } => {
                own.is_some_and(|entry| fresh(entry.proof.at, now))
                    || self
                        .blob_proofs
                        .vouched
                        .get(bid)
                        .is_some_and(|vouched| &vouched.tuple == said && vouched.fresh(now))
            }
        }
    }

    pub(super) fn ledger_holds(&self, bid: &str) -> bool {
        self.blob_proofs.ledger.contains_key(bid)
    }

    pub(super) fn ledger_aged(&self, bid: &str, now: Millis) -> bool {
        self.blob_proofs
            .ledger
            .get(bid)
            .is_some_and(|entry| !fresh(entry.proof.at, now))
    }

    #[cfg(any(test, feature = "sim"))]
    #[must_use]
    pub fn blob_proof_at(&self, bid: &str) -> Option<Millis> {
        self.blob_proofs.ledger.get(bid).map(|entry| entry.proof.at)
    }

    #[cfg(test)]
    pub(super) fn plant_aged_hold(&self, bid: &str, now: Millis) -> bool {
        self.publication_mutation == PublicationMutation::AgedHolds
            && self
                .blob_proofs
                .ledger
                .get(bid)
                .is_some_and(|entry| !fresh(entry.proof.at, now))
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProofPlant {
    TrustReceipts,
    NoDispute,
    RefuseUnusable,
    IgnoreAge,
    AgedHolds,
    KeepOmitted,
    ForgeMarkerTime,
    VouchWithoutAnchor,
    SkipVouching,
    NewPubIdOnRestage,
}

#[cfg(test)]
impl Engine {
    pub(crate) fn plant_proof_violation(&mut self, plant: ProofPlant) {
        self.publication_mutation = match plant {
            ProofPlant::TrustReceipts => PublicationMutation::TrustReceipts,
            ProofPlant::NoDispute => PublicationMutation::NoDispute,
            ProofPlant::RefuseUnusable => PublicationMutation::RefuseUnusable,
            ProofPlant::IgnoreAge => PublicationMutation::IgnoreAge,
            ProofPlant::AgedHolds => PublicationMutation::AgedHolds,
            ProofPlant::KeepOmitted => PublicationMutation::KeepOmitted,
            ProofPlant::ForgeMarkerTime => PublicationMutation::ForgeMarkerTime,
            ProofPlant::VouchWithoutAnchor => PublicationMutation::VouchWithoutAnchor,
            ProofPlant::SkipVouching => PublicationMutation::SkipVouching,
            ProofPlant::NewPubIdOnRestage => PublicationMutation::NewPubIdOnRestage,
        };
    }

    pub(super) fn ledger_version(&self, bid: &str) -> Option<&Version> {
        self.blob_proofs
            .ledger
            .get(bid)
            .map(|entry| &entry.proof.tuple.version)
    }

    pub(super) fn proven_at(&self, bid: &str) -> Option<&Version> {
        self.blob_proofs.proven(bid).map(|tuple| &tuple.version)
    }

    pub(super) fn no_blob_proven(&self) -> bool {
        self.blob_proofs
            .said
            .keys()
            .all(|bid| self.blob_proofs.proven(bid).is_none())
    }

    pub(super) fn plant_blob_proof(&mut self, bid: String, version: Version) {
        self.plant_blob_proof_hashed(bid, version, [7; 32]);
    }

    pub(super) fn plant_blob_proof_hashed(
        &mut self,
        bid: String,
        version: Version,
        hash: [u8; 32],
    ) {
        let proof = ByteProof {
            tuple: BlobTuple { version, hash },
            at: Millis::from_u64(0),
        };
        self.admit_blob_proof(&bid, proof);
    }

    pub(super) fn forget_blob_statements(&mut self) {
        self.void_blob_statements();
    }
}

#[cfg(test)]
mod tests;
