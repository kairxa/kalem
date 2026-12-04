use super::*;

fn stamp_json(stamp: &Stamp) -> serde_json::Value {
    serde_json::Value::Array(vec![
        serde_json::Value::from(stamp.counter),
        serde_json::Value::from(stamp.device.as_str()),
    ])
}

fn entry_json(entry: &Entry) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        "path".to_owned(),
        serde_json::Value::from(entry.path.as_str()),
    );
    map.insert(
        "version".to_owned(),
        serde_json::Value::from(entry.version.as_str()),
    );
    map.insert("stamp".to_owned(), stamp_json(&entry.stamp));
    map.insert(
        "base".to_owned(),
        match &entry.base {
            Base::Live { blake3, size } => {
                let mut base = serde_json::Map::new();
                base.insert(
                    "blake3".to_owned(),
                    serde_json::Value::from(blake3.to_b64url()),
                );
                base.insert("size".to_owned(), serde_json::Value::from(*size));
                serde_json::Value::Object(base)
            }
            Base::Tomb => serde_json::Value::from("tomb"),
        },
    );
    map.insert(
        "ident".to_owned(),
        entry
            .ident
            .as_ref()
            .map_or(serde_json::Value::Null, |ident| {
                serde_json::Value::from(ident.as_str())
            }),
    );
    map.insert(
        "sealedSize".to_owned(),
        entry
            .sealed_size
            .map_or(serde_json::Value::Null, serde_json::Value::from),
    );
    serde_json::Value::Object(map)
}

fn pending_json(pending: &Pending) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        "version".to_owned(),
        serde_json::Value::from(pending.version.as_str()),
    );
    map.insert(
        "hold".to_owned(),
        match &pending.hold {
            None => serde_json::Value::Null,
            Some(PendingHold::NeedsUpdate { app }) => {
                let mut hold = serde_json::Map::new();
                hold.insert(
                    "needsUpdate".to_owned(),
                    serde_json::Value::from(app.as_str()),
                );
                serde_json::Value::Object(hold)
            }
            Some(PendingHold::Unopenable) => {
                let mut hold = serde_json::Map::new();
                hold.insert("unopenable".to_owned(), serde_json::Value::from(true));
                serde_json::Value::Object(hold)
            }
            Some(PendingHold::Frozen) => {
                let mut hold = serde_json::Map::new();
                hold.insert("frozen".to_owned(), serde_json::Value::from(true));
                serde_json::Value::Object(hold)
            }
            Some(PendingHold::Unparseable) => {
                let mut hold = serde_json::Map::new();
                hold.insert("unparseable".to_owned(), serde_json::Value::from(true));
                serde_json::Value::Object(hold)
            }
        },
    );
    serde_json::Value::Object(map)
}

fn applying_json(applying: &Applying) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        "version".to_owned(),
        serde_json::Value::from(applying.version.as_str()),
    );
    map.insert("stamp".to_owned(), stamp_json(&applying.stamp));
    map.insert(
        "states".to_owned(),
        serde_json::Value::Array(
            applying
                .states
                .iter()
                .map(|(path, hash)| {
                    serde_json::Value::Array(vec![
                        serde_json::Value::from(path.as_str()),
                        hash.map_or(serde_json::Value::Null, |found| {
                            serde_json::Value::from(found.to_b64url())
                        }),
                    ])
                })
                .collect(),
        ),
    );
    map.insert("place".to_owned(), serde_json::Value::from(applying.place));
    map.insert("own".to_owned(), serde_json::Value::Bool(true));
    serde_json::Value::Object(map)
}

fn park_json(key: &Key, lane: &Lane, park: &Park) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("key".to_owned(), serde_json::Value::from(key.as_str()));
    map.insert(
        "lane".to_owned(),
        serde_json::Value::from(match lane {
            Lane::Writes => "writes",
            Lane::Reads => "reads",
        }),
    );
    map.insert("status".to_owned(), serde_json::Value::from(park.status));
    map.insert(
        "max".to_owned(),
        park.max
            .map_or(serde_json::Value::Null, serde_json::Value::from),
    );
    map.insert("app".to_owned(), serde_json::Value::from(park.app.as_str()));
    serde_json::Value::Object(map)
}

fn pause_json(pause: &Pause) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    match pause {
        Pause::BulkDelete { keys } => {
            let mut bulk = serde_json::Map::new();
            bulk.insert(
                "keys".to_owned(),
                serde_json::Value::Array(
                    keys.iter()
                        .map(|key| serde_json::Value::from(key.as_str()))
                        .collect(),
                ),
            );
            map.insert("bulkDelete".to_owned(), serde_json::Value::Object(bulk));
        }
        Pause::FirstSync { n } => {
            let mut first = serde_json::Map::new();
            first.insert("n".to_owned(), serde_json::Value::from(*n));
            map.insert("firstSync".to_owned(), serde_json::Value::Object(first));
        }
        Pause::DifferentBook => {
            map.insert("differentBook".to_owned(), serde_json::Value::from(true));
        }
        Pause::NoResend { status, app } => {
            let mut no = serde_json::Map::new();
            no.insert("status".to_owned(), serde_json::Value::from(*status));
            no.insert("app".to_owned(), serde_json::Value::from(app.as_str()));
            map.insert("noResend".to_owned(), serde_json::Value::Object(no));
        }
    }
    serde_json::Value::Object(map)
}

impl SyncState {
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut top = serde_json::Map::new();
        top.insert("format".to_owned(), serde_json::Value::from(FORMAT));
        if self.provisional {
            top.insert("provisional".into(), serde_json::Value::Bool(true));
        }
        if self.history != HistoryState::default() {
            top.insert("historyRead".into(), self.history.to_value());
        }
        top.insert(
            "device".to_owned(),
            serde_json::Value::from(self.device.as_str()),
        );
        top.insert("lamport".to_owned(), serde_json::Value::from(self.lamport));
        top.insert("lease".to_owned(), serde_json::Value::from(self.lease));
        top.insert(
            "cursor".to_owned(),
            self.cursor
                .as_ref()
                .map_or(serde_json::Value::Null, |cursor| {
                    serde_json::Value::from(cursor.as_str())
                }),
        );
        top.insert(
            "entries".to_owned(),
            serde_json::Value::Object(
                self.entries
                    .iter()
                    .map(|(key, entry)| (key.as_str().to_owned(), entry_json(entry)))
                    .collect(),
            ),
        );
        top.insert(
            "pending".to_owned(),
            serde_json::Value::Object(
                self.pending
                    .iter()
                    .map(|(key, pending)| (key.as_str().to_owned(), pending_json(pending)))
                    .collect(),
            ),
        );
        top.insert(
            "applying".to_owned(),
            serde_json::Value::Object(
                self.applying
                    .iter()
                    .map(|(key, applying)| (key.as_str().to_owned(), applying_json(applying)))
                    .collect(),
            ),
        );
        top.insert(
            "strays".to_owned(),
            serde_json::Value::Object(
                self.strays
                    .iter()
                    .map(|(path, size)| (path.clone(), serde_json::Value::from(*size)))
                    .collect(),
            ),
        );
        top.insert(
            "parked".to_owned(),
            serde_json::Value::Array(
                self.parked
                    .iter()
                    .map(|((key, lane), park)| park_json(key, lane, park))
                    .collect(),
            ),
        );
        top.insert(
            "pause".to_owned(),
            self.pause
                .as_ref()
                .map_or(serde_json::Value::Null, pause_json),
        );
        top.insert(
            "bulkKeep".to_owned(),
            serde_json::Value::Array(
                self.bulk_keep
                    .iter()
                    .map(|key| serde_json::Value::from(key.as_str()))
                    .collect(),
            ),
        );
        top.insert(
            "opaqueHold".to_owned(),
            serde_json::Value::Array(
                self.opaque_hold
                    .iter()
                    .map(|key| serde_json::Value::from(key.as_str()))
                    .collect(),
            ),
        );
        top.insert(
            "eolForms".to_owned(),
            serde_json::Value::Object(
                self.eol_forms
                    .iter()
                    .map(|(hash, [lf, crlf])| {
                        (
                            hash.to_b64url(),
                            serde_json::Value::Array(vec![
                                serde_json::Value::from(lf.to_b64url()),
                                serde_json::Value::from(crlf.to_b64url()),
                            ]),
                        )
                    })
                    .collect(),
            ),
        );
        top.insert(
            "adoptedReports".to_owned(),
            serde_json::Value::Object(
                self.adopted_reports
                    .iter()
                    .map(|(path, reported)| {
                        let mut one = serde_json::Map::new();
                        one.insert(
                            "id".to_owned(),
                            serde_json::Value::from(reported.id.clone()),
                        );
                        one.insert(
                            "before".to_owned(),
                            serde_json::Value::from(reported.before.to_b64url()),
                        );
                        (path.clone(), serde_json::Value::Object(one))
                    })
                    .collect(),
            ),
        );
        if let Some(first_sync) = &self.first_sync {
            top.insert("firstSyncDecision".to_owned(), first_sync_json(first_sync));
        }
        if !self.first_sync_cleanup.is_empty() {
            let files: Vec<_> = self
                .first_sync_cleanup
                .iter()
                .map(|(key, hash)| (key.as_str(), hash.to_b64url()))
                .collect();
            top.insert("firstSyncCleanup".to_owned(), serde_json::json!(files));
        }
        if !self.remote_missing.is_empty() {
            let keys: Vec<_> = self.remote_missing.iter().map(Key::as_str).collect();
            top.insert("remoteMissing".to_owned(), serde_json::json!(keys));
        }
        with_activity(top, &self.activity)
    }
}

fn with_activity(
    mut top: serde_json::Map<String, serde_json::Value>,
    activity: &VaultActivity,
) -> String {
    if let Some(block) = activity.to_value() {
        top.insert("activity".to_owned(), block);
    }
    let text = to_text(top);
    match activity.newer_text() {
        Some(newer) => with_raw_field(text, "activity", newer),
        None => text,
    }
}

fn with_raw_field(mut text: String, field: &str, raw: &str) -> String {
    if text.pop() != Some('}') {
        return String::new();
    }
    if !text.ends_with('{') {
        text.push(',');
    }
    text.push_str(&serde_json::Value::from(field).to_string());
    text.push(':');
    text.push_str(raw);
    text.push('}');
    text
}

fn first_sync_json(decision: &FirstSyncDecision) -> serde_json::Value {
    use crate::plan::FirstSyncAnswer;
    let answer = decision.answer.map(|choice| match choice {
        FirstSyncAnswer::KeepBoth => "keepBoth",
        FirstSyncAnswer::UseSynced => "useSynced",
        FirstSyncAnswer::UseThis => "useThis",
    });
    let compared: Vec<_> = decision
        .compared
        .iter()
        .map(|row| {
            serde_json::json!({
                "localKey": row.local_key,
                "localPath": row.local_path,
                "localHash": row.local_hash,
                "remoteKey": row.remote_key,
                "remotePath": row.remote_path,
                "remoteVersion": row.remote_version,
                "remoteHash": row.remote_hash,
                "tomb": row.tomb,
            })
        })
        .collect();
    let replacements: serde_json::Map<_, _> = decision
        .replacements
        .iter()
        .map(|(key, staged)| {
            (
                key.clone(),
                serde_json::json!({
                    "stamp": [staged.tomb_counter, staged.tomb_device],
                    "path": staged.path,
                    "size": staged.size,
                    "ident": staged.ident,
                }),
            )
        })
        .collect();
    serde_json::json!({ "answer": answer, "compared": compared, "replacements": replacements })
}
