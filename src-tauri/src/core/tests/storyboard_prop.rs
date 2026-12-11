use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use proptest::prelude::*;

use crate::core::model::{ProjectTemplate, RoughAttachInput};
use crate::core::project::Project;
use crate::core::storyboard::sketch::{
    MAX_FRAMES, MAX_STROKES, MAX_TOMBSTONES, SKETCH_VERSION, SketchAspect, SketchColor, SketchDoc,
    SketchFrame, SketchKind, SketchLayerId, SketchLayers, SketchSize, SketchStroke, cap_tombstones,
    validate_sketch,
};
use crate::core::storyboard::sketch_merge::merge_sketches;

fn id_with(prefix: char, ts: u64, suffix: u64) -> String {
    format!("{prefix}-{ts:012x}{suffix:012x}")
}

fn stroke_payload(s: &SketchStroke) -> Vec<u8> {
    serde_json::to_vec(&(&s.layer, &s.color, &s.size, &s.pts)).unwrap()
}

fn frame_payload(f: &SketchFrame) -> Vec<u8> {
    serde_json::to_vec(&(&f.layer, f.x, f.y, f.w, f.h, &f.poly)).unwrap()
}

fn stroke_strategy() -> impl Strategy<Value = SketchStroke> {
    (
        0u64..12,
        0u64..4,
        prop_oneof![Just(SketchLayerId::Rough), Just(SketchLayerId::Ink)],
        prop_oneof![
            Just(SketchColor::Black),
            Just(SketchColor::Blue),
            Just(SketchColor::Gray),
            Just(SketchColor::Red),
        ],
        prop_oneof![
            Just(SketchSize::Fine),
            Just(SketchSize::Med),
            Just(SketchSize::Bold),
        ],
        10i32..800,
        10i32..1100,
        1i32..40,
    )
        .prop_map(|(ts, suf, layer, color, size, x, y, dx)| SketchStroke {
            id: id_with('s', 0x0194_0000_0000 + ts, suf),
            layer,
            color,
            size,
            pts: vec![[x, y, 200], [x + dx, y + dx, 180]],
        })
}

fn frame_strategy() -> impl Strategy<Value = SketchFrame> {
    (
        0u64..8,
        0u64..3,
        40i32..500,
        40i32..700,
        80i32..300,
        80i32..300,
    )
        .prop_map(|(ts, suf, x, y, w, h)| SketchFrame {
            id: id_with('f', 0x0194_0000_0000 + ts, suf),
            layer: SketchLayerId::Ink,
            x,
            y,
            w,
            h,
            poly: None,
        })
}

fn tombstone_strategy() -> impl Strategy<Value = String> {
    (prop_oneof![Just('s'), Just('f')], 0u64..12, 0u64..4)
        .prop_map(|(p, ts, suf)| id_with(p, 0x0194_0000_0000 + ts, suf))
}

fn make_sketch(
    strokes: Vec<SketchStroke>,
    frames: Vec<SketchFrame>,
    tombstones: Vec<String>,
) -> SketchDoc {
    let mut seen_s = BTreeSet::new();
    let mut uniq_strokes: Vec<SketchStroke> = strokes
        .into_iter()
        .filter(|s| seen_s.insert(s.id.clone()))
        .collect();
    let mut seen_f = BTreeSet::new();
    let mut uniq_frames: Vec<SketchFrame> = frames
        .into_iter()
        .filter(|f| seen_f.insert(f.id.clone()))
        .collect();
    let mut tomb_set: BTreeSet<String> = tombstones.into_iter().collect();
    uniq_strokes.retain(|s| !tomb_set.contains(&s.id));
    uniq_frames.retain(|f| !tomb_set.contains(&f.id));
    let tomb_vec: Vec<String> = std::mem::take(&mut tomb_set).into_iter().collect();
    SketchDoc {
        v: SKETCH_VERSION,
        id: "sk-0194f1a2b300".into(),
        kind: SketchKind::Page,
        aspect: SketchAspect::MangaB5,
        vb: [1000, 1414],
        underlay: None,
        underlay_rev: 0,
        underlay_opacity: 40,
        underlay_visible: true,
        layers: SketchLayers::default(),
        frames: uniq_frames,
        strokes: uniq_strokes,
        tombstones: tomb_vec,
    }
}

fn canonical_stroke_set(doc: &SketchDoc) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<_> = doc
        .strokes
        .iter()
        .map(|s| (s.id.clone(), stroke_payload(s)))
        .collect();
    out.sort();
    out
}

fn canonical_frame_set(doc: &SketchDoc) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<_> = doc
        .frames
        .iter()
        .map(|f| (f.id.clone(), frame_payload(f)))
        .collect();
    out.sort();
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn merge_sketches_satisfies_commutativity_no_loss_tombstone_dominance_and_validity(
        strokes_a in prop::collection::vec(stroke_strategy(), 0..=16),
        frames_a in prop::collection::vec(frame_strategy(), 0..=6),
        tombs_a in prop::collection::vec(tombstone_strategy(), 0..=10),
        strokes_b in prop::collection::vec(stroke_strategy(), 0..=16),
        frames_b in prop::collection::vec(frame_strategy(), 0..=6),
        tombs_b in prop::collection::vec(tombstone_strategy(), 0..=10),
    ) {
        let a = make_sketch(strokes_a, frames_a, tombs_a);
        let b = make_sketch(strokes_b, frames_b, tombs_b);

        let ab = merge_sketches(&a, &b).expect("merge(a, b) must succeed below limits");
        let ba = merge_sketches(&b, &a).expect("merge(b, a) must succeed below limits");

        prop_assert!(validate_sketch(&ab, None).is_ok());
        prop_assert!(validate_sketch(&ba, None).is_ok());

        prop_assert_eq!(canonical_stroke_set(&ab), canonical_stroke_set(&ba));
        prop_assert_eq!(canonical_frame_set(&ab), canonical_frame_set(&ba));
        let ta: BTreeSet<&str> = ab.tombstones.iter().map(String::as_str).collect();
        let tb: BTreeSet<&str> = ba.tombstones.iter().map(String::as_str).collect();
        prop_assert_eq!(ta, tb);

        let all_tombs: BTreeSet<&str> = a
            .tombstones
            .iter()
            .chain(b.tombstones.iter())
            .map(String::as_str)
            .collect();
        for s in &ab.strokes {
            prop_assert!(!all_tombs.contains(s.id.as_str()));
        }
        for f in &ab.frames {
            prop_assert!(!all_tombs.contains(f.id.as_str()));
        }

        let merged_stroke_payloads: BTreeSet<Vec<u8>> =
            ab.strokes.iter().map(stroke_payload).collect();
        for s in a.strokes.iter().chain(b.strokes.iter()) {
            if !all_tombs.contains(s.id.as_str()) {
                prop_assert!(
                    merged_stroke_payloads.contains(&stroke_payload(s)),
                    "non-tombstoned stroke {} lost in merge",
                    s.id
                );
            }
        }

        let merged_frame_payloads: BTreeSet<Vec<u8>> =
            ab.frames.iter().map(frame_payload).collect();
        for f in a.frames.iter().chain(b.frames.iter()) {
            if !all_tombs.contains(f.id.as_str()) {
                prop_assert!(
                    merged_frame_payloads.contains(&frame_payload(f)),
                    "non-tombstoned frame {} lost in merge",
                    f.id
                );
            }
        }
    }
}

#[test]
fn merge_sketches_rejects_over_limit_strokes_and_frames() {
    let mut strokes_a = Vec::with_capacity(2_100);
    let mut strokes_b = Vec::with_capacity(2_100);
    for i in 0..2_100u64 {
        strokes_a.push(SketchStroke {
            id: id_with('s', 0x0194_0000_0001, i),
            layer: SketchLayerId::Rough,
            color: SketchColor::Black,
            size: SketchSize::Fine,
            pts: vec![[10, 10, 200], [20, 20, 200]],
        });
        strokes_b.push(SketchStroke {
            id: id_with('s', 0x0194_0000_0002, i),
            layer: SketchLayerId::Rough,
            color: SketchColor::Blue,
            size: SketchSize::Fine,
            pts: vec![[30, 30, 200], [40, 40, 200]],
        });
    }
    assert!(strokes_a.len() + strokes_b.len() > MAX_STROKES);
    let a = make_sketch(strokes_a, Vec::new(), Vec::new());
    let b = make_sketch(strokes_b, Vec::new(), Vec::new());
    assert!(merge_sketches(&a, &b).is_err());

    let mut frames_a = Vec::with_capacity(70);
    let mut frames_b = Vec::with_capacity(70);
    for i in 0..70u64 {
        frames_a.push(SketchFrame {
            id: id_with('f', 0x0194_0000_0001, i),
            layer: SketchLayerId::Ink,
            x: 50,
            y: 50,
            w: 100,
            h: 100,
            poly: None,
        });
        frames_b.push(SketchFrame {
            id: id_with('f', 0x0194_0000_0002, i),
            layer: SketchLayerId::Ink,
            x: 200,
            y: 200,
            w: 100,
            h: 100,
            poly: None,
        });
    }
    assert!(frames_a.len() + frames_b.len() > MAX_FRAMES);
    let fa = make_sketch(Vec::new(), frames_a, Vec::new());
    let fb = make_sketch(Vec::new(), frames_b, Vec::new());
    assert!(merge_sketches(&fa, &fb).is_err());
}

#[test]
fn tombstone_cap_8000_evicts_oldest_and_resurrects_cleanly_on_peer_merge() {
    let oldest_id = id_with('s', 0x0000_0000_0001, 1);
    let mut tombs_set: BTreeSet<String> = BTreeSet::new();
    tombs_set.insert(oldest_id.clone());
    for i in 0..(MAX_TOMBSTONES + 4) {
        tombs_set.insert(id_with('s', 0x0194_0000_0000 + (i as u64), i as u64));
    }
    let tombs = cap_tombstones(tombs_set);
    assert_eq!(tombs.len(), MAX_TOMBSTONES);
    assert!(
        !tombs.contains(&oldest_id),
        "oldest tombstone should be evicted once cap is exceeded"
    );

    let after_cap = make_sketch(Vec::new(), Vec::new(), tombs);
    let old_stroke = SketchStroke {
        id: oldest_id.clone(),
        layer: SketchLayerId::Ink,
        color: SketchColor::Black,
        size: SketchSize::Med,
        pts: vec![[100, 100, 200], [250, 250, 200]],
    };
    let peer_with_old_stroke = make_sketch(vec![old_stroke], Vec::new(), Vec::new());

    let merged = merge_sketches(&after_cap, &peer_with_old_stroke).unwrap();
    validate_sketch(&merged, None).unwrap();
    assert!(
        merged.strokes.iter().any(|s| s.id == oldest_id),
        "peer stroke whose tombstone was evicted resurrects cleanly"
    );
    assert_eq!(merged.tombstones.len(), MAX_TOMBSTONES);
}

fn tiny_jpeg(seed: u8) -> Vec<u8> {
    let mut img = image::RgbImage::new(16, 16);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = image::Rgb([seed.wrapping_add(x as u8), seed.wrapping_add(y as u8), 128]);
    }
    let mut buf = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 75);
    enc.encode_image(&img).unwrap();
    buf
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn range(&mut self, max_excl: usize) -> usize {
        (self.next_u64() as usize) % max_excl
    }
}

#[test]
fn prune_unused_roughs_randomized_sequences_never_delete_live_or_transitive_refs() {
    let mut total_pruned = 0usize;
    for seed in 1u64..=16 {
        let mut rng = SplitMix64(seed * 7919);
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(format!("prune-prop-{seed}"));
        let mut p = Project::create_options(
            &root,
            "Prune Safety",
            Some(ProjectTemplate::Comic),
            Some("en"),
        )
        .unwrap();
        let ms_id = p.binder_tree().unwrap().manuscript.id.clone();
        let ch0 = p.binder_tree().unwrap().manuscript.children[0].id.clone();
        let ch1 = p
            .node_create(
                &ms_id,
                crate::core::model::NodeKind::Doc,
                "Ch 2",
                None,
                None,
            )
            .unwrap()
            .id;

        let docs = [ch0.clone(), ch1.clone()];
        let mut trashed: BTreeSet<String> = BTreeSet::new();
        let mut doc_refs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut sketch_underlays: BTreeMap<String, String> = BTreeMap::new();
        let mut all_roughs: Vec<String> = Vec::new();

        let underlay_names = ["cafe\u{0301}.jpg", "caf\u{00e9}-alt.jpg", "ref-shared.jpg"];
        let mut underlay_leaves: Vec<String> = Vec::new();
        for (idx, name) in underlay_names.iter().enumerate() {
            let jpg = tiny_jpeg((seed as u8).wrapping_add(idx as u8 * 17));
            let attached = p
                .storyboard_attach_rough(
                    &ch0,
                    RoughAttachInput::Bytes {
                        name: (*name).into(),
                        data_b64: base64::engine::general_purpose::STANDARD.encode(&jpg),
                    },
                )
                .unwrap();
            let leaf = attached.asset.path.rsplit('/').next().unwrap().to_string();
            all_roughs.push(attached.asset.path.clone());
            underlay_leaves.push(leaf);
        }

        for step in 0..14 {
            let action = rng.range(6);
            match action {
                0 => {
                    let live_underlays: Vec<String> = underlay_leaves
                        .iter()
                        .filter(|leaf| root.join(format!("_assets/roughs/{leaf}")).exists())
                        .cloned()
                        .collect();
                    let ul = if !live_underlays.is_empty() && rng.range(10) < 7 {
                        Some(live_underlays[rng.range(live_underlays.len())].clone())
                    } else {
                        None
                    };
                    let created = p
                        .storyboard_sketch_create(
                            SketchKind::Page,
                            SketchAspect::MangaB5,
                            ul.clone(),
                            None,
                            None,
                        )
                        .unwrap();
                    all_roughs.push(created.rel_path.clone());
                    if let Some(leaf) = ul {
                        sketch_underlays
                            .insert(created.rel_path.clone(), format!("_assets/roughs/{leaf}"));
                    }
                    let live_docs: Vec<String> = docs
                        .iter()
                        .filter(|id| !trashed.contains(*id))
                        .cloned()
                        .collect();
                    if !live_docs.is_empty() {
                        let doc_id = &live_docs[rng.range(live_docs.len())];
                        doc_refs
                            .entry(doc_id.clone())
                            .or_default()
                            .push(created.rel_path);
                        let body = build_doc_body(&doc_refs[doc_id]);
                        let cur = p.doc_read(doc_id).unwrap();
                        p.doc_write(doc_id, &body, &cur.hash).unwrap();
                    }
                }
                1 => {
                    let live_docs: Vec<String> = docs
                        .iter()
                        .filter(|id| !trashed.contains(*id))
                        .cloned()
                        .collect();
                    if !live_docs.is_empty() && !all_roughs.is_empty() {
                        let doc_id = &live_docs[rng.range(live_docs.len())];
                        let pick = all_roughs[rng.range(all_roughs.len())].clone();
                        if root.join(&pick).exists() {
                            doc_refs.entry(doc_id.clone()).or_default().push(pick);
                            let body = build_doc_body(&doc_refs[doc_id]);
                            let cur = p.doc_read(doc_id).unwrap();
                            p.doc_write(doc_id, &body, &cur.hash).unwrap();
                        }
                    }
                }
                2 => {
                    let live_docs: Vec<String> = docs
                        .iter()
                        .filter(|id| !trashed.contains(*id))
                        .cloned()
                        .collect();
                    if live_docs.len() > 1 {
                        let target = live_docs[rng.range(live_docs.len())].clone();
                        p.node_trash(&target).unwrap();
                        trashed.insert(target);
                    }
                }
                3 => {
                    if let Some(target) = trashed.iter().next().cloned() {
                        p.node_restore(&target).unwrap();
                        trashed.remove(&target);
                    }
                }
                4 => {
                    let live_docs: Vec<String> = docs
                        .iter()
                        .filter(|id| !trashed.contains(*id))
                        .cloned()
                        .collect();
                    if !live_docs.is_empty() {
                        let doc_id = &live_docs[rng.range(live_docs.len())];
                        if let Some(refs) = doc_refs.get_mut(doc_id)
                            && !refs.is_empty()
                        {
                            refs.pop();
                            let body = build_doc_body(refs);
                            let cur = p.doc_read(doc_id).unwrap();
                            p.doc_write(doc_id, &body, &cur.hash).unwrap();
                        }
                    }
                }
                _ => {
                    p.shared().storyboard_clear_tokens();
                    let unused = p.storyboard_unused_roughs(&[], 0).unwrap();
                    let paths: Vec<String> = unused.into_iter().map(|u| u.path).collect();
                    if !paths.is_empty() {
                        let res = p.storyboard_prune_unused_roughs(&paths, &[], 0).unwrap();
                        total_pruned += res.deleted.len() + res.kept.len();
                    }
                }
            }

            let mut expected_alive = BTreeSet::new();
            for refs in doc_refs.values() {
                for r in refs {
                    expected_alive.insert(r.clone());
                    if let Some(ul) = sketch_underlays.get(r) {
                        expected_alive.insert(ul.clone());
                    }
                }
            }
            for rel in &expected_alive {
                assert!(
                    root.join(rel).exists(),
                    "seed {seed} step {step}: live or transitive rough {rel} was deleted"
                );
            }
        }
    }
    assert!(
        total_pruned > 0,
        "prune property test must actually prune unreferenced roughs"
    );
}

fn build_doc_body(refs: &[String]) -> String {
    if refs.is_empty() {
        return "## Page — Empty\n\n### Panel\nQuiet.\n".into();
    }
    let mut out = String::new();
    for (i, rel) in refs.iter().enumerate() {
        out.push_str(&format!(
            "## Page — P{}\n![rough](../{rel})\n\n### Panel\nBeat {i}.\n\n",
            i + 1
        ));
    }
    out
}
