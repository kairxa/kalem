use super::*;

fn device() -> DeviceId {
    DeviceId::parse("abcdefgh").expect("a test device")
}

fn stamp() -> Stamp {
    Stamp {
        counter: 3,
        device: device(),
    }
}

fn file_key(id: &str) -> Key {
    Key::parse(&format!("f/{id}")).expect("a test key")
}

fn full_state() -> SyncState {
    let live = file_key(&"a".repeat(26));
    let tomb = file_key(&format!("{}e", "a".repeat(25)));
    SyncState {
        device: device(),
        lamport: 12,
        lease: 64,
        cursor: Some(Cursor::new("cursor-9".to_owned())),
        entries: BTreeMap::from([
            (
                live.clone(),
                Entry {
                    path: "manuscript/scene.md".to_owned(),
                    version: Version::new("1043".to_owned()),
                    stamp: stamp(),
                    base: Base::Live {
                        blake3: B3::of(b"hello"),
                        size: 5,
                    },
                    ident: Ident::parse("k7f3q2xd"),
                    sealed_size: Some(128),
                },
            ),
            (
                tomb,
                Entry {
                    path: "manuscript/old.md".to_owned(),
                    version: Version::new("1044".to_owned()),
                    stamp: stamp(),
                    base: Base::Tomb,
                    ident: Ident::parse("ended"),
                    sealed_size: None,
                },
            ),
        ]),
        pending: BTreeMap::from([
            (
                live.clone(),
                Pending {
                    version: Version::new("1045".to_owned()),
                    hold: None,
                },
            ),
            (
                file_key(&format!("{}i", "a".repeat(25))),
                Pending {
                    version: Version::new("7".to_owned()),
                    hold: Some(PendingHold::NeedsUpdate {
                        app: "1.2.3".to_owned(),
                    }),
                },
            ),
            (
                file_key(&format!("{}m", "a".repeat(25))),
                Pending {
                    version: Version::new("8".to_owned()),
                    hold: Some(PendingHold::Unopenable),
                },
            ),
            (
                file_key(&format!("{}q", "a".repeat(25))),
                Pending {
                    version: Version::new("9".to_owned()),
                    hold: Some(PendingHold::Frozen),
                },
            ),
            (
                file_key(&format!("{}u", "a".repeat(25))),
                Pending {
                    version: Version::new("10".to_owned()),
                    hold: Some(PendingHold::Unparseable),
                },
            ),
        ]),
        applying: BTreeMap::from([(
            live.clone(),
            Applying {
                version: Version::new("1045".to_owned()),
                stamp: stamp(),
                states: vec![
                    ("manuscript/scene.md".to_owned(), Some(B3::of(b"hello"))),
                    ("manuscript/moved.md".to_owned(), None),
                ],
                place: true,
            },
        )]),
        strays: BTreeMap::from([("research/broken.md".to_owned(), 41u64)]),
        parked: BTreeMap::from([
            (
                (live, Lane::Writes),
                Park {
                    status: 413,
                    max: Some(100),
                    app: "1.2.3".to_owned(),
                },
            ),
            (
                (
                    Key::parse(&format!("b/{}", "e".repeat(25) + "a")).expect("a blob key"),
                    Lane::Reads,
                ),
                Park {
                    status: 400,
                    max: None,
                    app: "1.2.3".to_owned(),
                },
            ),
        ]),
        pause: None,
        bulk_keep: BTreeSet::new(),
        opaque_hold: BTreeSet::from([file_key(&format!("{}y", "a".repeat(25)))]),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: BTreeMap::new(),
        eol_forms: BTreeMap::new(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    }
}

#[test]
fn l35_legacy_receipts_are_dropped_at_load() {
    let mut state = full_state();
    let mut mixed = state.applying.values().next().unwrap().clone();
    mixed.place = false;
    mixed.states.extend([
        ("manuscript/scene.md".to_owned(), None),
        ("manuscript/scene.md".to_owned(), Some(B3::of(b"unrelated"))),
    ]);
    let mut duplicate = mixed.clone();
    duplicate.states = mixed.states[2..].to_vec();
    state
        .applying
        .insert(file_key(&format!("{}e", "a".repeat(25))), mixed);
    state
        .applying
        .insert(file_key(&format!("{}i", "a".repeat(25))), duplicate);
    assert_eq!(SyncState::parse(state.to_json().as_bytes()).unwrap(), state);
    let mut legacy: serde_json::Value = serde_json::from_str(&state.to_json()).unwrap();
    for receipt in legacy["applying"].as_object_mut().unwrap().values_mut() {
        receipt.as_object_mut().unwrap().remove("own");
    }
    let (recovered, dropped) =
        SyncState::parse_with_migration_stats(legacy.to_string().as_bytes()).unwrap();
    assert_eq!(dropped, 3);
    assert!(recovered.applying.is_empty());
    assert_eq!(recovered.entries, state.entries);
    assert_eq!(recovered.pending, state.pending);
}

#[test]
fn roundtrip_with_every_pause() {
    let pauses = [
        None,
        Some(Pause::BulkDelete {
            keys: vec![file_key(&"a".repeat(26))],
        }),
        Some(Pause::FirstSync { n: 3 }),
        Some(Pause::DifferentBook),
        Some(Pause::NoResend {
            status: 400,
            app: "1.2.3".to_owned(),
        }),
    ];
    for pause in pauses {
        let mut state = full_state();
        state.pause = pause;
        let text = state.to_json();
        assert_eq!(SyncState::parse(text.as_bytes()), Ok(state));
    }
    let state = SyncState {
        history: Default::default(),
        provisional: false,
        device: device(),
        lamport: 0,
        lease: 64,
        cursor: None,
        entries: BTreeMap::new(),
        pending: BTreeMap::new(),
        applying: BTreeMap::new(),
        strays: BTreeMap::new(),
        parked: BTreeMap::new(),
        pause: None,
        bulk_keep: BTreeSet::new(),
        opaque_hold: BTreeSet::new(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: BTreeMap::new(),
        eol_forms: BTreeMap::new(),
        activity: Default::default(),
    };
    assert_eq!(SyncState::parse(state.to_json().as_bytes()), Ok(state));
    let mut state = full_state();
    state.bulk_keep = BTreeSet::from([file_key(&"a".repeat(26))]);
    let text = state.to_json();
    assert_eq!(SyncState::parse(text.as_bytes()), Ok(state));
}

#[test]
fn files_without_opaque_hold_parse_as_none_held() {
    let text = full_state().to_json();
    let held = format!("\"opaqueHold\":[\"f/{}y\"]", "a".repeat(25));
    assert!(text.contains(&held), "fixture holds opaqueHold");
    let old = text.replacen(&format!(",{held}"), "", 1);
    let mut state = full_state();
    state.opaque_hold = BTreeSet::new();
    assert_eq!(SyncState::parse(old.as_bytes()), Ok(state));
    let bad = text.replacen(&held, "\"opaqueHold\":[\"b/x\"]", 1);
    assert_eq!(
        SyncState::parse(bad.as_bytes()),
        Err(StateError::BadField("opaqueHold"))
    );
}

#[test]
fn eol_forms_round_trip_and_read_missing_as_none() {
    let mut state = full_state();
    state.eol_forms = BTreeMap::from([(B3::of(b"mixed"), [B3::of(b"lf"), B3::of(b"crlf")])]);
    let text = state.to_json();
    assert!(text.contains("\"eolForms\":{"), "the forms are written");
    assert_eq!(SyncState::parse(text.as_bytes()), Ok(state));
    let empty = full_state().to_json();
    let old = empty.replacen(",\"eolForms\":{}", "", 1);
    assert_ne!(old, empty, "fixture writes eolForms");
    assert_eq!(SyncState::parse(old.as_bytes()), Ok(full_state()));
    let bad = empty.replacen("\"eolForms\":{}", "\"eolForms\":{\"x\":[]}", 1);
    assert_eq!(
        SyncState::parse(bad.as_bytes()),
        Err(StateError::BadField("eolForms"))
    );
}

#[test]
fn files_without_bulk_keep_parse_as_none_kept() {
    let text = full_state().to_json();
    assert!(text.contains("\"bulkKeep\":[]"), "fixture holds bulkKeep");
    let old = text.replacen(",\"bulkKeep\":[]", "", 1);
    let mut state = full_state();
    state.bulk_keep = BTreeSet::new();
    assert_eq!(SyncState::parse(old.as_bytes()), Ok(state));
    let bad = text.replacen("\"bulkKeep\":[]", "\"bulkKeep\":[7]", 1);
    assert_eq!(
        SyncState::parse(bad.as_bytes()),
        Err(StateError::BadField("bulkKeep"))
    );
}

#[test]
fn remembered_adoption_reports_round_trip_and_default_to_none() {
    let mut state = full_state();
    state.adopted_reports = BTreeMap::from([
        (
            "manuscript/a.md".to_owned(),
            AdoptedFile {
                path: "manuscript/a.md".to_owned(),
                id: "q7remember".to_owned(),
                before: B3::of(b"plain"),
            },
        ),
        (
            "manuscript/ch1/_folder.yaml".to_owned(),
            AdoptedFile {
                path: "manuscript/ch1/_folder.yaml".to_owned(),
                id: "g1folder".to_owned(),
                before: B3::of(b"order: []\n"),
            },
        ),
    ]);
    let text = state.to_json();
    assert!(
        text.contains("\"adoptedReports\":{\"manuscript/a.md\":{\"before\":"),
        "reports write by path: {text}"
    );
    assert_eq!(SyncState::parse(text.as_bytes()), Ok(state));
    let old = text.replacen("\"adoptedReports\":{", "\"adoptedReportsX\":{", 1);
    let mut state = full_state();
    state.adopted_reports = BTreeMap::new();
    assert_eq!(SyncState::parse(old.as_bytes()), Ok(state));
    let bad_id = text.replacen("\"id\":\"q7remember\"", "\"id\":\"!!\"", 1);
    assert_eq!(
        SyncState::parse(bad_id.as_bytes()),
        Err(StateError::BadField("adoptedReports"))
    );
    let bad_hash = text.replacen("\"before\":\"", "\"before\":7,\"dropped\":\"", 1);
    assert_eq!(
        SyncState::parse(bad_hash.as_bytes()),
        Err(StateError::BadField("adoptedReports"))
    );
    let bad_shape = text.replacen(
        "\"adoptedReports\":{",
        "\"adoptedReports\":7,\"dropped\":{",
        1,
    );
    assert_eq!(
        SyncState::parse(bad_shape.as_bytes()),
        Err(StateError::BadField("adoptedReports"))
    );
}

#[test]
fn entries_keep_their_sealed_size() {
    let text = full_state().to_json();
    assert!(text.contains("\"sealedSize\":128"), "some size writes");
    assert!(text.contains("\"sealedSize\":null"), "none writes null");
    let old = text
        .replace(",\"sealedSize\":128", "")
        .replace(",\"sealedSize\":null", "");
    let mut state = full_state();
    for entry in state.entries.values_mut() {
        entry.sealed_size = None;
    }
    assert_eq!(SyncState::parse(old.as_bytes()), Ok(state));
    let bad = text.replacen("\"sealedSize\":128", "\"sealedSize\":\"128\"", 1);
    assert_eq!(
        SyncState::parse(bad.as_bytes()),
        Err(StateError::BadField("entries"))
    );
}

#[test]
fn unknown_fields_are_ignored() {
    let mut state = full_state();
    state.pause = Some(Pause::FirstSync { n: 1 });
    let mut text = state.to_json();
    text.pop();
    text.push_str(r#","zzz":[1,{"a":null}]}"#);
    let with_entry = text.replacen("\"path\":", "\"zzz\":1,\"path\":", 1);
    assert_eq!(SyncState::parse(with_entry.as_bytes()), Ok(state));
}

#[test]
fn unknown_formats_are_refused() {
    let text = full_state().to_json();
    for format in ["2", "\"1\"", "1.0", "null"] {
        let bad = text.replacen("\"format\":1", &format!("\"format\":{format}"), 1);
        assert_eq!(
            SyncState::parse(bad.as_bytes()),
            Err(StateError::UnknownFormat),
            "format {format}"
        );
    }
    let missing = text.replacen("\"format\":1,", "", 1);
    assert_eq!(
        SyncState::parse(missing.as_bytes()),
        Err(StateError::UnknownFormat)
    );
    assert_eq!(SyncState::parse(b"[1]"), Err(StateError::NotJson));
    assert_eq!(SyncState::parse(b"{oops"), Err(StateError::NotJson));
}

#[test]
fn misshapen_fields_refuse_the_file() {
    let text = full_state().to_json();
    let cases = [
        ("\"device\":\"abcdefgh\"", "\"device\":\"ABC\""),
        ("\"lamport\":12", "\"lamport\":1.0"),
        ("\"cursor\":\"cursor-9\"", "\"cursor\":7"),
        ("\"path\":\"manuscript/scene.md\"", "\"path\":7"),
        ("\"version\":\"1043\"", "\"version\":7"),
        ("\"blake3\":", "\"blake3\":7,\"dropped\":"),
        ("\"size\":5", "\"size\":\"5\""),
        ("\"ident\":\"k7f3q2xd\"", "\"ident\":\"has space\""),
        ("\"states\":[[\"manuscript/scene.md\"", "\"states\":[[7"),
        ("\"place\":true", "\"place\":\"yes\""),
        ("\"research/broken.md\":41", "\"research/broken.md\":-1"),
        ("\"lane\":\"writes\"", "\"lane\":\"sideways\""),
        ("\"status\":413", "\"status\":70000"),
        ("\"max\":100", "\"max\":1.0"),
        ("\"hold\":null", "\"hold\":7"),
        ("\"needsUpdate\":\"1.2.3\"", "\"needsUpdate\":7"),
        ("\"unopenable\":true", "\"unopenable\":7"),
    ];
    for (from, to) in cases {
        assert!(text.contains(from), "fixture holds {from:?}");
        let bad = text.replacen(from, to, 1);
        assert!(
            matches!(
                SyncState::parse(bad.as_bytes()),
                Err(StateError::BadField(_))
            ),
            "from {from:?}"
        );
    }
    let missing = text.replacen("\"lease\":64,", "", 1);
    assert_eq!(
        SyncState::parse(missing.as_bytes()),
        Err(StateError::BadField("lease"))
    );
    let blob_in_entries = text.replacen(
        &format!("\"f/{}\"", "a".repeat(26)),
        &format!("\"b/{}\"", "a".repeat(26)),
        1,
    );
    assert!(matches!(
        SyncState::parse(blob_in_entries.as_bytes()),
        Err(StateError::BadField(_))
    ));
    for (pause, from, to) in [
        (
            Pause::BulkDelete {
                keys: vec![file_key(&"a".repeat(26))],
            },
            "\"keys\":[",
            "\"keys\":7,\"dropped\":[",
        ),
        (Pause::FirstSync { n: 3 }, "\"n\":3", "\"n\":\"3\""),
        (
            Pause::DifferentBook,
            "\"differentBook\":true",
            "\"differentBook\":1",
        ),
        (
            Pause::NoResend {
                status: 400,
                app: "1.2.3".to_owned(),
            },
            "\"status\":400",
            "\"status\":-1",
        ),
    ] {
        let mut state = full_state();
        state.pause = Some(pause);
        let text = state.to_json();
        assert!(text.contains(from), "fixture holds {from:?}");
        let bad = text.replacen(from, to, 1);
        assert!(
            matches!(
                SyncState::parse(bad.as_bytes()),
                Err(StateError::BadField(_))
            ),
            "from {from:?}"
        );
    }
}

#[test]
fn device_state_roundtrip() {
    let state = DeviceState {
        device: device(),
        floor: 128,
        day: None,
        hosted_device_id: None,
    };
    let text = state.to_json();
    assert_eq!(DeviceState::parse(text.as_bytes()), Ok(state.clone()));
    let bad = text.replacen("\"format\":1", "\"format\":2", 1);
    assert_eq!(
        DeviceState::parse(bad.as_bytes()),
        Err(StateError::UnknownFormat)
    );
    let bad = text.replacen("\"floor\":128", "\"floor\":-1", 1);
    assert_eq!(
        DeviceState::parse(bad.as_bytes()),
        Err(StateError::BadField("floor"))
    );
    let mut text = state.to_json();
    text.pop();
    text.push_str(r#","zzz":1}"#);
    assert_eq!(DeviceState::parse(text.as_bytes()), Ok(state));
}

#[test]
fn device_day_bound_roundtrip() {
    let state = DeviceState {
        device: device(),
        floor: 128,
        day: Some(DayBound {
            utc_day: 20_000,
            reserved: 400,
        }),
        hosted_device_id: None,
    };
    let text = state.to_json();
    assert_eq!(DeviceState::parse(text.as_bytes()), Ok(state.clone()));
    let older = DeviceState {
        device: device(),
        floor: 128,
        day: None,
        hosted_device_id: None,
    };
    let older_text = older.to_json();
    assert!(
        !older_text.contains("\"day\""),
        "absent writes no field: {older_text}"
    );
    assert_eq!(DeviceState::parse(older_text.as_bytes()), Ok(older));
    for bad in [
        text.replacen("\"utcDay\":20000", "\"utcDay\":-1", 1),
        text.replacen("\"reserved\":400", "\"reserved\":\"many\"", 1),
        text.replacen("\"reserved\":400,", "", 1),
    ] {
        assert_eq!(
            DeviceState::parse(bad.as_bytes()),
            Err(StateError::BadField("day")),
            "{bad}"
        );
    }
}

#[test]
fn device_hosted_id_roundtrips_and_is_absent_when_unset() {
    let unset = DeviceState {
        device: device(),
        floor: 7,
        day: None,
        hosted_device_id: None,
    };
    let text = unset.to_json();
    assert!(
        !text.contains("hostedDeviceId"),
        "unset writes no field: {text}"
    );
    let set = DeviceState {
        hosted_device_id: Some("dev_01".to_owned()),
        ..unset
    };
    let text = set.to_json();
    assert_eq!(DeviceState::parse(text.as_bytes()), Ok(set.clone()));
    for bad in [
        text.replacen("\"hostedDeviceId\":\"dev_01\"", "\"hostedDeviceId\":7", 1),
        text.replacen(
            "\"hostedDeviceId\":\"dev_01\"",
            "\"hostedDeviceId\":\"\"",
            1,
        ),
    ] {
        assert_eq!(
            DeviceState::parse(bad.as_bytes()),
            Err(StateError::BadField("hostedDeviceId")),
            "{bad}"
        );
    }
}

fn counted_state() -> SyncState {
    let mut state = full_state();
    let key = file_key(&"a".repeat(26));
    for _ in 0..3 {
        state.activity.note_transfer(
            crate::model::WallMillis::from_unix_ms(1_800_000_000_000),
            &key,
            "manuscript/scene.md",
        );
    }
    state
}

#[test]
fn the_state_and_settings_read_the_activity_by_one_rule() {
    let state = counted_state();
    let text = state.to_json();
    let parsed = SyncState::parse(text.as_bytes()).expect("it parses");
    assert_eq!(parsed, state);
    assert_eq!(
        VaultActivity::from_state_file(text.as_bytes()),
        state.activity
    );
    let block = state.activity.to_value().expect("a block").to_string();
    let padded = format!("{}{}{}", &block[..1], " ".repeat(300 * 1024), &block[1..]);
    let spaced = text.replace(&block, &padded);
    assert_ne!(spaced, text);
    let parsed = SyncState::parse(spaced.as_bytes()).expect("the core still parses");
    assert_eq!(parsed.activity, VaultActivity::default());
    assert_eq!(parsed.entries, state.entries);
    assert_eq!(
        VaultActivity::from_state_file(spaced.as_bytes()),
        VaultActivity::default()
    );
    let twice = format!("{},\"activity\":{block}}}", &text[..text.len() - 1]);
    assert_eq!(
        VaultActivity::from_state_file(twice.as_bytes()),
        VaultActivity::default()
    );
    for bad in ["[]", "5", "not json", ""] {
        assert_eq!(
            VaultActivity::from_state_file(bad.as_bytes()),
            VaultActivity::default()
        );
    }
    for misshapen in ["5", "\"x\"", "[1]", "{\"v\":1,\"days\":[]}"] {
        let file = text.replace(&block, misshapen);
        let parsed = SyncState::parse(file.as_bytes()).expect("never refused");
        assert_eq!(parsed.activity, VaultActivity::default());
        assert_eq!((parsed.lamport, parsed.lease), (state.lamport, state.lease));
    }
}

#[test]
fn a_newer_activity_block_survives_a_state_save_byte_for_byte() {
    let newer = r#"{ "v" : 2, "rows" : [ 1e999999 , 184467440737095516160 ] }"#;
    let base = full_state().to_json();
    let file = format!("{},\"activity\":{newer}}}", &base[..base.len() - 1]);
    let state = SyncState::parse(file.as_bytes()).expect("it parses");
    let saved = state.to_json();
    assert!(saved.contains(&format!("\"activity\":{newer}")), "{saved}");
    let again = SyncState::parse(saved.as_bytes()).expect("it parses again");
    assert_eq!(again, state);
    assert_eq!(again.to_json(), saved);
}
