use super::*;

impl World {
    pub fn apply(&mut self, op: Op) {
        if op.is_read_path_fault() {
            self.enable_read_path_checks();
        }
        self.log_fault(op);
        self.apply_effect(op);
        self.record_hosted_commits();
        self.settle();
        self.snapshot();
        self.trace_op(op);
        self.op += 1;
    }

    pub(in crate::sim) fn normalize_at(&mut self, dev: usize, path: &str) {
        let Some(bytes) = self.devices[dev].local.get(path).map(<[u8]>::to_vec) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let flipped = if text.contains("\r\n") {
            text.replace("\r\n", "\n")
        } else {
            text.replace('\n', "\r\n")
        };
        self.write_file(dev, path, flipped.into_bytes(), false);
    }

    fn log_fault(&mut self, op: Op) {
        let (name, file) = match op {
            Op::PageFault { .. } => ("pagefault", None),
            Op::GetFault { .. } => ("getfault", None),
            Op::EpochBump => ("epochbump", None),
            Op::CrashInFetch { .. } => ("crashinfetch", None),
            Op::Hide { file } => ("hide", Some(file)),
            Op::Show { file } => ("show", Some(file)),
            Op::Gone { file } => ("gone", Some(file)),
            Op::Ungone { file } => ("ungone", Some(file)),
            Op::ServeOld { file, .. } => ("serveold", Some(file)),
            Op::Corrupt { file } => ("corrupt", Some(file)),
            Op::CorruptRest { file } => ("corruptrest", Some(file)),
            Op::Newer { file } => ("newer", Some(file)),
            Op::RefuseKey { file } => ("refusekey", Some(file)),
            Op::ClearKey { file } => ("clearkey", Some(file)),
            Op::LoseReply { .. } => ("losereply", None),
            Op::DropRequest { .. } => ("droprequest", None),
            Op::DelayWrite { .. } => ("delaywrite", None),
            Op::ListLag { .. } => ("listlag", None),
            Op::ShortPages { .. } => ("shortpages", None),
            Op::Busy { .. } => ("busy", None),
            Op::Refused { .. } => ("refused", None),
            Op::ExpireCursors => ("expirecursors", None),
            Op::Partition { .. } => ("partition", None),
            Op::ObjectMax { .. } => ("objectmax", None),
            Op::RefuseFeed { .. } => ("refusefeed", None),
            Op::ClearFeed => ("clearfeed", None),
            Op::DropPing { .. } => ("dropping", None),
            Op::TornScan { .. } => ("tornscan", None),
            Op::HookDead { .. } => ("hookdead", None),
            _ => return,
        };
        let key = match file {
            Some(file) => self.key_for(file).map(|key| key.as_str().to_owned()),
            None => None,
        };
        self.fault_log.push((self.op, name.to_owned(), key));
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 837 lines and complexity 90"
    )]
    fn apply_effect(&mut self, op: Op) {
        match op {
            Op::ToMidnight { .. }
            | Op::Skew { .. }
            | Op::BurnDay { .. }
            | Op::BurnDownload(_)
            | Op::Account { .. }
            | Op::PlantHistory { .. } => {
                self.apply_hosted_gov_op(op);
            }
            Op::PlantWitnessedHistory { .. }
            | Op::DamageHead { .. }
            | Op::NewerHead { .. }
            | Op::DeleteHead { .. }
            | Op::RepairHead { .. }
            | Op::JoinGuarded => {
                self.apply_damaged_head_op(op);
            }
            Op::Checkpoint { .. }
            | Op::TickDays { .. }
            | Op::MisstateHash { .. }
            | Op::FeedReplay { .. }
            | Op::OmitDelete { .. }
            | Op::SwapBytes { .. }
            | Op::FeedTwice { .. }
            | Op::LyingReceipt { .. }
            | Op::Contradict412 { .. }
            | Op::LongVersions
            | Op::DropWithReceipt
            | Op::SnapshotRemote
            | Op::RestoreRemote
            | Op::ClockSkew { .. }
            | Op::DelayReply { .. }
            | Op::DelayHistoryAppend { .. }
            | Op::AgeTo { .. }
            | Op::RevertTuple { .. }
            | Op::WrongVersionGet { .. } => self.apply_history_proof_op(op),
            Op::WallStep { .. } | Op::Sleep { .. } | Op::ServerPause { .. } => {
                self.apply_clock_op(op);
            }
            Op::FloorMidRound { file, gate } => self.floor_mid_round(file, gate),
            Op::FloorHide(file) => self.floor_hide(file),
            Op::FloorRestore(file) => self.floor_restore(file),
            Op::FloorJump(file) => self.floor_jump(file),
            Op::PageFault { .. }
            | Op::GetFault { .. }
            | Op::EpochBump
            | Op::CrashInFetch { .. } => self.arm_read_path_op(op),
            Op::Edit { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.edit_pool(dev, file, true);
                }
            }
            Op::Create { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = self.resolve_live(dev, &pool_path(file));
                    if self.devices[dev].local.get(&path).is_none() {
                        let bytes = scene_bytes(
                            Some(&pool_ident(file)),
                            &[],
                            device_eol(dev, self.devices[dev].edits),
                        );
                        let (bytes, _) = self.append_marker(dev, &bytes);
                        self.write_file(dev, &path, bytes, true);
                        if let Some(act) = self.acts.last_mut() {
                            act.created = true;
                        }
                    } else {
                        self.edit_pool(dev, file, true);
                    }
                }
            }
            Op::Rename { dev, file, to } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let from = pool_path(file);
                    let target = alt_path(to);
                    self.rename_file(dev, &from, &target, true);
                    let at = self.dev_at(dev);
                    self.devices[dev].local.binder_touch(at, "manuscript");
                }
            }
            Op::CaseRename { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let from = pool_path(file);
                    let to = from.replace("scene", "Scene");
                    self.rename_file(dev, &from, &to, true);
                }
            }
            Op::FolderRename { dev, folder } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let (from, to) = if folder % 2 == 0 {
                        ("manuscript/ch1".to_owned(), "manuscript/CH1".to_owned())
                    } else {
                        (
                            "manuscript/ch2".to_owned(),
                            "manuscript/chapters".to_owned(),
                        )
                    };
                    let at = self.dev_at(dev);
                    self.devices[dev]
                        .local
                        .rename_folder(at, &from, &to, Origin::Kalem);
                    self.devices[dev].local.binder_touch(at, "manuscript");
                    self.acts.push(WriterAct {
                        op: self.op,
                        dev,
                        path: to.clone(),
                        from: Some(from.clone()),
                        key: None,
                        ident: None,
                        broke: false,
                        added: BTreeSet::new(),
                        kalem: true,
                        deleted: false,
                        renamed: true,
                        created: false,
                        folder: true,
                    });
                    self.poll(dev);
                }
            }
            Op::FolderMove { dev, file, folder } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let from = pool_path(file);
                    let name = from.rsplit('/').next().unwrap_or(&from).to_owned();
                    let dir = if folder % 2 == 0 {
                        "manuscript/ch2"
                    } else {
                        "manuscript/ch1"
                    };
                    let to = format!("{dir}/{name}");
                    self.rename_file(dev, &from, &to, true);
                    let at = self.dev_at(dev);
                    self.devices[dev].local.binder_touch(at, "manuscript");
                }
            }
            Op::Swap { dev, a, b } => {
                let dev = dev as usize % DEVICE_COUNT;
                if !self.devices[dev].joined || a % FILE_POOL == b % FILE_POOL {
                    return;
                }
                let pa = pool_path(a);
                let pb = pool_path(b);
                let tmp = "manuscript/ch1/simswap.md".to_owned();
                if self.devices[dev].local.get(&pa).is_none()
                    || self.devices[dev].local.get(&pb).is_none()
                {
                    return;
                }
                let at = self.dev_at(dev);
                let bytes_a = self.devices[dev].local.get(&pa).map(<[u8]>::to_vec);
                let bytes_b = self.devices[dev].local.get(&pb).map(<[u8]>::to_vec);
                self.devices[dev].local.rename(at, &pa, &tmp, Origin::Kalem);
                self.devices[dev].local.rename(at, &pb, &pa, Origin::Kalem);
                self.devices[dev].local.rename(at, &tmp, &pb, Origin::Kalem);
                if let Some(bytes) = bytes_a {
                    let (key, ident) = self.key_and_ident(&pb, &bytes);
                    self.acts.push(WriterAct {
                        op: self.op,
                        dev,
                        path: pb.clone(),
                        from: Some(pa.clone()),
                        key,
                        ident,
                        broke: false,
                        added: BTreeSet::new(),
                        kalem: true,
                        deleted: false,
                        renamed: true,
                        created: false,
                        folder: false,
                    });
                }
                if let Some(bytes) = bytes_b {
                    let (key, ident) = self.key_and_ident(&pa, &bytes);
                    self.acts.push(WriterAct {
                        op: self.op,
                        dev,
                        path: pa.clone(),
                        from: Some(pb.clone()),
                        key,
                        ident,
                        broke: false,
                        added: BTreeSet::new(),
                        kalem: true,
                        deleted: false,
                        renamed: true,
                        created: false,
                        folder: false,
                    });
                }
                self.poll(dev);
            }
            Op::Trash { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let from = pool_path(file);
                    let name = from.rsplit('/').next().unwrap_or(&from).to_owned();
                    let to = format!("trash/{name}");
                    let moved = self.devices[dev].local.get(&from).is_some();
                    self.rename_file(dev, &from, &to, true);
                    if moved
                        && let Some((dir, _)) = from.rsplit_once('/')
                        && (dir == "manuscript" || dir.starts_with("manuscript/"))
                    {
                        let at = self.dev_at(dev);
                        self.devices[dev].local.binder_touch(at, dir);
                    }
                }
            }
            Op::Restore { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let name = pool_path(file)
                        .rsplit('/')
                        .next()
                        .unwrap_or("scene.md")
                        .to_owned();
                    let from = format!("trash/{name}");
                    let to = pool_path(file);
                    let moved = self.devices[dev].local.get(&from).is_some();
                    let parent = to.rsplit_once('/').map(|(dir, _)| dir.to_owned());
                    let live = parent.as_ref().and_then(|dir| {
                        self.devices[dev]
                            .local
                            .live_dir_for_restore(dir)
                            .or_else(|| Some(dir.clone()))
                    });
                    self.rename_file(dev, &from, &to, true);
                    if moved
                        && let Some(dir) = live
                        && (dir == "manuscript" || dir.starts_with("manuscript/"))
                    {
                        let at = self.dev_at(dev);
                        self.devices[dev].local.binder_touch(at, &dir);
                    }
                }
            }
            Op::DeleteForGood { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = pool_path(file);
                    let trashed = format!("trash/{}", path.rsplit('/').next().unwrap_or(&path));
                    if self.devices[dev].local.get(&path).is_some() {
                        self.delete_good(dev, &path, true);
                    } else if self.devices[dev].local.get(&trashed).is_some() {
                        self.delete_good(dev, &trashed, true);
                    }
                }
            }
            Op::EditId { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = pool_path(file);
                    let Some(bytes) = self.devices[dev].local.get(&path).map(<[u8]>::to_vec) else {
                        return;
                    };
                    let closes = String::from_utf8_lossy(&bytes)
                        .lines()
                        .skip_while(|line| *line != "---")
                        .skip(1)
                        .any(|line| line == "---");
                    if !closes {
                        return;
                    }
                    let n = self.devices[dev].id_edits;
                    self.devices[dev].id_edits += 1;
                    let eol = device_eol(dev, n);
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
                    for line in &mut lines {
                        if line.trim_start().starts_with("id:") {
                            *line = format!("id: simedit{n:04}");
                            break;
                        }
                    }
                    let body: Vec<String> = lines
                        .iter()
                        .skip_while(|line| *line != "---")
                        .skip(1)
                        .skip_while(|line| *line != "---")
                        .skip(1)
                        .cloned()
                        .collect();
                    let bytes = scene_bytes(Some(&format!("simedit{n:04}")), &body, eol);
                    let (bytes, _) = self.append_marker(dev, &bytes);
                    self.write_file(dev, &path, bytes, true);
                }
            }
            Op::ExtEdit { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.edit_pool(dev, file, false);
                }
            }
            Op::ExtStripId { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = pool_path(file);
                    let Some(bytes) = self.devices[dev].local.get(&path).map(<[u8]>::to_vec) else {
                        return;
                    };
                    let markers = markers_of(&bytes);
                    if !markers.is_empty() {
                        self.drops.push(ExemptDrop {
                            op: self.op,
                            dev,
                            markers,
                            cause: DropCause::ExtStrip,
                        });
                    }
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    let body: Vec<String> = text
                        .lines()
                        .filter(|line| !line.trim_start().starts_with("id:"))
                        .map(str::to_owned)
                        .collect();
                    let eol = device_eol(dev, self.devices[dev].edits);
                    let bytes = scene_bytes(None, &body, eol);
                    let (bytes, _) = self.append_marker(dev, &bytes);
                    self.write_file(dev, &path, bytes, false);
                }
            }
            Op::ExtBreak { dev, file, variant } => {
                let dev = dev as usize % DEVICE_COUNT;
                if !self.devices[dev].joined {
                    return;
                }
                let path = self.resolve_live(dev, &pool_path(file));
                let bytes = match self.devices[dev].local.get(&path) {
                    Some(found) => found.to_vec(),
                    None => scene_bytes(
                        Some(&pool_ident(file)),
                        &[],
                        device_eol(dev, self.devices[dev].edits),
                    ),
                };
                let markers = markers_of(&bytes);
                if !markers.is_empty() {
                    self.drops.push(ExemptDrop {
                        op: self.op,
                        dev,
                        markers,
                        cause: DropCause::ExtBreak,
                    });
                }
                let broken = match variant % 5 {
                    0 => bytes
                        .iter()
                        .map(|b| if *b == b'-' { b'~' } else { *b })
                        .collect(),
                    1 => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        text.replace("id:", "xx:").into_bytes()
                    }
                    2 => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        let n = self.devices[dev].id_edits;
                        self.devices[dev].id_edits += 1;
                        text.lines()
                            .map(|line| {
                                if line.trim_start().starts_with("id:") {
                                    format!("id: simbreak{n:04}")
                                } else {
                                    line.to_owned()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                            .into_bytes()
                    }
                    3 => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        let other = pool_ident(file.wrapping_add(1));
                        text.lines()
                            .map(|line| {
                                if line.trim_start().starts_with("id:") {
                                    format!("id: {other}")
                                } else {
                                    line.to_owned()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                            .into_bytes()
                    }
                    _ => {
                        let mut broken = bytes;
                        broken.extend_from_slice(&[0xff, 0xfe, 0xfd]);
                        broken
                    }
                };
                let (broken, _) = self.append_marker(dev, &broken);
                self.write_file(dev, &path, broken, false);
            }
            Op::ExtNew { dev, file, kind } => {
                let dev = dev as usize % DEVICE_COUNT;
                if !self.devices[dev].joined {
                    return;
                }
                let n = self.devices[dev].exts;
                self.devices[dev].exts += 1;
                let eol = device_eol(dev, n);
                let (path, bytes) = ext_new_file(file, kind, n, eol);
                let (bytes, _) = self.append_marker(dev, &bytes);
                self.write_file(dev, &path, bytes, false);
            }
            Op::ExtNewLocked { dev, file, kind } => {
                let dev = dev as usize % DEVICE_COUNT;
                if !self.devices[dev].joined {
                    return;
                }
                let n = self.devices[dev].exts;
                self.devices[dev].exts += 1;
                let eol = device_eol(dev, n);
                let (path, bytes) = ext_new_file(file, kind, n, eol);
                let (bytes, _) = self.append_marker(dev, &bytes);
                self.write_file(dev, &path, bytes, false);
                self.devices[dev].local.set_locked(&path, true);
            }
            Op::ExtUnlockNew { dev, file, kind, n } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let n = n as u32;
                    let (path, _) = ext_new_file(file, kind, n, device_eol(dev, n));
                    self.devices[dev].local.set_locked(&path, false);
                    self.poll(dev);
                }
            }
            Op::ExtLock { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = pool_path(file);
                    self.devices[dev].local.set_locked(&path, true);
                }
            }
            Op::ExtUnlock { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = pool_path(file);
                    self.devices[dev].local.set_locked(&path, false);
                    self.poll(dev);
                }
            }
            Op::ExtDelete { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = pool_path(file);
                    if self.devices[dev].local.get(&path).is_some() {
                        self.delete_good(dev, &path, false);
                    }
                }
            }
            Op::ExtRename { dev, file, to } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let from = pool_path(file);
                    let target = match to % 8 {
                        0..=3 => alt_path(to),
                        4 => from.replace(".md", ".txt").replace(".markdown", ".txt"),
                        5 => format!("manuscript/ch1/fromtpl{}.md", to % FILE_POOL),
                        6 => from.replace("manuscript/", "Manuscript/"),
                        _ => format!("trash/{}", from.rsplit('/').next().unwrap_or(&from)),
                    };
                    self.rename_file(dev, &from, &target, false);
                }
            }
            Op::ExtCopy { dev, file, to } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let from = pool_path(file);
                    let Some(bytes) = self.devices[dev].local.get(&from).map(<[u8]>::to_vec) else {
                        return;
                    };
                    let to = alt_path(to);
                    if to != from && self.devices[dev].local.get(&to).is_some() {
                        let markers = self.devices[dev]
                            .local
                            .get(&to)
                            .map(markers_of)
                            .unwrap_or_default();
                        if !markers.is_empty() {
                            self.drops.push(ExemptDrop {
                                op: self.op,
                                dev,
                                markers,
                                cause: DropCause::Delete,
                            });
                        }
                    }
                    self.write_file(dev, &to, bytes, false);
                }
            }
            Op::Normalize { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.normalize_at(dev, &pool_path(file));
                }
            }
            Op::ExtLoop { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.edit_pool(dev, file, false);
                    if file % 2 == 0 {
                        let at = self.dev_at(dev);
                        self.devices[dev].local.write(
                            at,
                            ".kalem/stats/sim.csv",
                            format!("loop,{}\n", self.op).into_bytes(),
                            Origin::Other,
                        );
                        self.poll(dev);
                    }
                }
            }
            Op::BigFile { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let path = self.resolve_live(dev, &pool_path(file));
                    let mut body = match self.devices[dev].local.get(&path) {
                        Some(found) => found.to_vec(),
                        None => scene_bytes(
                            Some(&pool_ident(file)),
                            &[],
                            device_eol(dev, self.devices[dev].edits),
                        ),
                    };
                    let mut state = 0x9e37_79b9_7f4a_7c15u64.wrapping_add(u64::from(file));
                    while body.len() < BLOB_THRESHOLD as usize + 1024 {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        body.push((state % 26) as u8 + b'a');
                    }
                    body.push(b'\n');
                    let (body, _) = self.append_marker(dev, &body);
                    self.write_file(dev, &path, body, true);
                }
            }
            Op::ConcurrentEdit { file, spare } => {
                let spare = spare as usize % DEVICE_COUNT;
                for dev in 0..DEVICE_COUNT {
                    if dev != spare && self.devices[dev].joined {
                        self.edit_pool(dev, file, true);
                    }
                }
            }
            Op::Tick { ms } => {
                let step = match ms % 10 {
                    0 => 100,
                    1 => 500,
                    2 => 1200,
                    3 => 2000,
                    4 => 5000,
                    5 => 10_000,
                    6 => 30_000,
                    7 => 61_000,
                    8 => 120_000,
                    _ => 600_000,
                };
                let mut left = step;
                while left > 0 {
                    let hop = left.min(61_000);
                    self.advance(hop);
                    self.settle();
                    left -= hop;
                }
                if step >= 60_000 && self.stats_dirty {
                    self.stats_dirty = false;
                    for dev in 0..DEVICE_COUNT {
                        if self.devices[dev].joined {
                            let at = self.dev_at(dev);
                            self.devices[dev].local.stats_tick(at);
                        }
                    }
                }
            }
            Op::Hint { dev, kind } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let hint = match kind % 5 {
                        0 => Hint::SceneSwitch(pool_path(kind)),
                        1 => Hint::Hidden,
                        2 => Hint::Close,
                        3 => Hint::Open,
                        _ => Hint::Retry,
                    };
                    let at = self.dev_at(dev);
                    self.devices[dev].engine.event(at, Event::Hint(hint));
                }
            }
            Op::LoseReply { n } => {
                self.remote.lose_replies(u64::from(n % 4));
            }
            Op::DropRequest { n } => {
                self.remote.drop_requests(u64::from(n % 4));
            }
            Op::DelayWrite { k } => {
                self.remote.delay_write(u64::from(k % 3));
            }
            Op::ListLag { on } => {
                self.remote.set_list_lag(on);
            }
            Op::Hide { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.set_hidden(&key, true);
                }
            }
            Op::Show { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.set_hidden(&key, false);
                }
            }
            Op::Gone { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.set_gone(&key, true);
                }
            }
            Op::Ungone { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.set_gone(&key, false);
                }
            }
            Op::ServeOld { file, on } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.set_serve_old(&key, on);
                }
            }
            Op::Corrupt { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.set_corrupt(&key, true);
                }
            }
            Op::CorruptRest { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.corrupt_at_rest(&key);
                }
            }
            Op::Newer { file } => {
                if let Some(key) = self.key_for(file) {
                    let meta = crate::meta::FileMeta {
                        path: pool_path(file),
                        stamp: crate::model::Stamp {
                            counter: 999_999,
                            device: self.devices[0].engine.state().device.clone(),
                        },
                        base: None,
                        size: 4,
                        blake3: B3::of(b"new"),
                        deflate: false,
                        blob: None,
                        ident: None,
                        rule: 2,
                    };
                    if let Ok(sealed) = crate::vault::seal_file(&self.keys, &key, &meta, b"new") {
                        self.remote.serve_newer(&key, sealed.bytes().to_vec());
                    }
                }
            }
            Op::ShortPages { len } => {
                self.remote.set_page_len(1 + usize::from(len % 3));
            }
            Op::Busy { n } => {
                self.remote.busy_next(usize::from(n % 3), None);
            }
            Op::Refused { code } => {
                let code = match code % 3 {
                    0 => 500,
                    1 => 503,
                    _ => 404,
                };
                self.remote.refuse_next(1, code);
            }
            Op::ExpireCursors => {
                self.remote.expire_cursors();
            }
            Op::Partition { on } => {
                self.remote.set_partitioned(on);
            }
            Op::ObjectMax { on } => {
                let max = if on { Some(2048) } else { None };
                self.maxes.push((self.op, max));
                self.remote.set_object_max(max);
                for dev in 0..DEVICE_COUNT {
                    if self.devices[dev].joined {
                        self.devices[dev].object_max = max;
                        let at = self.dev_at(dev);
                        self.devices[dev]
                            .engine
                            .event(at, Event::ObjectMaxChanged { max });
                    }
                }
            }
            Op::RefuseKey { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.refuse_key(&key, 400, None);
                    self.refused_keys.insert(key);
                }
            }
            Op::ClearKey { file } => {
                if let Some(key) = self.key_for(file) {
                    self.remote.clear_key_refusal(&key);
                    self.refused_keys.remove(&key);
                }
            }
            Op::RefuseFeed { list } => {
                if list {
                    self.remote.refuse_list(400);
                    self.refused_list = true;
                } else {
                    self.remote.refuse_changes(400);
                    self.refused_changes = true;
                }
            }
            Op::ClearFeed => {
                self.remote.clear_list_refusal();
                self.remote.clear_changes_refusal();
                self.refused_list = false;
                self.refused_changes = false;
            }
            Op::DropPing { on } => {
                self.drop_ping = on;
            }
            Op::TornScan { dev } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let paths = vec![pool_path(dev as u8)];
                    self.devices[dev].local.arm_torn(&paths);
                }
            }
            Op::HookDead { dev } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.devices[dev].local.kill_hook();
                    self.poll(dev);
                }
            }
            Op::Crash { dev } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.crash(dev);
                }
            }
            Op::CrashMid { dev, n } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    for _ in 0..(1 + n % 4) {
                        if self.step(dev).is_some() {
                            break;
                        }
                    }
                    self.crash(dev);
                }
            }
            Op::MidRound { dev, n, feed } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    for _ in 0..(1 + n % 4) {
                        if self.step(dev).is_some() {
                            break;
                        }
                    }
                    let at = self.dev_at(dev);
                    match feed % 3 {
                        0 => self.poll(dev),
                        1 => {
                            let hint = match feed % 5 {
                                0 => Hint::SceneSwitch(pool_path(feed)),
                                1 => Hint::Hidden,
                                2 => Hint::Close,
                                3 => Hint::Open,
                                _ => Hint::Retry,
                            };
                            self.devices[dev].engine.event(at, Event::Hint(hint));
                        }
                        _ => {
                            let max = self.devices[dev].object_max;
                            self.devices[dev]
                                .engine
                                .event(at, Event::ObjectMaxChanged { max });
                        }
                    }
                    self.drive(dev);
                }
            }
            Op::LoseState { dev } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.lose_state(dev);
                }
            }
            Op::Join => {
                self.join();
            }
            Op::Answer { kind, choice } => {
                let ask = match kind % 3 {
                    0 => AskKind::Bulk,
                    1 => AskKind::FirstSync,
                    _ => AskKind::Missing,
                };
                let choice = match (ask, choice % 3) {
                    (AskKind::Bulk, 0) => Choice::KeepThem,
                    (AskKind::Bulk, _) => Choice::DeleteThem,
                    (AskKind::FirstSync, 0) => Choice::KeepBoth,
                    (AskKind::FirstSync, 1) => Choice::UseSynced,
                    (AskKind::FirstSync, _) => Choice::UseThis,
                    (AskKind::Missing, 0) => Choice::Reupload,
                    (AskKind::Missing, _) => Choice::Dismiss,
                    (AskKind::OlderCopy, 0) => Choice::UploadOlder,
                    (AskKind::OlderCopy, _) => Choice::Dismiss,
                };
                self.answer(ask, choice);
            }
            Op::Retry { dev } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let at = self.dev_at(dev);
                    self.devices[dev].engine.event(at, Event::Hint(Hint::Retry));
                }
            }
            Op::Update { dev } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    self.updates.push((self.op, dev));
                    self.devices[dev].updates += 1;
                    let version = format!("1.0.{}", self.devices[dev].updates);
                    self.devices[dev].app = version.clone();
                    let at = self.dev_at(dev);
                    self.devices[dev]
                        .engine
                        .event(at, Event::AppUpdated { version });
                }
            }
            Op::Resolve { dev, file } => {
                let dev = dev as usize % DEVICE_COUNT;
                if self.devices[dev].joined {
                    let at = self.dev_at(dev);
                    self.devices[dev].engine.event(at, Event::Hint(Hint::Retry));
                    self.edit_pool(dev, file, true);
                }
            }
        }
    }

    pub fn run(&mut self, ops: &[Op]) {
        if ops.iter().any(|op| op.is_read_path_fault()) {
            self.enable_read_path_checks();
        }
        for op in ops {
            self.apply(*op);
        }
    }
}
