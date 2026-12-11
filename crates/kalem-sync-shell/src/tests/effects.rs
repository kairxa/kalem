use super::*;
impl Rig {
    pub(super) fn pool_title(&self, dev: usize, file: u8) -> String {
        format!("P{dev}F{}", file % POOL)
    }

    pub(super) fn pool_id(&self, dev: usize, file: u8) -> Option<String> {
        let wanted = self.pool[dev][(file % POOL) as usize].clone()?;
        let tree = self.devs[dev]
            .driver
            .as_ref()?
            .project()
            .binder_tree()
            .unwrap();
        binder_find(&tree, &wanted).map(|node| node.id.clone())
    }

    pub(super) fn pool_path(&self, dev: usize, file: u8) -> Option<String> {
        let wanted = self.pool[dev][(file % POOL) as usize].clone()?;
        let tree = self.devs[dev]
            .driver
            .as_ref()?
            .project()
            .binder_tree()
            .unwrap();
        binder_find(&tree, &wanted).map(|node| node.path.clone())
    }

    pub(super) fn pool_folder(&self, dev: usize, folder: u8) -> Option<String> {
        let wanted = self.folders[(folder % 2) as usize].clone();
        let tree = self.devs[dev]
            .driver
            .as_ref()?
            .project()
            .binder_tree()
            .unwrap();
        binder_find(&tree, &wanted).map(|node| node.id.clone())
    }

    pub(super) fn lock_folder_path(&self, dev: usize) -> String {
        let wanted = self.lock_folder.clone();
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device resolves")
            .project()
            .binder_tree()
            .unwrap();
        binder_find(&tree, &wanted)
            .map(|node| node.path.clone())
            .unwrap_or_else(|| String::from("manuscript/locked"))
    }

    pub(super) fn pool_folder_path(&self, dev: usize, folder: u8) -> String {
        let wanted = self.folders[(folder % 2) as usize].clone();
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device resolves")
            .project()
            .binder_tree()
            .unwrap();
        binder_find(&tree, &wanted)
            .map(|node| node.path.clone())
            .unwrap_or_else(|| String::from("manuscript"))
    }

    pub(super) fn ensure_pool(&mut self, dev: usize, file: u8) -> String {
        if let Some(id) = self.pool_id(dev, file) {
            return id;
        }
        let title = self.pool_title(dev, file);
        let folder = if file % POOL < POOL / 2 { 0 } else { 1 };
        let parent = self.pool_folder(dev, folder).unwrap_or_else(|| {
            self.devs[dev]
                .driver
                .as_ref()
                .expect("a joined driver creates")
                .project()
                .binder_tree()
                .unwrap()
                .manuscript
                .id
                .clone()
        });
        let created = self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver creates")
            .project_mut()
            .node_create(&parent, NodeKind::Doc, &title, None, None)
            .expect("a pool scene is created");
        self.pool[dev][(file % POOL) as usize] = Some(created.id.clone());
        created.id
    }

    pub(super) fn ensure_forced(&mut self, dev: usize, file: u8, forced: bool) -> bool {
        if self.pool_id(dev, file).is_some() {
            return true;
        }
        if !forced {
            return false;
        }
        self.effect_create(dev, file);
        self.pool_id(dev, file).is_some()
    }

    pub(super) fn precreate_forced(&mut self, index: usize, top: Top) {
        if index == 0 || !FORCED.iter().any(|(_, want)| *want == top) {
            return;
        }
        enum Need {
            Stands,
            Live,
            Trashed,
        }
        let (dev, file, need) = match top {
            Top::Move { dev, file, .. } | Top::Trash { dev, file } => {
                (dev as usize % 3, file, Need::Live)
            }
            Top::Restore { dev, file } => (dev as usize % 3, file, Need::Trashed),
            Top::RenameFile { dev, file }
            | Top::DeleteGood { dev, file }
            | Top::ExtStrip { dev, file }
            | Top::ExtCopyScene { dev, file }
            | Top::ExtEditId { dev, file }
            | Top::ExtBreak { dev, file }
            | Top::ClosedCopy { dev, file } => (dev as usize % 3, file, Need::Stands),
            _ => return,
        };
        if !self.devs[dev].joined {
            return;
        }
        self.op = index - 1;
        self.prior_live = vec![self.live(0), self.live(1), self.live(2)];
        let mut did = false;
        if self.pool_id(dev, file).is_none() {
            self.effect_create(dev, file);
            did = true;
        }
        let trashed = self
            .pool_path(dev, file)
            .is_some_and(|path| path.starts_with("trash/"));
        match need {
            Need::Stands => {}
            Need::Live if trashed => {
                self.effect_restore(dev, file, false);
                did = true;
            }
            Need::Trashed if !trashed => {
                self.effect_trash(dev, file, false);
                did = true;
            }
            Need::Live | Need::Trashed => {}
        }
        if did {
            self.settle(3, 60, 65_000);
            self.refresh_pool();
        }
        self.op = index;
    }

    pub(super) fn ext_write(&mut self, dev: usize, rel: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        let abs = self.devs[dev].root.join(rel);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let before = std::fs::read(&abs).ok();
        std::fs::write(&abs, bytes).unwrap();
        self.report_ext(dev, &abs);
        let changed = before.as_deref() != Some(bytes);
        self.ext_writes
            .push((self.op, dev, rel.to_owned(), changed));
        before
    }

    pub(super) fn ext_write_keep_mtime(&mut self, dev: usize, rel: &str, bytes: &[u8]) {
        let abs = self.devs[dev].root.join(rel);
        let before = std::fs::read(&abs).expect("the kept file stands");
        assert!(
            before.len() == bytes.len(),
            "d{dev} {rel}: a kept write keeps the size"
        );
        let mtime = std::fs::metadata(&abs).unwrap().modified().unwrap();
        std::fs::write(&abs, bytes).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&abs)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        self.report_ext(dev, &abs);
        self.ext_writes.push((self.op, dev, rel.to_owned(), true));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_act(
        &mut self,
        dev: usize,
        path: &str,
        from: Option<String>,
        bytes: &[u8],
        kalem: bool,
        deleted: bool,
        renamed: bool,
        created: bool,
        folder: bool,
    ) {
        let live_before: BTreeSet<Marker> = self.prior_live[dev]
            .values()
            .flat_map(|old| markers_of(old))
            .collect();
        let added: BTreeSet<Marker> = markers_of(bytes)
            .difference(&live_before)
            .copied()
            .collect();
        let (key, ident) = self.key_and_ident(path, bytes);
        let broke = !kalem && Self::looks_broken(path, bytes);
        self.acts.push(WriterAct {
            op: self.op,
            dev,
            path: path.to_owned(),
            from,
            key,
            ident,
            broke,
            added,
            kalem,
            deleted,
            renamed,
            created,
            folder,
        });
    }

    pub(super) fn effect_write(&mut self, dev: usize, file: u8, stale: bool, created_here: bool) {
        let id = self.ensure_pool(dev, file);
        let path = self.pool_path(dev, file).expect("the pool scene stands");
        let read = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .doc_read(&id)
            .expect("the pool scene reads");
        let (body, _marker) = self.append_marker(dev, read.body.as_bytes());
        let body = String::from_utf8(body).expect("markers keep UTF-8");
        if stale {
            let wrong = "0".repeat(read.hash.len().max(8));
            let outcome = self.devs[dev]
                .driver
                .as_mut()
                .expect("a joined driver writes")
                .project_mut()
                .doc_write(&id, &body, &wrong)
                .expect("a stale write answers");
            let WriteResult::Conflict { saved_to, .. } = outcome else {
                panic!("d{dev}: a stale write conflicts");
            };
            let again = self.devs[dev]
                .driver
                .as_ref()
                .expect("a joined driver reads")
                .project()
                .doc_read(&id)
                .expect("the pool scene reads");
            assert!(
                again.body == read.body,
                "d{dev}: a stale write changes nothing on disk"
            );
            let copy = std::fs::read(self.devs[dev].root.join(&saved_to))
                .expect("the conflict copy stands");
            let disk = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
            assert!(
                copy == disk,
                "d{dev}: the conflict copy keeps the disk text exactly"
            );
        }
        let read = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .doc_read(&id)
            .expect("the pool scene reads");
        let outcome = self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver writes")
            .project_mut()
            .doc_write(&id, &body, &read.hash)
            .expect("the write lands");
        assert!(
            matches!(outcome, WriteResult::Written { .. }),
            "d{dev}: the fresh write is written"
        );
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        self.record_act(
            dev,
            &path,
            None,
            &bytes,
            true,
            false,
            false,
            created_here,
            false,
        );
    }

    pub(super) fn effect_create(&mut self, dev: usize, file: u8) {
        if self.pool_id(dev, file).is_some() {
            self.effect_write(dev, file, false, false);
        } else {
            self.ensure_pool(dev, file);
            self.effect_write(dev, file, false, true);
            if let Some(act) = self.acts.last_mut() {
                act.created = true;
            }
        }
    }

    pub(super) fn effect_move(
        &mut self,
        dev: usize,
        file: u8,
        to: u8,
        forced: bool,
    ) -> Option<(String, String)> {
        let id = self.pool_id(dev, file)?;
        let from = self.pool_path(dev, file)?;
        if from.starts_with("trash/") {
            return None;
        }
        let manuscript = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver moves")
            .project()
            .binder_tree()
            .unwrap()
            .manuscript
            .id
            .clone();
        let parent = match to % 3 {
            0 => self.pool_folder(dev, 0),
            1 => self.pool_folder(dev, 1),
            _ => None,
        }
        .unwrap_or_else(|| manuscript.clone());
        let parent = if forced {
            let current = from.rsplit_once('/').map_or("", |(dir, _)| dir);
            let dir_of = |folder: &str| {
                let tree = self.devs[dev]
                    .driver
                    .as_ref()
                    .expect("a joined driver moves")
                    .project()
                    .binder_tree()
                    .unwrap();
                binder_find(&tree, folder).map(|node| node.path.clone())
            };
            [
                parent,
                self.pool_folder(dev, 0)
                    .unwrap_or_else(|| manuscript.clone()),
                self.pool_folder(dev, 1)
                    .unwrap_or_else(|| manuscript.clone()),
                manuscript.clone(),
            ]
            .into_iter()
            .find(|folder| dir_of(folder).is_some_and(|dir| dir != current))
            .unwrap_or(manuscript)
        } else {
            parent
        };
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver moves")
            .project_mut()
            .node_move(&id, &parent, 0)
            .expect("the scene moves");
        let path = self.pool_path(dev, file).expect("the moved scene stands");
        if path == from {
            return None;
        }
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        self.record_act(
            dev,
            &path,
            Some(from),
            &bytes,
            true,
            false,
            true,
            false,
            false,
        );
        let (key, _) = self.key_and_ident(&path, &bytes);
        Some((key.expect("a moved scene keys"), path))
    }

    pub(super) fn effect_move_folder(&mut self, dev: usize, folder: u8, to: u8, forced: bool) {
        let wanted = self.folders[(folder % 2) as usize].clone();
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver moves")
            .project()
            .binder_tree()
            .unwrap();
        let (id, from) = match binder_find(&tree, &wanted) {
            Some(node) => (node.id.clone(), node.path.clone()),
            None => return,
        };
        let fixed = match to % 3 {
            0 => "manuscript/ch1",
            1 => "manuscript/ch2",
            _ => "manuscript",
        };
        if !forced {
            self.move_folder_to(dev, &id, &from, fixed);
            return;
        }
        let name = from.rsplit('/').next().unwrap_or("");
        for target in [fixed, "manuscript/ch1", "manuscript/ch2", "manuscript"] {
            if target == from || target.starts_with(&format!("{from}/")) {
                continue;
            }
            if format!("{target}/{name}") == from {
                continue;
            }
            if self.move_folder_to(dev, &id, &from, target) {
                return;
            }
        }
        let other = self.folders[(1 - folder % 2) as usize].clone();
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver moves")
            .project()
            .binder_tree()
            .unwrap();
        let Some(node) = binder_find(&tree, &other) else {
            return;
        };
        if !node.path.starts_with(&format!("{from}/")) {
            return;
        }
        let other_id = node.id.clone();
        let other_from = node.path.clone();
        if !self.move_folder_to(dev, &other_id, &other_from, "manuscript") {
            return;
        }
        let tree = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver moves")
            .project()
            .binder_tree()
            .unwrap();
        let Some(node) = binder_find(&tree, &other) else {
            return;
        };
        let under = node.path.clone();
        self.move_folder_to(dev, &id, &from, &under);
    }

    pub(super) fn effect_rename_file(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let id = self.pool_id(dev, file).expect("the scene stands");
        let from = self.pool_path(dev, file).expect("the scene stands");
        let title = format!("P{dev}F{}R{}", file % POOL, self.op);
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver renames")
            .project_mut()
            .node_rename(&id, &title)
            .expect("the title changes");
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver renames")
            .project_mut()
            .node_rename_file(&id)
            .expect("the file matches");
        let path = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        if path != from {
            self.record_act(
                dev,
                &path,
                Some(from),
                &bytes,
                true,
                false,
                true,
                false,
                false,
            );
        }
    }

    pub(super) fn effect_trash(
        &mut self,
        dev: usize,
        file: u8,
        forced: bool,
    ) -> Option<(String, String)> {
        if !self.ensure_forced(dev, file, forced) {
            return None;
        }
        let id = self.pool_id(dev, file)?;
        let from = self.pool_path(dev, file)?;
        if from.starts_with("trash/") {
            return None;
        }
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver trashes")
            .project_mut()
            .node_trash(&id)
            .expect("the scene trashes");
        let path = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        self.record_act(
            dev,
            &path,
            Some(from),
            &bytes,
            true,
            false,
            true,
            false,
            false,
        );
        let (key, _) = self.key_and_ident(&path, &bytes);
        Some((key.expect("a trashed scene keys"), path))
    }

    pub(super) fn effect_restore(&mut self, dev: usize, file: u8, forced: bool) -> Option<String> {
        if !self.ensure_forced(dev, file, forced) {
            return None;
        }
        let id = self.pool_id(dev, file)?;
        let from = self.pool_path(dev, file)?;
        if !from.starts_with("trash/") {
            return None;
        }
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver restores")
            .project_mut()
            .node_restore(&id)
            .expect("the scene restores");
        let path = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        self.record_act(
            dev,
            &path,
            Some(from),
            &bytes,
            true,
            false,
            true,
            false,
            false,
        );
        let (key, _) = self.key_and_ident(&path, &bytes);
        Some(key.expect("a restored scene keys"))
    }

    pub(super) fn effect_delete_good(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let id = self.pool_id(dev, file).expect("the scene stands");
        let path = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        let markers = markers_of(&bytes);
        let (key, ident) = self.key_and_ident(&path, &bytes);
        if !path.starts_with("trash/") {
            self.devs[dev]
                .driver
                .as_mut()
                .expect("a joined driver trashes")
                .project_mut()
                .node_trash(&id)
                .expect("the scene trashes first");
        }
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver deletes")
            .project_mut()
            .trash_delete(&id)
            .expect("the scene deletes for good");
        self.pool[dev][(file % POOL) as usize] = None;
        self.acts.push(WriterAct {
            op: self.op,
            dev,
            path,
            from: None,
            key,
            ident,
            broke: false,
            added: BTreeSet::new(),
            kalem: true,
            deleted: true,
            renamed: false,
            created: false,
            folder: false,
        });
        if !markers.is_empty() {
            self.drops.push(ExemptDrop {
                op: self.op,
                dev,
                markers,
                cause: DropCause::Delete,
            });
        }
    }

    pub(super) fn effect_ext_idless(&mut self, dev: usize, file: u8) {
        let dir = self.pool_folder_path(dev, 0);
        let rel = format!("{dir}/ext{}.md", file % EXT_POOL);
        let abs = self.devs[dev].root.join(&rel);
        let novel = std::fs::read(&abs).is_err();
        let base = if novel {
            b"---\ntitle: Ext\n---\nAn outside note.\n".to_vec()
        } else {
            std::fs::read(&abs).unwrap()
        };
        let (bytes, _marker) = self.append_marker(dev, &base);
        self.ext_write(dev, &rel, &bytes);
        self.record_act(dev, &rel, None, &bytes, false, false, false, novel, false);
    }

    pub(super) fn effect_ext_strip(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let path = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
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
        let mut stripped = String::from("---\n---\n");
        for line in text.lines() {
            if !line.trim_start().starts_with("id:") {
                stripped.push_str(line);
                stripped.push('\n');
            }
        }
        let (stripped, _marker) = self.append_marker(dev, stripped.as_bytes());
        self.ext_write(dev, &path, &stripped);
        self.record_act(
            dev, &path, None, &stripped, false, false, false, false, false,
        );
    }

    pub(super) fn effect_ext_copy_scene(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let from = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&from)).unwrap();
        let dir = self.pool_folder_path(dev, 0);
        let to = format!("{dir}/copy{}.md", file % EXT_POOL);
        let novel = std::fs::read(self.devs[dev].root.join(&to)).is_err();
        if !novel {
            let occupant = std::fs::read(self.devs[dev].root.join(&to)).unwrap();
            let dropped: BTreeSet<Marker> = markers_of(&occupant)
                .difference(&markers_of(&bytes))
                .copied()
                .collect();
            if !dropped.is_empty() {
                self.drops.push(ExemptDrop {
                    op: self.op,
                    dev,
                    markers: dropped,
                    cause: DropCause::Delete,
                });
            }
        }
        self.ext_write(dev, &to, &bytes);
        self.record_act(dev, &to, None, &bytes, false, false, false, false, false);
    }

    pub(super) fn holds_id_rewrite(&self, dev: usize, old_key: &str) -> bool {
        self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device reports")
            .status()
            .key_notices
            .iter()
            .any(|notice| {
                notice
                    .key
                    .as_ref()
                    .is_some_and(|key| key.as_str() == old_key)
                    && notice.text == "another program rewrote the id line"
            })
    }

    pub(super) fn ext_rewrite_id(&mut self, dev: usize, file: u8) -> Option<(String, String)> {
        let path = self.pool_path(dev, file)?;
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        let old = id_line(&path, &bytes)?;
        let mut rng = SplitMix64::new(self.seed ^ (0xed1d + self.op as u64));
        let new = loop {
            let cand: String = (0..8)
                .map(|_| {
                    const B32: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
                    B32[rng.below(B32.len() as u64) as usize] as char
                })
                .collect();
            if cand != old {
                break cand;
            }
        };
        let text = String::from_utf8(bytes.clone()).expect("a scene is UTF-8");
        let mut rewritten = String::new();
        for line in text.split_inclusive('\n') {
            if line.trim_start().starts_with("id:") && !line.contains(&new) {
                let start = line.find(&old).expect("the id line holds the id");
                rewritten.push_str(&line[..start]);
                rewritten.push_str(&new);
                rewritten.push_str(&line[start + old.len()..]);
            } else {
                rewritten.push_str(line);
            }
        }
        assert!(
            rewritten.len() == bytes.len(),
            "d{dev}: an id swap keeps the size"
        );
        let (old_key, _) = self.key_and_ident(&path, &bytes);
        let old_key = old_key.expect("the scene keys before the swap");
        self.ext_write_keep_mtime(dev, &path, rewritten.as_bytes());
        self.record_act(
            dev,
            &path,
            None,
            rewritten.as_bytes(),
            false,
            false,
            false,
            false,
            false,
        );
        let mut seen = self.remote_snapshot();
        let mut held = false;
        for _ in 0..6 {
            self.drive_round(&mut seen);
            self.now += 5_000;
            held = self.holds_id_rewrite(dev, &old_key);
            if held {
                break;
            }
        }
        assert!(
            held,
            "d{dev} op{}: the kept-mtime rewrite is detected and held",
            self.op
        );
        Some((path, old_key))
    }

    pub(super) fn effect_ext_edit_id(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let Some((path, _old_key)) = self.ext_rewrite_id(dev, file) else {
            return;
        };
        let swapped = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        let id = id_line(&path, &swapped).expect("the swapped id reads");
        self.pool[dev][(file % POOL) as usize] = Some(id.clone());
        let read = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .doc_read(&id)
            .expect("the scene reads");
        let (body, _marker) = self.append_marker(dev, read.body.as_bytes());
        let body = String::from_utf8(body).expect("markers keep UTF-8");
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver writes")
            .project_mut()
            .doc_write(&id, &body, &read.hash)
            .expect("the releasing write lands");
        let released = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        self.record_act(
            dev, &path, None, &released, true, false, false, false, false,
        );
    }

    pub(super) fn effect_ext_templates(&mut self, dev: usize, file: u8) {
        let rel = format!("templates/t{}.md", file % EXT_POOL);
        let abs = self.devs[dev].root.join(&rel);
        let novel = std::fs::read(&abs).is_err();
        let base = if novel {
            b"---\ntitle: Template\n---\nA template.\n".to_vec()
        } else {
            std::fs::read(&abs).unwrap()
        };
        let (bytes, _marker) = self.append_marker(dev, &base);
        self.ext_write(dev, &rel, &bytes);
        self.record_act(dev, &rel, None, &bytes, false, false, false, novel, false);
    }

    pub(super) fn effect_ext_md_to_txt(&mut self, dev: usize, file: u8) {
        let stem = format!("research/m{}", file % EXT_POOL);
        let (from, to) =
            if std::fs::read(self.devs[dev].root.join(format!("{stem}.markdown"))).is_ok() {
                (format!("{stem}.markdown"), format!("{stem}.txt"))
            } else if std::fs::read(self.devs[dev].root.join(format!("{stem}.txt"))).is_ok() {
                (format!("{stem}.txt"), format!("{stem}.markdown"))
            } else {
                let rel = format!("{stem}.markdown");
                let (bytes, _marker) = self.append_marker(dev, b"---\ntitle: Note\n---\nA note.\n");
                self.ext_write(dev, &rel, &bytes);
                self.record_act(dev, &rel, None, &bytes, false, false, false, true, false);
                return;
            };
        let bytes = std::fs::read(self.devs[dev].root.join(&from)).unwrap();
        std::fs::rename(
            self.devs[dev].root.join(&from),
            self.devs[dev].root.join(&to),
        )
        .unwrap();
        let paths = [
            self.devs[dev].root.join(&from),
            self.devs[dev].root.join(&to),
        ];
        self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined device hears")
            .project()
            .handle_fs_events(&paths);
        self.ext_writes.push((self.op, dev, from.clone(), true));
        self.ext_writes.push((self.op, dev, to.clone(), true));
        self.record_act(
            dev,
            &to,
            Some(from),
            &bytes,
            false,
            false,
            true,
            false,
            false,
        );
    }

    pub(super) fn effect_ext_break(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let path = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        let markers = markers_of(&bytes);
        if !markers.is_empty() {
            self.drops.push(ExemptDrop {
                op: self.op,
                dev,
                markers,
                cause: DropCause::ExtBreak,
            });
        }
        let broken: Vec<u8> = bytes
            .iter()
            .map(|b| if *b == b'-' { b'~' } else { *b })
            .collect();
        let (broken, _marker) = self.append_marker(dev, &broken);
        self.ext_write(dev, &path, &broken);
        self.record_act(dev, &path, None, &broken, false, false, false, false, false);
    }

    pub(super) fn effect_ext_non_utf8(&mut self, dev: usize, file: u8) {
        let rel = format!("research/n{}.md", file % EXT_POOL);
        let abs = self.devs[dev].root.join(&rel);
        let novel = std::fs::read(&abs).is_err();
        let base = if novel {
            b"---\ntitle: Rusak\n---\nCatatan penting \xff\xfe\n".to_vec()
        } else {
            std::fs::read(&abs).unwrap()
        };
        let (bytes, _marker) = self.append_marker(dev, &base);
        self.ext_write(dev, &rel, &bytes);
        self.record_act(dev, &rel, None, &bytes, false, false, false, novel, false);
    }

    pub(super) fn effect_ext_new_dir(&mut self, dev: usize, file: u8) {
        let rel = format!(
            "manuscript/extdir{}/scene{}.md",
            file % EXT_POOL,
            file % EXT_POOL
        );
        let abs = self.devs[dev].root.join(&rel);
        let novel = std::fs::read(&abs).is_err();
        let base = if novel {
            b"---\ntitle: Ext\n---\nAn outside note.\n".to_vec()
        } else {
            std::fs::read(&abs).unwrap()
        };
        let (bytes, _marker) = self.append_marker(dev, &base);
        self.ext_write(dev, &rel, &bytes);
        self.record_act(dev, &rel, None, &bytes, false, false, false, novel, false);
    }

    pub(super) fn effect_ext_lock(&mut self, dev: usize) {
        if self.locked_done {
            return;
        }
        self.locked_done = true;
        let rel = format!("{}/locked.md", self.lock_folder_path(dev));
        let (bytes, _marker) = self.append_marker(dev, b"---\ntitle: Locked\n---\nHeld.\n");
        let abs = self.devs[dev].root.join(&rel);
        let before = std::fs::read(&abs).ok();
        std::fs::write(&abs, &bytes).unwrap();
        let dir = abs.parent().expect("the locked file sits in a folder");
        self.lock_guard.lock(&abs, dir);
        self.report_ext(dev, &abs);
        let changed = before.as_deref() != Some(bytes.as_slice());
        self.ext_writes.push((self.op, dev, rel.clone(), changed));
        self.record_act(dev, &rel, None, &bytes, false, false, false, true, false);
        self.locked_bytes = Some(bytes);
        self.locked[dev].insert(rel);
    }

    pub(super) fn effect_ext_unlock(&mut self, dev: usize) {
        if !self.locked_done || self.unlocked {
            return;
        }
        self.unlocked = true;
        let rel = format!("{}/locked.md", self.lock_folder_path(dev));
        let abs = self.devs[dev].root.join(&rel);
        let dir = abs.parent().expect("the locked file sits in a folder");
        self.lock_guard.unlock(&abs, dir);
        self.locked[dev].remove(&rel);
        self.report_ext(dev, &abs);
    }

    pub(super) fn effect_ext_revisions(&mut self, dev: usize) {
        let rel = format!(".kalem/revisions/r{}/baseline.md", self.op);
        let bytes = b"---\ntitle: Baseline\n---\nThe round's text.\n".to_vec();
        self.ext_write(dev, &rel, &bytes);
        self.record_act(dev, &rel, None, &bytes, false, false, false, true, false);
        self.revisions.push((self.op, dev, rel));
    }

    pub(super) fn effect_closed_copy(&mut self, dev: usize, file: u8, forced: bool) {
        if !self.ensure_forced(dev, file, forced) {
            return;
        }
        let from = self.pool_path(dev, file).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&from)).unwrap();
        let to = format!("trash/zzzclosed{}.md", file % EXT_POOL);
        let occupant = std::fs::read(self.devs[dev].root.join(&to)).ok();
        self.close(dev);
        let abs = self.devs[dev].root.join(&to);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&abs, &bytes).unwrap();
        self.reopen(dev);
        if let Some(occupant) = occupant {
            let dropped: BTreeSet<Marker> = markers_of(&occupant)
                .difference(&markers_of(&bytes))
                .copied()
                .collect();
            if !dropped.is_empty() {
                self.drops.push(ExemptDrop {
                    op: self.op,
                    dev,
                    markers: dropped,
                    cause: DropCause::Delete,
                });
            }
        }
        self.record_act(dev, &to, None, &bytes, false, false, false, false, false);
    }

    pub(super) fn effect_hook_dead(&mut self, dev: usize) {
        use std::sync::Arc as StdArc;
        let id = self.ensure_pool(dev, 0);
        let driver = self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver dies");
        driver.project().disk_subscribe(
            StdArc::new(|_| panic!("a scheduler bug must not fail the write")),
            StdArc::new(|_| {}),
        );
        let read = self.devs[dev]
            .driver
            .as_ref()
            .expect("a joined driver reads")
            .project()
            .doc_read(&id)
            .expect("the scene reads");
        let (body, _marker) = self.append_marker(dev, read.body.as_bytes());
        let body = String::from_utf8(body).expect("markers keep UTF-8");
        self.devs[dev]
            .driver
            .as_mut()
            .expect("a joined driver writes")
            .project_mut()
            .doc_write(&id, &body, &read.hash)
            .expect("the kill write lands");
        assert!(
            self.devs[dev]
                .driver
                .as_ref()
                .expect("a joined driver died")
                .project()
                .disk_hooks_dead(),
            "d{dev}: the hook died"
        );
        let path = self.pool_path(dev, 0).expect("the scene stands");
        let bytes = std::fs::read(self.devs[dev].root.join(&path)).unwrap();
        let novel = !self.prior_live[dev].contains_key(&path);
        self.record_act(dev, &path, None, &bytes, true, false, false, novel, false);
    }
}
