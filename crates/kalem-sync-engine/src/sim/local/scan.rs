use super::*;

impl MemLocal {
    fn adopt_bytes(path: &str, bytes: &[u8], id: &str) -> Vec<u8> {
        let name = path.rsplit('/').next().unwrap_or(path);
        if name == "_folder.yaml" {
            return adopt_yaml(bytes, id);
        }
        adopt_doc(bytes, id)
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 237 lines and complexity 31"
    )]
    pub(super) fn scan(&mut self, scope: &Scope, opaque: &Opaque) -> LocalView {
        let adopted_from = self.adoptions.len();
        let mut parsed: BTreeMap<String, Option<String>> = BTreeMap::new();
        for (path, file) in &self.files {
            if !in_scope(path) || self.torn.contains(path) {
                continue;
            }
            let name = path.rsplit('/').next().unwrap_or(path);
            let parse = if name == "_folder.yaml" {
                parse_folder(&file.bytes)
            } else {
                parse_doc(&file.bytes)
            };
            match parse {
                Parsed::Ok(id) => {
                    parsed.insert(path.clone(), id);
                }
                Parsed::Plain => {
                    parsed.insert(path.clone(), None);
                }
                Parsed::Fail => {}
            }
        }
        let mut found: Vec<Found> = Vec::new();
        let mut skipped: BTreeMap<String, Option<String>> = BTreeMap::new();
        for (path, file) in &self.files {
            if !in_scope(path) {
                continue;
            }
            let line = if self.torn.contains(path) {
                None
            } else {
                id_line(path, &file.bytes)
            };
            match parsed.get(path) {
                Some(id) => found.push(Found {
                    path: path.clone(),
                    parsed: id.clone(),
                    line,
                    kept: false,
                }),
                None => match self.prev.as_ref().and_then(|prev| prev.get(path)) {
                    Some(node) => found.push(Found {
                        path: path.clone(),
                        parsed: node.last_good.clone(),
                        line,
                        kept: true,
                    }),
                    None => {
                        skipped.insert(path.clone(), line);
                    }
                },
            }
        }
        let all: BTreeSet<String> = found.iter().filter_map(|f| f.parsed.clone()).collect();
        let held: BTreeMap<&str, &str> = self
            .prev
            .as_ref()
            .map(|prev| {
                prev.iter()
                    .map(|(path, node)| (node.node.as_str(), path.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by_cached_key(|i| {
            let f = &found[*i];
            let held_here = f
                .parsed
                .as_ref()
                .is_some_and(|id| held.get(id.as_str()) == Some(&f.path.as_str()));
            (!held_here, path_key(&f.path))
        });
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut ids: Vec<String> = vec![String::new(); found.len()];
        for i in order {
            if let Some(id) = found[i].parsed.clone()
                && seen.insert(id.clone())
            {
                ids[i] = id;
                continue;
            }
            let fallback = self
                .prev
                .as_ref()
                .and_then(|prev| prev.get(&found[i].path))
                .map(|node| node.node.clone())
                .filter(|id| Ident::parse(id).is_some() && !all.contains(id) && !seen.contains(id));
            let id = fallback.unwrap_or_else(|| {
                let mut taken = all.clone();
                taken.extend(seen.iter().cloned());
                self.fresh_id(&taken)
            });
            seen.insert(id.clone());
            if !found[i].kept {
                let path = found[i].path.clone();
                let hash = B3::of(&self.files[&path].bytes);
                let held_opaque = held_opaque(opaque, &path, &hash);
                if !held_opaque && !self.files[&path].locked {
                    self.adoptions.push(AdoptedFile {
                        path: path.clone(),
                        id: id.clone(),
                        before: hash,
                    });
                    let bytes = Self::adopt_bytes(&path, &self.files[&path].bytes, &id);
                    self.files.get_mut(&path).expect("a found file").bytes = bytes;
                    self.dirty.insert(path.clone());
                    self.queue_reacting(path);
                    found[i].parsed = Some(id.clone());
                    found[i].line = Some(id.clone());
                }
            }
            ids[i] = id;
        }
        let mut next_prev: BTreeMap<String, PrevNode> = BTreeMap::new();
        let mut entries: BTreeMap<String, LocalEntry> = BTreeMap::new();
        for (i, f) in found.iter().enumerate() {
            let file = &self.files[&f.path];
            let unreadable = self.torn.contains(&f.path);
            let entry = if f.kept {
                let kept = self
                    .prev
                    .as_ref()
                    .and_then(|prev| prev.get(&f.path))
                    .and_then(|node| node.last_good.clone());
                next_prev.insert(
                    f.path.clone(),
                    PrevNode {
                        node: ids[i].clone(),
                        last_good: kept.clone(),
                    },
                );
                LocalEntry {
                    size: file.bytes.len() as u64,
                    blake3: if unreadable {
                        None
                    } else {
                        Some(B3::of(&file.bytes))
                    },
                    ident: IdentOf::Unparseable {
                        ident: kept.map(|id| ident(&id)),
                    },
                }
            } else {
                next_prev.insert(
                    f.path.clone(),
                    PrevNode {
                        node: ids[i].clone(),
                        last_good: f.parsed.clone(),
                    },
                );
                let ident = match (&f.parsed, &f.line) {
                    (Some(parsed), Some(line)) if parsed == line && *line == ids[i] => {
                        IdentOf::Id(ident(&ids[i]))
                    }
                    (None, None) => IdentOf::NoId,
                    (_, line) => IdentOf::Unparseable {
                        ident: line.as_ref().map(|id| ident(id)),
                    },
                };
                LocalEntry {
                    size: file.bytes.len() as u64,
                    blake3: if unreadable {
                        None
                    } else {
                        Some(B3::of(&file.bytes))
                    },
                    ident,
                }
            };
            entries.insert(f.path.clone(), entry);
        }
        for (path, line) in &skipped {
            let file = &self.files[path];
            entries.insert(
                path.clone(),
                LocalEntry {
                    size: file.bytes.len() as u64,
                    blake3: if self.torn.contains(path) {
                        None
                    } else {
                        Some(B3::of(&file.bytes))
                    },
                    ident: IdentOf::Unparseable {
                        ident: line.as_ref().map(|id| ident(id)),
                    },
                },
            );
        }
        self.prev = Some(next_prev);
        self.torn.clear();
        let mut files: BTreeMap<String, LocalEntry> = BTreeMap::new();
        let report: BTreeSet<String> = match scope {
            Scope::All => entries.keys().cloned().collect(),
            Scope::Touched(touched) => touched.union(&self.dirty).cloned().collect(),
        };
        for path in &report {
            self.dirty.remove(path);
            if path.starts_with(".kalem/kept/") {
                continue;
            }
            if let Some(entry) = entries.get(path) {
                files.insert(path.clone(), entry.clone());
            } else if let Some(file) = self.files.get(path) {
                files.insert(
                    path.clone(),
                    LocalEntry {
                        size: file.bytes.len() as u64,
                        blake3: self.readable_hash(path, file),
                        ident: IdentOf::Out,
                    },
                );
            }
        }
        if matches!(scope, Scope::All) {
            for (path, file) in &self.files {
                if path.starts_with(".kalem/kept/") || files.contains_key(path) {
                    continue;
                }
                files.insert(
                    path.clone(),
                    LocalEntry {
                        size: file.bytes.len() as u64,
                        blake3: self.readable_hash(path, file),
                        ident: IdentOf::Out,
                    },
                );
            }
            self.dirty.clear();
        }
        LocalView {
            files,
            stashes: self.stash_list(),
            project_id: self.project_id.clone(),
            complete: true,
            case_insensitive: self.case_insensitive,
            adopted: self.adoptions[adopted_from..].to_vec(),
        }
    }

    pub(super) fn readable_hash(&self, path: &str, file: &MemFile) -> Option<B3> {
        if self.torn.contains(path) {
            None
        } else {
            Some(B3::of(&file.bytes))
        }
    }

    pub(super) fn stash_list(&self) -> BTreeMap<Key, B3> {
        let mut out = BTreeMap::new();
        for (path, file) in &self.files {
            let Some(name) = path.strip_prefix(".kalem/kept/stash/") else {
                continue;
            };
            if name.contains('/') {
                continue;
            }
            if let Some(key) = Key::parse(&format!("f/{name}")) {
                out.insert(key, B3::of(&file.bytes));
            }
        }
        out
    }
}
