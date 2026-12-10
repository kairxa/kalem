use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::sketch::{
    SketchDoc, SketchFrame, SketchStroke, cap_tombstones, serialize_sketch, validate_sketch,
};
use crate::core::{Error, Result};

fn stroke_payload_bytes(s: &SketchStroke) -> Vec<u8> {
    serde_json::to_vec(&(&s.layer, &s.color, &s.size, &s.pts)).unwrap_or_default()
}

fn frame_payload_bytes(f: &SketchFrame) -> Vec<u8> {
    serde_json::to_vec(&(&f.layer, f.x, f.y, f.w, f.h, &f.poly)).unwrap_or_default()
}

fn payload_hash_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn extract_ts12(id: &str) -> &str {
    let rest = id.get(2..).unwrap_or("");
    if rest.len() >= 12
        && rest.as_bytes()[..12]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        &rest[..12]
    } else {
        "000000000000"
    }
}

fn derived_collision_id(
    prefix: char,
    orig_id: &str,
    payload: &[u8],
    used: &BTreeSet<String>,
    tombstones: &BTreeSet<String>,
    known_payloads: &BTreeMap<String, Vec<u8>>,
) -> Option<String> {
    let ts12 = extract_ts12(orig_id);
    for attempt in 0u32.. {
        let mut hasher = blake3::Hasher::new();
        hasher.update(orig_id.as_bytes());
        hasher.update(b"\0");
        hasher.update(payload);
        if attempt > 0 {
            hasher.update(&attempt.to_le_bytes());
        }
        let hex = hasher.finalize().to_hex();
        let candidate = format!("{prefix}-{ts12}{}", &hex[..12]);
        if tombstones.contains(&candidate) {
            return None;
        }
        if known_payloads.get(&candidate).map(Vec::as_slice) == Some(payload) {
            return None;
        }
        if !used.contains(&candidate) {
            return Some(candidate);
        }
    }
    unreachable!()
}

fn merge_items<T, FBytes, FId, FSetId>(
    prefix: char,
    mine: &[T],
    theirs: &[T],
    tombstones: &BTreeSet<String>,
    payload_bytes: FBytes,
    get_id: FId,
    set_id: FSetId,
) -> Vec<T>
where
    T: Clone,
    FBytes: Fn(&T) -> Vec<u8>,
    FId: Fn(&T) -> &str,
    FSetId: Fn(&mut T, String),
{
    let mut grouped: BTreeMap<String, Vec<(String, Vec<u8>, T)>> = BTreeMap::new();
    for item in mine.iter().chain(theirs.iter()) {
        let id = get_id(item);
        if tombstones.contains(id) {
            continue;
        }
        let bytes = payload_bytes(item);
        let hash = payload_hash_hex(&bytes);
        let bucket = grouped.entry(id.to_string()).or_default();
        if !bucket.iter().any(|(_, b, _)| b == &bytes) {
            bucket.push((hash, bytes, item.clone()));
        }
    }

    for variants in grouped.values_mut() {
        variants.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    }

    let mut used: BTreeSet<String> = grouped.keys().cloned().collect();
    used.extend(tombstones.iter().cloned());

    let mut known_payloads: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (orig_id, variants) in &grouped {
        if let Some((_, bytes, _)) = variants.first() {
            known_payloads.insert(orig_id.clone(), bytes.clone());
        }
    }

    let mut out_map: BTreeMap<String, T> = BTreeMap::new();
    for (orig_id, variants) in grouped {
        let mut iter = variants.into_iter();
        if let Some((_, _, first)) = iter.next() {
            out_map.insert(orig_id.clone(), first);
        }
        for (_, bytes, mut extra) in iter {
            if let Some(new_id) =
                derived_collision_id(prefix, &orig_id, &bytes, &used, tombstones, &known_payloads)
            {
                used.insert(new_id.clone());
                known_payloads.insert(new_id.clone(), bytes);
                set_id(&mut extra, new_id.clone());
                out_map.insert(new_id, extra);
            }
        }
    }

    out_map.into_values().collect()
}

pub fn merge_sketches(mine: &SketchDoc, theirs: &SketchDoc) -> Result<SketchDoc> {
    validate_sketch(mine, None)?;
    validate_sketch(theirs, None)?;
    if mine.kind != theirs.kind || mine.aspect != theirs.aspect || mine.vb != theirs.vb {
        return Err(Error::Invalid(
            "cannot combine sketches with different page dimensions".into(),
        ));
    }

    let mut all_tombstones: BTreeSet<String> = BTreeSet::new();
    for id in &mine.tombstones {
        all_tombstones.insert(id.clone());
    }
    for id in &theirs.tombstones {
        all_tombstones.insert(id.clone());
    }

    let strokes = merge_items(
        's',
        &mine.strokes,
        &theirs.strokes,
        &all_tombstones,
        stroke_payload_bytes,
        |s| &s.id,
        |s, id| s.id = id,
    );
    let frames = merge_items(
        'f',
        &mine.frames,
        &theirs.frames,
        &all_tombstones,
        frame_payload_bytes,
        |f| &f.id,
        |f, id| f.id = id,
    );

    let tombstones = cap_tombstones(all_tombstones);

    let pick_mine_underlay = match mine.underlay_rev.cmp(&theirs.underlay_rev) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => match mine.underlay.cmp(&theirs.underlay) {
            Ordering::Greater => true,
            Ordering::Less => false,
            Ordering::Equal => {
                (mine.underlay_visible, mine.underlay_opacity)
                    >= (theirs.underlay_visible, theirs.underlay_opacity)
            }
        },
    };
    let (underlay, underlay_opacity, underlay_visible, underlay_rev) = if pick_mine_underlay {
        (
            mine.underlay.clone(),
            mine.underlay_opacity,
            mine.underlay_visible,
            mine.underlay_rev,
        )
    } else {
        (
            theirs.underlay.clone(),
            theirs.underlay_opacity,
            theirs.underlay_visible,
            theirs.underlay_rev,
        )
    };

    let merged = SketchDoc {
        v: mine.v,
        id: mine.id.clone(),
        kind: mine.kind,
        aspect: mine.aspect,
        vb: mine.vb,
        underlay,
        underlay_opacity,
        underlay_visible,
        underlay_rev,
        layers: mine.layers.clone(),
        strokes,
        frames,
        tombstones,
    };

    validate_sketch(&merged, None)?;
    let _ = serialize_sketch(&merged)?;
    Ok(merged)
}
