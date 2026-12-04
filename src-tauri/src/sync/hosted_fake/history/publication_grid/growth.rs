use std::collections::BTreeMap;

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use kalem_sync_engine::hist::{Manifest, Materialized};
use kalem_sync_engine::hosted::account::Usage;
use serde_json::json;

use super::book::{Book, edit, noise, notice_edits, settle, writer};
use super::capacity::{account_view, ballast_response};
use super::*;

const SCENES: usize = 60;
const CHECKPOINTS: usize = 51;
const METER_HOLD: u64 = 700;
const VOCABULARY: &str = "across along amber another anxious away basket bell below bent bitter boat book brick bridge bright brook brown candle carried caught chapter children city climbed cold corner dark dawn decayed deep dinner distant door dreams drifted dust early earth empty evenings faded faint familiar fence field find fire flowers forest fresh garden glass green ground hall hands heard heavy hidden hill home island jacket kept kitchen lake lamp lantern later leaves library light lived locked long looked market memory moon morning moss narrow night oak old open outside path pebble plain porch quiet rain read red ridge river road room rose round rusty sail salt sandy secret shade shelf shore short silent sky slow small snow soft sound steep steps still stone storm story street streams summer sun table timber torn tower train trees turned under upper valley violet waited walk walls warmed water waves white wide wind window winter wood yellow young";

#[derive(Clone, Copy)]
pub(super) enum Scenario {
    Novel,
    Churn,
    Images,
}

impl Scenario {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Novel => "text-novel",
            Self::Churn => "session-churn",
            Self::Images => "modest-images",
        }
    }

    fn scene_edits(self, checkpoint: usize) -> usize {
        match self {
            Self::Novel => 1,
            Self::Churn | Self::Images if checkpoint.is_multiple_of(4) => 3,
            Self::Churn | Self::Images => 1,
        }
    }
}

pub(super) struct Novel {
    pub(super) book: Book,
    pub(super) files: BTreeMap<String, Oid>,
    pub(super) scenes: Vec<Vec<u8>>,
    words: Vec<&'static str>,
}

impl Novel {
    pub(super) fn new() -> Self {
        Self {
            book: Book::new(),
            files: BTreeMap::new(),
            scenes: Vec::new(),
            words: VOCABULARY.split_whitespace().collect(),
        }
    }

    pub(super) fn draft(&self, count: usize, seed: u64) -> Vec<u8> {
        let mut body = Vec::new();
        for (index, word) in noise(count, seed).into_iter().enumerate() {
            body.extend(self.words[usize::from(word) % self.words.len()].as_bytes());
            body.extend_from_slice(if index % 13 == 12 { b".\n" } else { b" " });
        }
        body
    }

    fn write_scene(&mut self, rig: &mut Publisher, scene: usize, draft: &[u8]) {
        let path = self.mirror_scene(scene, draft);
        edit(rig, &path, &self.scenes[scene]);
    }

    pub(super) fn mirror_scene(&mut self, scene: usize, draft: &[u8]) -> String {
        let path = format!("manuscript/scene-{scene:03}.md");
        if scene == self.scenes.len() {
            self.scenes
                .push(format!("---\nid: scene{scene:03}\n---\n").into_bytes());
        }
        let bytes = &mut self.scenes[scene];
        bytes.extend_from_slice(draft);
        self.files.insert(path.clone(), self.book.blob(bytes));
        path
    }

    fn image(&mut self, index: usize, seed: u64) {
        let pixels = noise(1280 * 1250 * 3, seed);
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&pixels, 1280, 1250, ExtendedColorType::Rgb8)
            .unwrap();
        assert!((4_500_000..LIMIT as usize).contains(&png.len()));
        self.files.insert(
            format!("_assets/research-{index}.png"),
            self.book.blob(&png),
        );
    }

    pub(super) fn initial(&mut self, scenario: Scenario, rig: &mut Publisher) {
        for scene in 0..SCENES {
            let draft = self.draft(1667, 19 + scene as u64 * 9173);
            self.write_scene(rig, scene, &draft);
        }
        if matches!(scenario, Scenario::Images) {
            for index in 0..4 {
                self.image(index, 999 + index as u64 * 743);
            }
        }
    }

    pub(super) fn revise(&mut self, scenario: Scenario, checkpoint: usize, rig: &mut Publisher) {
        for index in 0..scenario.scene_edits(checkpoint) {
            let scene = (checkpoint * 13 + index) % SCENES;
            let draft = self.draft(140 + index * 40, (checkpoint * 2227 + index * 103) as u64);
            self.write_scene(rig, scene, &draft);
        }
        if !matches!(scenario, Scenario::Novel) && checkpoint.is_multiple_of(10) {
            let scene = self.scenes.len();
            let draft = self.draft(600, scene as u64 * 1907);
            self.write_scene(rig, scene, &draft);
        }
        if matches!(scenario, Scenario::Images) && checkpoint.is_multiple_of(10) {
            self.image((checkpoint / 10) % 4, checkpoint as u64 * 8701);
        }
    }
}

#[derive(Default)]
pub(super) struct PublicationSample {
    pub(super) appended: Option<(HistoryKey, Vec<u8>)>,
    pub(super) meter: u64,
    pub(super) puts: u64,
    pub(super) bytes: u64,
    pub(super) preconditions: u64,
    pub(super) reads: Reads,
}

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Reads {
    pub(super) full: [u64; 3],
    pub(super) full_bytes: [u64; 3],
    pub(super) listings: u64,
}

pub(super) const LIVE: usize = 0;
pub(super) const MANIFEST: usize = 1;
pub(super) const BLOB: usize = 2;

impl Reads {
    pub(super) fn note(&mut self, op: &RemoteOp, result: &Result<Reply, Fault>) {
        let class = match op {
            RemoteOp::Get { key } | RemoteOp::GetRange { key, .. } => {
                if key.is_blob() {
                    BLOB
                } else if key.as_str().starts_with("h/") {
                    MANIFEST
                } else {
                    LIVE
                }
            }
            _ => {
                if matches!(result, Ok(Reply::Listed { .. } | Reply::Changes { .. })) {
                    self.listings += 1;
                }
                return;
            }
        };
        if let Ok(Reply::Object { body, .. } | Reply::Range { body, .. }) = result {
            self.full[class] += 1;
            self.full_bytes[class] += body.bytes().len() as u64;
        }
    }

    pub(super) fn line(&self) -> String {
        let [live, manifest, blob] = [LIVE, MANIFEST, BLOB]
            .map(|class| format!("{}/{}B", self.full[class], self.full_bytes[class]));
        format!(
            "live_reads={live} manifest_reads={manifest} blob_reads={blob} listings={}",
            self.listings
        )
    }
}

pub(super) fn publish(
    rig: &mut Publisher,
    reader: &CaptureReader,
    front: Queued,
) -> PublicationSample {
    stage_capture(reader, rig, front, true);
    let oid = front.oid.0.to_string();
    let mut sample = PublicationSample::default();
    for _ in 0..4096 {
        supply_history_blob(reader, rig.now, &mut rig.engine);
        let wait = rig.step_with(|remote, op| {
            let response = remote.exec_proven(&op);
            sample.reads.note(&op, &response.result);
            let (key, bytes) = match &op {
                RemoteOp::HistoryAppend { key, body, .. } => (Some(key), body.bytes()),
                RemoteOp::HistoryBlobCreate { body, .. } => (None, body.bytes()),
                _ => return response,
            };
            match &response.result {
                Ok(Reply::Stored { .. }) => {
                    sample.meter += 2;
                    sample.puts += 1;
                    sample.bytes += bytes.len() as u64;
                    if let Some(key) = key {
                        assert!(
                            sample
                                .appended
                                .replace((key.clone(), bytes.to_vec()))
                                .is_none()
                        );
                    }
                }
                Ok(Reply::Precondition { .. }) => {
                    sample.meter += 1;
                    sample.preconditions += 1;
                }
                _ => panic!(
                    "measurement publication failed: {:?}",
                    response.result.err()
                ),
            }
            response
        });
        if rig.engine.history_confirmed_oid(1) == Some(oid.as_str()) {
            assert!(rig.engine.history_pending_oid().is_none());
            return sample;
        }
        continue_publication(rig, wait);
    }
    panic!("measurement publication did not confirm");
}

pub(super) fn live_counts(
    fx: &Fx,
    rig: &mut Publisher,
) -> (Usage, usize, usize, Vec<crate::sync::http::Tapped>) {
    fx.http.set_tap();
    notice_edits(rig);
    settle(rig);
    let traffic = fx.http.take_tap();
    let mut creates = 0;
    let mut replaces = 0;
    for request in traffic.iter().filter(|row| row.method == "PUT") {
        assert!(request.path.contains("/o/f/"));
        if request
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("If-Match"))
        {
            replaces += 1;
        } else {
            creates += 1;
        }
    }
    (account_view(fx).usage, creates, replaces, traffic)
}

fn run_scenario(fx: &Fx, scenario: Scenario) {
    let mut rig = writer(fx);
    settle(&mut rig);
    let mut novel = Novel::new();
    let mut previous_oid = None;
    let mut before = account_view(fx).usage;
    let mut base: Option<Materialized> = None;
    let keys = Publisher::keys(fx);
    let mut meter_spent = 1;
    for index in 1..=CHECKPOINTS {
        if index == 1 {
            novel.initial(scenario, &mut rig);
        } else {
            novel.revise(scenario, index - 1, &mut rig);
        }
        let (live, creates, replaces, live_traffic) = live_counts(fx, &mut rig);
        let live_requests = live_traffic.len();
        assert_eq!(live.objects - before.objects, creates as u64);
        let oid = novel.book.checkpoint(&novel.files);
        let queue = novel.book.discover(previous_oid);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].oid.0, oid);
        previous_oid = Some(oid);

        fx.http.set_tap();
        let publication = publish(&mut rig, &novel.book.reader(), queue[0]);
        let history_traffic = fx.http.take_tap();
        let history_requests = history_traffic.len();
        let object_gets = live_traffic
            .iter()
            .chain(&history_traffic)
            .filter(|row| row.method == "GET" && row.path.contains("/o/"))
            .count();
        meter_spent += publication.meter + (creates + replaces) as u64;
        let after = account_view(fx).usage;
        assert_eq!(after.bytes - live.bytes, publication.bytes);
        assert_eq!(after.objects - live.objects, publication.puts);
        let (key, wire) = publication.appended.unwrap();
        let manifest = Manifest::open(&keys, &key, &wire).unwrap();
        assert_eq!(manifest.meta().full, index == 1 || index == 50);
        let observations = manifest.payload().observations.len();
        let cut = manifest.materialize(base.as_ref()).unwrap();
        assert_eq!(cut.archive().len(), novel.files.len() + 1);
        let witnesses = cut.witnesses().len();
        assert_eq!(witnesses, novel.scenes.len());
        println!(
            "L4 growth {} cp={index} full={} history_bytes={} history_slots={} manifest_bytes={} witness_rows={observations} witness_packed_bytes={} witness_total={witnesses} history_meter={} history_requests={history_requests} live_bytes={} live_slots={} live_creates={creates} live_replaces={replaces} live_requests={live_requests} object_gets={object_gets} held={}",
            scenario.label(),
            cut.meta().full,
            publication.bytes,
            publication.puts,
            wire.len(),
            observations * 32,
            publication.meter,
            live.bytes as i64 - before.bytes as i64,
            live.objects - before.objects,
            after.held,
        );
        base = Some(cut);
        before = after;
    }
    verify_meter(fx, scenario.label(), meter_spent, METER_HOLD);
}

pub(super) fn verify_meter(fx: &Fx, label: &str, spent: u64, hold: u64) {
    let remainder = hold.checked_sub(spent).unwrap();
    for index in 0..remainder {
        let response = ballast_response(fx, &fx.vault, &format!("x/meter-{index}"), b"x");
        assert_eq!(
            response.status(),
            201,
            "meter had only {index} of {remainder} units"
        );
    }
    let response = ballast_response(fx, &fx.vault, "x/meter-empty", b"x");
    assert_eq!(
        response.status(),
        429,
        "the meter still had one or more units"
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(response.body()).unwrap()["scope"],
        "writes"
    );
    println!(
        "L4 growth {label} meter verified: {spent} spent including vault create; {remainder} units left"
    );
}

#[test]
fn l4_growth_measures_first_full_and_periodic_full_with_sustained_deltas() {
    for scenario in [Scenario::Novel, Scenario::Churn, Scenario::Images] {
        let Some(fx) =
            Fx::setup(json!({"meters": {"writes": {"hold": METER_HOLD, "refillPerDay": 0}}}))
        else {
            return;
        };
        run_scenario(&fx, scenario);
    }
}
