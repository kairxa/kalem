use kalem_sync_engine::crypto::encoding::to_b64url;
use kalem_sync_engine::engine::{Binding, Engine};
use kalem_sync_engine::hist::{HISTORY_PAID_SEALED_MAX, HistoryKey, ManifestMeta};
use kalem_sync_engine::model::{DeviceId, Millis, Stamp};
use kalem_sync_engine::plan::Config;
use kalem_sync_engine::remote::{RemoteExec, mem::MemRemote};
use kalem_sync_engine::shared::SplitMix64;
use kalem_sync_engine::state::SyncState;

use super::*;
use crate::core::fs::{StdFs, fault::FaultFs};
use crate::core::git::MAX_FILE;
use crate::sync::history_capture::replay::{Anchor, Queued};
use crate::sync::store::{read_vault, write_vault};
use crate::sync::worker::fresh_state;
use crate::sync::worker::{Publication, PublishTurn};
use crate::sync::worker_tests::{RPID, test_keys};

pub(super) fn run(mode: Mode) -> [Result<(), String>; 3] {
    [
        near_limit_blob(mode),
        vault_rewrite(mode),
        blocked_disk(mode),
    ]
}

fn device() -> DeviceId {
    DeviceId::parse("abcdefgh").unwrap()
}

fn near_limit_blob(mode: Mode) -> Result<(), String> {
    const SIZE: usize = MAX_FILE as usize - 1024;
    let tmp = mode.dir();
    let (project, root) = book(&tmp, "packing");
    let shared = project.shared();
    let context = sign(&project, None);
    let mut bytes = vec![0_u8; SIZE];
    let mut random = SplitMix64::new(123);
    let (words, tail) = bytes.as_chunks_mut::<8>();
    assert!(tail.is_empty());
    for word in words {
        *word = random.next_u64().to_le_bytes();
    }
    let blob = root.join("Archive.bin");
    std::fs::write(&blob, &bytes).unwrap();
    if matches!(mode, Mode::RealDisk) {
        std::fs::File::open(&blob).unwrap().sync_all().unwrap();
    }
    let oid = Oid::from_str(&shared.history_snapshot(None).unwrap().id).unwrap();
    let editor = Editor::open(project);
    let count = mode.samples(12);
    let mut samples = Samples::default();
    for _ in 0..count {
        let front = Queued {
            oid: Anchor(oid),
            gap: None,
        };
        let git_dir = shared.checkpoint_git_dir().unwrap();
        editor.overlap(
            Phase::Blob(SIZE),
            &mut samples,
            || {},
            || {
                let mut engine = Engine::new(
                    fresh_state(device()),
                    0,
                    test_keys(RPID),
                    Binding {
                        remote_project_id: None,
                        first_sync: false,
                    },
                    MemRemote::hosted_with_epoch().caps(),
                    Config::new(
                        1,
                        "timing".into(),
                        crate::core::project::syncapply::in_scope,
                        crate::sync::id_line_ident,
                        1,
                        None,
                    ),
                )
                .unwrap();
                let reader = CaptureReader::open(&root, &git_dir, context().into()).unwrap();
                let mut capture = Publication::open(&reader, front, MAX_FILE, false).unwrap();
                for _ in 0..128 {
                    let turn = capture.turn(Millis::from_u64(0), &mut engine, false);
                    if crate::core::timing_hooks::is_unarmed() {
                        assert!(matches!(turn, PublishTurn::More));
                        return;
                    }
                }
                panic!("large archive blob never reached packing")
            },
        );
    }
    samples.check(mode, "command timing near-20 MiB blob packing", count)
}

fn max_deflated_payload() -> String {
    let mut json = br#"{"files":{},"removed":[],"observations":"","coverage":{"fileMax":5000000,"omitted":{},"unknown":[]}}"#.to_vec();
    let pad = (HISTORY_PAID_SEALED_MAX - 5 - json.len()) % 5;
    json.resize(json.len() + pad, b' ');
    let len = u16::try_from(json.len()).unwrap();
    let mut bytes = Vec::with_capacity(HISTORY_PAID_SEALED_MAX);
    for _ in 0..(HISTORY_PAID_SEALED_MAX - 5 - json.len()) / 5 {
        bytes.extend([0, 0, 0, 255, 255]);
    }
    bytes.push(1);
    bytes.extend(len.to_le_bytes());
    bytes.extend((!len).to_le_bytes());
    bytes.extend(json);
    assert_eq!(bytes.len(), HISTORY_PAID_SEALED_MAX);
    to_b64url(&bytes)
}

fn maximum_outbox() -> SyncState {
    let device = device();
    let mut state = fresh_state(device.clone());
    for counter in 1_u64..=10_000 {
        state.history.floors.insert(
            u128::from(counter).to_be_bytes(),
            Stamp {
                counter,
                device: device.clone(),
            },
        );
    }
    let mut image: Value = serde_json::from_str(&state.to_json()).unwrap();
    let key = HistoryKey::new(device.clone(), 2).unwrap();
    let parent = HistoryKey::new(device, 1).unwrap();
    let meta = ManifestMeta {
        key: key.clone(),
        time: 2,
        reason: "snapshot".into(),
        title: None,
        parent: Some(1),
        full: false,
        deflate: true,
        tx_id: [1; 16],
        pub_id: None,
    };
    let payload = max_deflated_payload();
    let parent = json!([parent.wire_key(), "parent-etag"]);
    image["historyRead"]["outbox"] = json!({
        "vault": RPID,
        "interval": 1,
        "oid": "1234567890123456789012345678901234567890",
        "key": key.wire_key(),
        "meta": serde_json::from_slice::<Value>(&meta.canonical_json()).unwrap(),
        "tip": parent,
        "parent": parent,
        "deflated": payload,
        "equivalentFull": {"deflate": true, "deflated": payload},
    });
    let state = SyncState::parse(&serde_json::to_vec(&image).unwrap()).unwrap();
    assert_eq!(state.history.floors.len(), 10_000);
    assert!(state.to_json().len() > 44_739_244);
    state
}

fn vault_rewrite(mode: Mode) -> Result<(), String> {
    let tmp = mode.dir();
    let (project, _) = book(&tmp, "rewrite");
    let editor = Editor::open(project);
    let state = maximum_outbox();
    let vault_dir = tempfile::tempdir().unwrap();
    let path = vault_dir.path().join("vault.json");
    let count = mode.samples(16);
    let mut samples = Samples::default();
    for _ in 0..count {
        editor.overlap(
            Phase::Rewrite,
            &mut samples,
            || {},
            || {
                write_vault(&StdFs, &path, state.to_json().as_bytes()).unwrap();
            },
        );
    }
    let saved = read_vault(&StdFs, &path).unwrap().unwrap();
    assert_eq!(saved.history.floors.len(), 10_000);
    let len = std::fs::metadata(path).unwrap().len();
    assert!(len > 44_739_244);
    println!(
        "command timing vault image: 10,000 floor keys, {len} bytes, {} decoded outbox bytes",
        2 * HISTORY_PAID_SEALED_MAX
    );
    samples.check(
        mode,
        "command timing high-key maximum outbox rewrite",
        count,
    )
}

fn blocked_disk(mode: Mode) -> Result<(), String> {
    let tmp = mode.dir();
    let (project, _) = book(&tmp, "disk");
    let editor = Editor::open(project);
    let fs = FaultFs::default();
    let file = tmp.path().join("blocked.json");
    let count = mode.samples(100);
    let mut samples = Samples::default();
    std::thread::scope(|scope| {
        for _ in 0..count {
            let (entered, ready) = mpsc::channel();
            let (release, released) = mpsc::channel();
            *fs.stall_next_write.lock().unwrap() = Some((entered, released));
            let task = scope.spawn(|| write_vault(&fs, &file, b"{}").unwrap());
            ready.recv_timeout(ENTER_TIMEOUT).unwrap();
            editor.sample(&mut samples, false);
            release
                .send(())
                .expect("both commands overlapped blocked disk I/O");
            task.join().unwrap();
        }
    });
    samples.check(mode, "command timing blocked disk I/O", count)
}
