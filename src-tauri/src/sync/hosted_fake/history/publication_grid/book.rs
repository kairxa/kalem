use std::collections::BTreeMap;

use kalem_sync_engine::engine::Event;
use kalem_sync_engine::model::Origin;

use super::*;

pub(super) struct Book {
    fixture: Fixture,
    tip: Option<Oid>,
}

impl Book {
    pub(super) fn new() -> Self {
        Self {
            fixture: Fixture::new(),
            tip: None,
        }
    }

    pub(super) fn checkpoint(&mut self, files: &BTreeMap<String, Oid>) -> Oid {
        let mut dirs = BTreeMap::<_, Vec<_>>::new();
        for (path, &oid) in files {
            let (dir, name) = path.split_once('/').unwrap();
            dirs.entry(dir)
                .or_default()
                .push((name.as_bytes(), 0o100644, oid));
        }
        let trees: Vec<_> = dirs
            .into_iter()
            .map(|(dir, files)| (dir.as_bytes(), 0o040000, self.fixture.raw_tree(&files)))
            .collect();
        let project = self.fixture.project_tree(&trees);
        let oid = self
            .fixture
            .version(project, self.tip.as_slice(), Some(&Omissions::default()));
        self.fixture
            .repo
            .reference("refs/heads/capacity", oid, true, "authored checkpoint")
            .unwrap();
        self.fixture.repo.set_head("refs/heads/capacity").unwrap();
        self.tip = Some(oid);
        oid
    }

    pub(super) fn blob(&self, bytes: &[u8]) -> Oid {
        self.fixture.blob(bytes)
    }

    pub(super) fn reader(&self) -> CaptureReader {
        CaptureReader::open(
            self.fixture.root(),
            self.fixture.repo.path(),
            self.fixture.context(None, true).into(),
        )
        .unwrap()
    }

    pub(super) fn discover(&self, after: Option<Oid>) -> Vec<Queued> {
        let context = self.fixture.context(after, true).into();
        let mut walk = Walk::new(
            self.fixture.root().into(),
            self.fixture.repo.path().into(),
            after,
        );
        let mut replay = Replay::default();
        for _ in 0..1024 {
            if !walk.turn(&context, &mut replay) {
                assert!(replay.parked.is_none() && replay.unreadable.is_none());
                assert!(replay.queue.iter().all(|row| row.gap.is_none()));
                return replay.queue;
            }
        }
        panic!("checkpoint capture did not finish")
    }
}

pub(super) fn publisher(fx: &Fx, vault: &str, device: &str, token: &str) -> Publisher {
    let remote = HostedRemote::bind(&fx.http, &fx.gov, vault.to_owned(), token, fx.now);
    let mut config = crate::sync::hosted_fake::smoke::test_config();
    config.blob_threshold = 1024 * 1024;
    let mut rig = Publisher::with_transport(remote, vault, device, fx.now, config);
    rig.shared_gov = Some(fx.gov.clone());
    rig
}

pub(super) fn writer(fx: &Fx) -> Publisher {
    publisher(fx, &fx.vault, "abcdefgh", fx.token())
}

pub(super) fn settle(rig: &mut Publisher) {
    for _ in 0..4096 {
        match rig.step() {
            Some(Some(at)) if rig.engine.local_pending() && at > rig.now => rig.now = at,
            Some(_) if !rig.engine.local_pending() => return,
            _ => {}
        }
    }
    panic!("live fixture did not settle")
}

pub(super) fn edit(rig: &mut Publisher, path: &str, bytes: &[u8]) {
    rig.local
        .write(rig.now, path, bytes.to_vec(), Origin::Kalem);
}

pub(super) fn notice_edits(rig: &mut Publisher) {
    rig.now = Millis::from_u64(rig.now.as_u64() + 1_000);
    for event in rig.local.poll(rig.now) {
        rig.engine.event(rig.now, Event::Local(event));
    }
    rig.now = Millis::from_u64(rig.now.as_u64() + 11_000);
}

pub(super) fn noise(size: usize, mut state: u64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size);
    for _ in 0..size.div_ceil(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(size);
    bytes
}
