use super::*;

impl World {
    pub fn live_files(&mut self, dev: usize) -> BTreeMap<String, Vec<u8>> {
        let mut opaque: BTreeMap<String, BTreeSet<B3>> = BTreeMap::new();
        for path in self.devices[dev].local.list_prefix("") {
            if let Some(bytes) = self.devices[dev].local.get(&path) {
                opaque.insert(path, BTreeSet::from([B3::of(bytes)]));
            }
        }
        let scan = self.devices[dev].local.exec(&LocalOp::Scan {
            scope: Scope::All,
            opaque,
        });
        let Ok(LocalReply::Scanned(view)) = scan else {
            return BTreeMap::new();
        };
        let paths: Vec<String> = view.files.keys().cloned().collect();
        let read = self.devices[dev].local.exec(&LocalOp::Read(paths));
        let Ok(LocalReply::Read(files)) = read else {
            return BTreeMap::new();
        };
        files
            .into_iter()
            .filter_map(|file| file.bytes.map(|body| (file.path, body.bytes().to_vec())))
            .filter(|(path, _)| !crate::paths::never_sync(path))
            .collect()
    }

    pub fn live_markers(&mut self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        for bytes in self.live_files(dev).values() {
            out.extend(markers_of(bytes));
        }
        out
    }

    pub fn copy_markers(&self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        for path in self.devices[dev].local.list_prefix(".kalem/conflicts/") {
            if path.ends_with(".json") {
                continue;
            }
            if let Some(bytes) = self.devices[dev].local.get(&path) {
                out.extend(markers_of(bytes));
            }
        }
        out
    }

    pub fn kept_markers(&self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        for path in self.devices[dev].local.list_prefix(".kalem/kept/") {
            if path.starts_with(".kalem/kept/stash/") {
                continue;
            }
            if let Some(bytes) = self.devices[dev].local.get(&path) {
                out.extend(markers_of(bytes));
            }
        }
        out
    }

    pub fn checkpoint_markers(&self, dev: usize) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        let mut n = 0;
        while let Some(tree) = self.devices[dev].local.checkpoint(n) {
            for bytes in tree.values() {
                out.extend(markers_of(bytes));
            }
            n += 1;
        }
        out
    }

    pub fn remote_files(&mut self) -> BTreeMap<String, Vec<u8>> {
        self.remote_keyed_files()
            .into_iter()
            .map(|(path, (_, bytes))| (path, bytes))
            .collect()
    }

    pub(in crate::sim) fn remote_keyed_files(&mut self) -> BTreeMap<String, (String, Vec<u8>)> {
        let mut out = BTreeMap::new();
        let mut after = None;
        loop {
            let page = self.remote.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after,
            });
            let Ok(Reply::Listed { items, next, .. }) = page else {
                break;
            };
            for listed in items {
                let get = self.remote.exec(&RemoteOp::Get {
                    key: listed.key.clone(),
                });
                let Ok(Reply::Object { body, .. }) = get else {
                    continue;
                };
                match crate::vault::open(&self.keys, &listed.key, body.bytes()) {
                    Ok(crate::vault::Opened::File(file)) if file.meta.blob.is_some() => {
                        let bid = file.meta.blob.as_ref().expect("a blob").id.clone();
                        let key_text = format!("b/{bid}");
                        let Some(bkey) = Key::parse(&key_text) else {
                            continue;
                        };
                        let blob = self.remote.exec(&RemoteOp::Get { key: bkey.clone() });
                        let Ok(Reply::Object { body, .. }) = blob else {
                            continue;
                        };
                        let Ok(opened) = crate::vault::open_blob(&self.keys, &bkey, body.bytes())
                        else {
                            continue;
                        };
                        out.insert(
                            file.meta.path.clone(),
                            (listed.key.as_str().to_owned(), opened.content.to_vec()),
                        );
                    }
                    Ok(crate::vault::Opened::File(file)) => {
                        out.insert(
                            file.meta.path.clone(),
                            (listed.key.as_str().to_owned(), file.content.to_vec()),
                        );
                    }
                    _ => {}
                }
            }
            match next {
                Some(key) => after = Some(key),
                None => break,
            }
        }
        out
    }

    pub fn remote_markers(&mut self) -> BTreeSet<Marker> {
        let mut out = BTreeSet::new();
        for bytes in self.remote_files().values() {
            out.extend(markers_of(bytes));
        }
        out
    }

    pub(super) fn snapshot(&mut self) {
        let mut snap = Vec::new();
        let mut idents = Vec::new();
        let mut hashes = Vec::new();
        for dev in 0..self.devices.len() {
            if self.devices[dev].joined {
                let files = self.live_files(dev);
                let mut markers = BTreeSet::new();
                let mut ids = BTreeMap::new();
                let mut hash = BTreeMap::new();
                for (path, bytes) in &files {
                    markers.extend(markers_of(bytes));
                    hash.insert(path.clone(), B3::of(bytes));
                    if sim_scope(path)
                        && let Some(id) = sim_id_line(path, bytes)
                    {
                        ids.insert(path.clone(), id.as_str().to_owned());
                    }
                }
                snap.push(markers);
                idents.push(ids);
                hashes.push(hash);
            } else {
                snap.push(BTreeSet::new());
                idents.push(BTreeMap::new());
                hashes.push(BTreeMap::new());
            }
        }
        self.snapshots.push(snap);
        self.ident_snaps.push(idents);
        self.hash_snaps.push(hashes);
        self.sample_collisions();
    }

    fn sample_collisions(&mut self) {
        for dev in 0..self.devices.len() {
            if !self.devices[dev].joined {
                continue;
            }
            let mut folds: BTreeMap<String, usize> = BTreeMap::new();
            let mut dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for entry in self.devices[dev].engine.state().entries.values() {
                if !matches!(entry.base, Base::Live { .. }) {
                    continue;
                }
                *folds.entry(fold_path(&entry.path)).or_default() += 1;
                let mut segments: Vec<&str> = entry.path.split('/').collect();
                segments.pop();
                let mut prefix = String::new();
                for (i, segment) in segments.iter().enumerate() {
                    if i > 0 {
                        prefix.push('/');
                    }
                    prefix.push_str(segment);
                    dirs.entry(fold_path(&prefix))
                        .or_default()
                        .insert(prefix.clone());
                }
            }
            for (fold, count) in &folds {
                if *count > 1 {
                    self.collision_first[dev]
                        .entry(fold.clone())
                        .or_insert(self.now);
                }
            }
            for (dir, spellings) in &dirs {
                if spellings.len() > 1 {
                    self.dirsplit_first[dev]
                        .entry(dir.clone())
                        .or_insert(self.now);
                }
            }
        }
    }

    fn op_name(op: Op) -> &'static str {
        match op {
            Op::ToMidnight { .. } => "tomidnight",
            Op::Skew { .. } => "skew",
            Op::BurnDay { .. } => "burnday",
            Op::BurnDownload(_) => "burndownload",
            Op::Account { .. } => "account",
            Op::PlantHistory { .. } => "planthistory",
            Op::PlantWitnessedHistory { .. } => "plantwitnessedhistory",
            Op::DamageHead { .. } => "damagehead",
            Op::NewerHead { .. } => "newerhead",
            Op::DeleteHead { .. } => "deletehead",
            Op::RepairHead { .. } => "repairhead",
            Op::JoinGuarded => "joinguarded",
            Op::Checkpoint { .. } => "checkpoint",
            Op::TickDays { .. } => "tickdays",
            Op::MisstateHash { .. } => "misstatehash",
            Op::FeedReplay { .. } => "feedreplay",
            Op::OmitDelete { .. } => "omitdelete",
            Op::SwapBytes { .. } => "swapbytes",
            Op::FeedTwice { .. } => "feedtwice",
            Op::LyingReceipt { .. } => "lyingreceipt",
            Op::Contradict412 { .. } => "contradict412",
            Op::LongVersions => "longversions",
            Op::DropWithReceipt => "dropwithreceipt",
            Op::SnapshotRemote => "snapshotremote",
            Op::RestoreRemote => "restoreremote",
            Op::ClockSkew { .. } => "clockskew",
            Op::DelayReply { .. } => "delayreply",
            Op::DelayHistoryAppend { .. } => "delayhistoryappend",
            Op::AgeTo { .. } => "ageto",
            Op::WallStep { .. } => "wallstep",
            Op::Sleep { .. } => "sleep",
            Op::ServerPause { .. } => "serverpause",
            Op::RevertTuple { .. } => "reverttuple",
            Op::WrongVersionGet { .. } => "wrongversionget",
            Op::FloorMidRound { .. } => "floormidround",
            Op::FloorHide(_) => "floorhide",
            Op::FloorRestore(_) => "floorrestore",
            Op::FloorJump(_) => "floorjump",
            Op::PageFault { .. } => "pagefault",
            Op::GetFault { .. } => "getfault",
            Op::EpochBump => "epochbump",
            Op::CrashInFetch { .. } => "crashinfetch",
            Op::Edit { .. } => "edit",
            Op::Create { .. } => "create",
            Op::Rename { .. } => "rename",
            Op::CaseRename { .. } => "caserename",
            Op::FolderRename { .. } => "folderrename",
            Op::FolderMove { .. } => "foldermove",
            Op::Swap { .. } => "swap",
            Op::Trash { .. } => "trash",
            Op::Restore { .. } => "restore",
            Op::DeleteForGood { .. } => "deleteforgood",
            Op::EditId { .. } => "editid",
            Op::ExtEdit { .. } => "extedit",
            Op::ExtStripId { .. } => "extstripid",
            Op::ExtBreak { .. } => "extbreak",
            Op::ExtNew { .. } => "extnew",
            Op::ExtLock { .. } => "extlock",
            Op::ExtUnlock { .. } => "extunlock",
            Op::ExtNewLocked { .. } => "extnewlocked",
            Op::ExtUnlockNew { .. } => "extunlocknew",
            Op::ExtDelete { .. } => "extdelete",
            Op::ExtRename { .. } => "extrename",
            Op::ExtCopy { .. } => "extcopy",
            Op::Normalize { .. } => "normalize",
            Op::ExtLoop { .. } => "extloop",
            Op::BigFile { .. } => "bigfile",
            Op::ConcurrentEdit { .. } => "concurrentedit",
            Op::Tick { .. } => "tick",
            Op::Hint { .. } => "hint",
            Op::LoseReply { .. } => "losereply",
            Op::DropRequest { .. } => "droprequest",
            Op::DelayWrite { .. } => "delaywrite",
            Op::ListLag { .. } => "listlag",
            Op::Hide { .. } => "hide",
            Op::Show { .. } => "show",
            Op::Gone { .. } => "gone",
            Op::Ungone { .. } => "ungone",
            Op::ServeOld { .. } => "serveold",
            Op::Corrupt { .. } => "corrupt",
            Op::CorruptRest { .. } => "corruptrest",
            Op::Newer { .. } => "newer",
            Op::ShortPages { .. } => "shortpages",
            Op::Busy { .. } => "busy",
            Op::Refused { .. } => "refused",
            Op::ExpireCursors => "expirecursors",
            Op::Partition { .. } => "partition",
            Op::ObjectMax { .. } => "objectmax",
            Op::RefuseKey { .. } => "refusekey",
            Op::ClearKey { .. } => "clearkey",
            Op::RefuseFeed { .. } => "refusefeed",
            Op::ClearFeed => "clearfeed",
            Op::DropPing { .. } => "dropping",
            Op::TornScan { .. } => "tornscan",
            Op::HookDead { .. } => "hookdead",
            Op::Crash { .. } => "crash",
            Op::CrashMid { .. } => "crashmid",
            Op::MidRound { .. } => "midround",
            Op::LoseState { .. } => "losestate",
            Op::Join => "join",
            Op::Answer { .. } => "answer",
            Op::Retry { .. } => "retry",
            Op::Update { .. } => "update",
            Op::Resolve { .. } => "resolve",
        }
    }

    pub(super) fn digest(&mut self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |word: u64| {
            hash ^= word;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        };
        for dev in 0..self.devices.len() {
            let counts = self.devices[dev].counts;
            mix(counts.puts as u64);
            mix(counts.gets as u64);
            mix(counts.lists as u64);
            mix(counts.scans as u64);
            mix(counts.persists as u64);
            for (path, bytes) in self.live_files(dev) {
                mix(path.len() as u64);
                mix(bytes.len() as u64);
                for chunk in B3::of(&bytes).as_bytes().chunks(8) {
                    let mut word = [0u8; 8];
                    word[..chunk.len()].copy_from_slice(chunk);
                    mix(u64::from_le_bytes(word));
                }
            }
        }
        mix(self.remote.write_log().len() as u64);
        for (path, bytes) in self.remote_files() {
            mix(path.len() as u64);
            mix(bytes.len() as u64);
        }
        hash
    }

    pub(super) fn trace_op(&mut self, op: Op) {
        let digest = self.digest();
        let mut counts = String::new();
        for (dev, device) in self.devices.iter().enumerate() {
            let seen = device.counts;
            counts.push_str(&format!(
                " d{dev}:p{}g{}l{}s{}",
                seen.puts, seen.gets, seen.lists, seen.scans
            ));
        }
        self.trace.push(format!(
            "{} {} t{} log{} {:016x}{}",
            self.op,
            Self::op_name(op),
            self.now,
            self.remote.write_log().len(),
            digest,
            counts
        ));
    }
}
