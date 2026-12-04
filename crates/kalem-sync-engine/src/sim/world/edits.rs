use super::*;

impl World {
    pub(super) fn append_marker(&mut self, dev: usize, bytes: &[u8]) -> (Vec<u8>, Marker) {
        let n = self.devices[dev].edits;
        self.devices[dev].edits += 1;
        let marker = Marker { dev: dev as u8, n };
        let eol = device_eol(dev, n);
        let mut out = bytes.to_vec();
        out.extend_from_slice(format!("m:{}.{}{}", marker.dev, marker.n, eol).as_bytes());
        (out, marker)
    }

    pub(super) fn key_and_ident(
        &self,
        path: &str,
        bytes: &[u8],
    ) -> (Option<String>, Option<String>) {
        let ident = sim_id_line(path, bytes).map(|id| id.as_str().to_owned());
        let of = if !sim_scope(path) {
            IdentOf::Out
        } else {
            match sim_id_line(path, bytes) {
                Some(id) => IdentOf::Id(id),
                None => IdentOf::NoId,
            }
        };
        let key = self.keys.key_of(path, &of).as_str().to_owned();
        (Some(key), ident)
    }

    pub(super) fn write_file(&mut self, dev: usize, path: &str, bytes: Vec<u8>, kalem: bool) {
        let added = markers_of(&bytes)
            .difference(&self.live_markers(dev))
            .copied()
            .collect();
        let landing = self.devices[dev].local.respell(path);
        if !kalem && let Some(before) = self.devices[dev].local.get(&landing) {
            let dropped: BTreeSet<Marker> = markers_of(before)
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
        let (key, ident) = self.key_and_ident(path, &bytes);
        let broke = !kalem && crate::sim::oracle::looks_broken(path, &bytes);
        let at = self.dev_at(dev);
        let origin = if kalem { Origin::Kalem } else { Origin::Other };
        self.devices[dev].local.write(at, path, bytes, origin);
        if kalem {
            self.stats_dirty = true;
        }
        self.acts.push(WriterAct {
            op: self.op,
            dev,
            path: path.to_owned(),
            from: None,
            key,
            ident,
            broke,
            added,
            kalem,
            deleted: false,
            renamed: false,
            created: false,
            folder: false,
        });
        self.poll(dev);
    }

    pub(super) fn resolve_live(&self, dev: usize, path: &str) -> String {
        if self.devices[dev].local.get(path).is_some() {
            return path.to_owned();
        }
        if !self.devices[dev].local.is_case_insensitive() {
            return path.to_owned();
        }
        let folded = fold_path(path);
        let mut cands: Vec<String> = self.devices[dev]
            .local
            .list_prefix("")
            .into_iter()
            .filter(|cand| fold_path(cand) == folded)
            .collect();
        cands.sort();
        cands.into_iter().next().unwrap_or_else(|| path.to_owned())
    }

    pub(super) fn edit_pool(&mut self, dev: usize, file: u8, kalem: bool) {
        let path = self.resolve_live(dev, &pool_path(file));
        let bytes = match self.devices[dev].local.get(&path) {
            Some(found) => found.to_vec(),
            None => scene_bytes(Some(&pool_ident(file)), &[], device_eol(dev, 0)),
        };
        let (bytes, marker) = self.append_marker(dev, &bytes);
        self.write_file(dev, &path, bytes, kalem);
        let _ = marker;
    }

    pub(in crate::sim) fn delete_good(&mut self, dev: usize, path: &str, kalem: bool) {
        let markers = match self.devices[dev].local.get(path) {
            Some(bytes) => markers_of(bytes),
            None => BTreeSet::new(),
        };
        let (key, ident) = match self.devices[dev].local.get(path) {
            Some(bytes) => {
                let bytes = bytes.to_vec();
                self.key_and_ident(path, &bytes)
            }
            None => (None, None),
        };
        let at = self.dev_at(dev);
        let origin = if kalem { Origin::Kalem } else { Origin::Other };
        self.devices[dev].local.delete(at, path, origin);
        if kalem {
            self.stats_dirty = true;
        }
        self.acts.push(WriterAct {
            op: self.op,
            dev,
            path: path.to_owned(),
            from: None,
            key,
            ident,
            broke: false,
            added: BTreeSet::new(),
            kalem,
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
        self.poll(dev);
    }

    pub(in crate::sim) fn rename_file(&mut self, dev: usize, from: &str, to: &str, kalem: bool) {
        if self.devices[dev].local.get(from).is_none() || from == to {
            return;
        }
        let to = if kalem && self.devices[dev].local.get(to).is_some() {
            self.free_name(dev, to)
        } else {
            to.to_owned()
        };
        if !kalem && self.devices[dev].local.get(&to).is_some() {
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
        let at = self.dev_at(dev);
        let origin = if kalem { Origin::Kalem } else { Origin::Other };
        self.devices[dev].local.rename(at, from, &to, origin);
        let landing = self.devices[dev].local.respell(&to);
        let (key, ident) = match self.devices[dev].local.get(&landing) {
            Some(bytes) => {
                let bytes = bytes.to_vec();
                self.key_and_ident(&to, &bytes)
            }
            None => (None, None),
        };
        self.acts.push(WriterAct {
            op: self.op,
            dev,
            path: to.clone(),
            from: Some(from.to_owned()),
            key,
            ident,
            broke: false,
            added: BTreeSet::new(),
            kalem,
            deleted: false,
            renamed: true,
            created: false,
            folder: false,
        });
        self.poll(dev);
    }

    fn free_name(&self, dev: usize, to: &str) -> String {
        let (dir, name) = to
            .rsplit_once('/')
            .map_or(("", to), |(dir, name)| (dir, name));
        let (stem, ext) = name
            .rsplit_once('.')
            .map_or((name, ""), |(stem, ext)| (stem, ext));
        for n in 2..1000 {
            let cand = if ext.is_empty() {
                format!("{dir}/{stem}-{n}")
            } else {
                format!("{dir}/{stem}-{n}.{ext}")
            };
            if self.devices[dev].local.get(&cand).is_none() {
                return cand;
            }
        }
        to.to_owned()
    }

    pub(super) fn key_for(&mut self, file: u8) -> Option<Key> {
        let mut keys = Vec::new();
        let mut after = None;
        loop {
            let page = self.remote.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after,
            });
            let Ok(Reply::Listed { items, next, .. }) = page else {
                return None;
            };
            for item in items {
                keys.push(item.key);
            }
            match next {
                Some(key) => after = Some(key),
                None => break,
            }
        }
        keys.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        if keys.is_empty() {
            return None;
        }
        Some(keys[file as usize % keys.len()].clone())
    }
}
