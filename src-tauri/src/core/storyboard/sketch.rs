use std::collections::{BTreeSet, HashSet};
use std::fmt::{self, Write as _};
use std::time::{SystemTime, UNIX_EPOCH};

use rand::RngExt;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::roughs::{is_valid_rough_rel_path, is_valid_sketch_id};
use crate::core::{Error, Result};

pub const SKETCH_VERSION: u32 = 1;
pub const MAX_STROKES: usize = 4_000;
pub const MAX_POINTS_PER_STROKE: usize = 2_000;
pub const MAX_TOTAL_POINTS: usize = 50_000;
pub const MAX_FRAMES: usize = 128;
pub const MAX_TOMBSTONES: usize = 8_000;
pub const MAX_SKETCH_BYTES: usize = 2_097_152;
pub const MAX_JSON_DEPTH: usize = 8;
pub const MAX_UNDERLAY_LEAF_LEN: usize = 128;
pub const VIEWBOX_MARGIN: i32 = 200;
pub const MIN_FRAME_SIZE: i32 = 20;
pub const MAX_FRAME_VERTICES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SketchKind {
    Page,
    Spread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SketchAspect {
    MangaB5,
    ComicUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SketchLayerId {
    Rough,
    Ink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SketchColor {
    Black,
    Blue,
    Gray,
    Red,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SketchSize {
    Fine,
    Med,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SketchLayerState {
    pub visible: bool,
    pub opacity: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SketchLayers {
    pub rough: SketchLayerState,
    pub ink: SketchLayerState,
}

impl Default for SketchLayers {
    fn default() -> Self {
        Self {
            rough: SketchLayerState {
                visible: true,
                opacity: 70,
            },
            ink: SketchLayerState {
                visible: true,
                opacity: 100,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SketchStroke {
    pub id: String,
    pub layer: SketchLayerId,
    pub color: SketchColor,
    pub size: SketchSize,
    pub pts: Vec<[i32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SketchFrame {
    pub id: String,
    pub layer: SketchLayerId,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub poly: Option<Vec<[i32; 2]>>,
}

fn default_underlay_opacity() -> u8 {
    25
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SketchDoc {
    pub v: u32,
    pub id: String,
    pub kind: SketchKind,
    pub aspect: SketchAspect,
    pub vb: [i32; 2],
    #[serde(default)]
    pub underlay: Option<String>,
    #[serde(default = "default_underlay_opacity")]
    pub underlay_opacity: u8,
    #[serde(default = "default_true")]
    pub underlay_visible: bool,
    #[serde(default)]
    pub underlay_rev: u32,
    pub layers: SketchLayers,
    pub strokes: Vec<SketchStroke>,
    pub frames: Vec<SketchFrame>,
    #[serde(default)]
    pub tombstones: Vec<String>,
}

impl SketchDoc {
    pub fn empty(id: String, kind: SketchKind, aspect: SketchAspect) -> Self {
        Self {
            v: SKETCH_VERSION,
            id,
            kind,
            aspect,
            vb: expected_vb(kind, aspect),
            underlay: None,
            underlay_opacity: 25,
            underlay_visible: true,
            underlay_rev: 0,
            layers: SketchLayers::default(),
            strokes: Vec::new(),
            frames: Vec::new(),
            tombstones: Vec::new(),
        }
    }
}

pub fn expected_vb(kind: SketchKind, aspect: SketchAspect) -> [i32; 2] {
    match (kind, aspect) {
        (SketchKind::Page, SketchAspect::MangaB5) => [1000, 1414],
        (SketchKind::Page, SketchAspect::ComicUs) => [1000, 1500],
        (SketchKind::Spread, SketchAspect::MangaB5) => [2000, 1414],
        (SketchKind::Spread, SketchAspect::ComicUs) => [2000, 1500],
    }
}

pub fn is_valid_item_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("s-").or_else(|| id.strip_prefix("f-")) else {
        return false;
    };
    (8..=32).contains(&rest.len())
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn is_valid_underlay_leaf(leaf: &str) -> bool {
    !leaf.is_empty()
        && leaf.len() <= MAX_UNDERLAY_LEAF_LEN
        && leaf.bytes().all(|b| (0x20..=0x7E).contains(&b))
        && is_valid_rough_rel_path(&format!("_assets/roughs/{leaf}"))
}

pub fn new_sketch_id() -> String {
    let bytes: [u8; 6] = rand::rng().random();
    let mut out = String::with_capacity(15);
    out.push_str("sk-");
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn format_monotonic_id(prefix: char, epoch_ms: u64, rand_bytes: [u8; 6]) -> String {
    let masked_ms = epoch_ms & 0x0000_FFFF_FFFF_FFFF;
    let mut out = String::with_capacity(26);
    let _ = write!(&mut out, "{prefix}-{masked_ms:012x}");
    for b in rand_bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn new_item_id(prefix: char) -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let rand_bytes: [u8; 6] = rand::rng().random();
    format_monotonic_id(prefix, ms, rand_bytes)
}

pub(crate) fn cap_tombstones(set: BTreeSet<String>) -> Vec<String> {
    let mut by_age: Vec<String> = set.into_iter().collect();
    if by_age.len() > MAX_TOMBSTONES {
        by_age.sort_by(|a, b| {
            let a_rest = a.get(2..).unwrap_or("");
            let b_rest = b.get(2..).unwrap_or("");
            a_rest.cmp(b_rest).then_with(|| a.cmp(b))
        });
        let drop_n = by_age.len() - MAX_TOMBSTONES;
        by_age.drain(..drop_n);
        by_age.sort();
    }
    by_age
}

pub fn normalize_tombstones(tombstones: &mut Vec<String>) -> Result<()> {
    let mut set = BTreeSet::new();
    for id in tombstones.iter() {
        if !is_valid_item_id(id) {
            return Err(Error::Invalid(format!("invalid tombstone id: {id}")));
        }
        set.insert(id.clone());
    }
    *tombstones = cap_tombstones(set);
    Ok(())
}

fn poly_bounds(poly: &[[i32; 2]]) -> Option<(i32, i32, i32, i32)> {
    let &[x0, y0] = poly.first()?;
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (x0, x0, y0, y0);
    for &[x, y] in &poly[1..] {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    Some((
        min_x,
        min_y,
        max_x.saturating_sub(min_x),
        max_y.saturating_sub(min_y),
    ))
}

fn poly_area2(poly: &[[i32; 2]]) -> i64 {
    if poly.len() < 3 {
        return 0;
    }
    let mut sum: i64 = 0;
    for i in 0..poly.len() {
        let [x1, y1] = poly[i];
        let [x2, y2] = poly[(i + 1) % poly.len()];
        sum += i64::from(x1) * i64::from(y2) - i64::from(x2) * i64::from(y1);
    }
    sum.abs()
}

fn is_convex_poly(poly: &[[i32; 2]]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut sign: i64 = 0;
    for i in 0..n {
        let [ax, ay] = poly[i];
        let [bx, by] = poly[(i + 1) % n];
        let [cx, cy] = poly[(i + 2) % n];
        let cross =
            i64::from(bx - ax) * i64::from(cy - by) - i64::from(by - ay) * i64::from(cx - bx);
        if cross != 0 {
            let s = cross.signum();
            if sign == 0 {
                sign = s;
            } else if sign != s {
                return false;
            }
        }
    }
    sign != 0
}

fn validate_frame_poly(
    f: &SketchFrame,
    poly: &[[i32; 2]],
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
) -> Result<()> {
    let id = &f.id;
    if poly.len() < 3 || poly.len() > MAX_FRAME_VERTICES {
        return Err(Error::Invalid(format!(
            "frame {id} polygon vertex count {} must be in 3..={MAX_FRAME_VERTICES}",
            poly.len()
        )));
    }
    for &[px, py] in poly {
        if px < min_x || px > max_x || py < min_y || py > max_y {
            return Err(Error::Invalid(format!(
                "frame {id} polygon point ({px}, {py}) out of bounds"
            )));
        }
    }
    let Some((bx, by, bw, bh)) = poly_bounds(poly) else {
        return Err(Error::Invalid(format!("frame {id} polygon empty")));
    };
    if bw < MIN_FRAME_SIZE || bh < MIN_FRAME_SIZE || poly_area2(poly) == 0 {
        return Err(Error::Invalid(format!("frame {id} polygon degenerate")));
    }
    if !is_convex_poly(poly) {
        return Err(Error::Invalid(format!("frame {id} polygon must be convex")));
    }
    if bx != f.x || by != f.y || bw != f.w || bh != f.h {
        return Err(Error::Invalid(format!(
            "frame {id} polygon bounds ({bx},{by},{bw},{bh}) do not match frame rect"
        )));
    }
    Ok(())
}

pub fn validate_sketch(doc: &SketchDoc, expected_id: Option<&str>) -> Result<()> {
    if doc.v > SKETCH_VERSION {
        return Err(Error::UnsupportedVersion(format!(
            "sketch format v{} requires a newer Kalem",
            doc.v
        )));
    }
    if doc.v != SKETCH_VERSION {
        return Err(Error::Invalid(format!("invalid sketch version: {}", doc.v)));
    }
    if !is_valid_sketch_id(&doc.id) {
        return Err(Error::Invalid(format!("invalid sketch id: {}", doc.id)));
    }
    if let Some(stem) = expected_id
        && doc.id != stem
    {
        return Err(Error::Invalid(format!(
            "sketch id {} does not match filename stem {stem}",
            doc.id
        )));
    }
    let want_vb = expected_vb(doc.kind, doc.aspect);
    if doc.vb != want_vb {
        return Err(Error::Invalid(format!(
            "sketch viewBox {:?} does not match {:?}/{:?} ({:?})",
            doc.vb, doc.kind, doc.aspect, want_vb
        )));
    }
    if doc.underlay_opacity > 100 {
        return Err(Error::Invalid("underlay_opacity must be in 0..=100".into()));
    }
    if doc.layers.rough.opacity > 100 || doc.layers.ink.opacity > 100 {
        return Err(Error::Invalid("layer opacity must be in 0..=100".into()));
    }
    if let Some(ref leaf) = doc.underlay
        && !is_valid_underlay_leaf(leaf)
    {
        return Err(Error::Invalid(format!("invalid sketch underlay: {leaf}")));
    }
    if doc.strokes.len() > MAX_STROKES {
        return Err(Error::Invalid(format!(
            "sketch exceeds maximum stroke count ({MAX_STROKES})"
        )));
    }
    if doc.frames.len() > MAX_FRAMES {
        return Err(Error::Invalid(format!(
            "sketch exceeds maximum frame count ({MAX_FRAMES})"
        )));
    }
    if doc.tombstones.len() > MAX_TOMBSTONES {
        return Err(Error::Invalid(format!(
            "sketch exceeds maximum tombstone count ({MAX_TOMBSTONES})"
        )));
    }

    let min_x = -VIEWBOX_MARGIN;
    let max_x = doc.vb[0] + VIEWBOX_MARGIN;
    let min_y = -VIEWBOX_MARGIN;
    let max_y = doc.vb[1] + VIEWBOX_MARGIN;

    let mut stroke_ids = HashSet::with_capacity(doc.strokes.len());
    let mut total_points = 0usize;
    for s in &doc.strokes {
        if !is_valid_item_id(&s.id) {
            return Err(Error::Invalid(format!("invalid stroke id: {}", s.id)));
        }
        if !stroke_ids.insert(s.id.as_str()) {
            return Err(Error::Invalid(format!("duplicate stroke id: {}", s.id)));
        }
        if s.pts.is_empty() || s.pts.len() > MAX_POINTS_PER_STROKE {
            return Err(Error::Invalid(format!(
                "stroke {} point count {} must be in 1..={MAX_POINTS_PER_STROKE}",
                s.id,
                s.pts.len()
            )));
        }
        total_points = total_points.saturating_add(s.pts.len());
        if total_points > MAX_TOTAL_POINTS {
            return Err(Error::Invalid(format!(
                "sketch exceeds maximum total points ({MAX_TOTAL_POINTS})"
            )));
        }
        for &[x, y, p] in &s.pts {
            if x < min_x || x > max_x || y < min_y || y > max_y {
                return Err(Error::Invalid(format!(
                    "stroke {} point ({x}, {y}) out of bounds",
                    s.id
                )));
            }
            if !(1..=255).contains(&p) {
                return Err(Error::Invalid(format!(
                    "stroke {} pressure {p} must be in 1..=255",
                    s.id
                )));
            }
        }
    }

    let mut frame_ids = HashSet::with_capacity(doc.frames.len());
    for f in &doc.frames {
        if !is_valid_item_id(&f.id) {
            return Err(Error::Invalid(format!("invalid frame id: {}", f.id)));
        }
        if !frame_ids.insert(f.id.as_str()) {
            return Err(Error::Invalid(format!("duplicate frame id: {}", f.id)));
        }
        if f.w < MIN_FRAME_SIZE || f.h < MIN_FRAME_SIZE {
            return Err(Error::Invalid(format!(
                "frame {} dimensions {}x{} below minimum {MIN_FRAME_SIZE}",
                f.id, f.w, f.h
            )));
        }
        let right = f.x.checked_add(f.w);
        let bottom = f.y.checked_add(f.h);
        if f.x < min_x
            || f.y < min_y
            || right.is_none_or(|r| r > max_x)
            || bottom.is_none_or(|b| b > max_y)
        {
            return Err(Error::Invalid(format!(
                "frame {} bounds out of viewBox margin",
                f.id
            )));
        }
        if let Some(ref poly) = f.poly {
            validate_frame_poly(f, poly, min_x, max_x, min_y, max_y)?;
        }
    }

    let mut tomb_ids = HashSet::with_capacity(doc.tombstones.len());
    for id in &doc.tombstones {
        if !is_valid_item_id(id) {
            return Err(Error::Invalid(format!("invalid tombstone id: {id}")));
        }
        if !tomb_ids.insert(id.as_str()) {
            return Err(Error::Invalid(format!("duplicate tombstone id: {id}")));
        }
    }

    Ok(())
}

struct StrictScanVisitor {
    depth: usize,
    is_root: bool,
}

enum ScannedVersion {
    None,
    Int(u64),
    Invalid,
}

struct RootScanResult {
    version: ScannedVersion,
}

impl<'de> Visitor<'de> for StrictScanVisitor {
    type Value = RootScanResult;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a valid JSON value within depth limit and without duplicate keys")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
        if !v.is_finite() {
            return Err(E::custom("non-finite number"));
        }
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_str<E: de::Error>(self, _: &str) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let next_depth = self.depth + 1;
        if next_depth > MAX_JSON_DEPTH {
            return Err(de::Error::custom("JSON nesting depth exceeds limit"));
        }
        while seq
            .next_element_seed(StrictScanSeed {
                depth: next_depth,
                capture_int: false,
            })?
            .is_some()
        {}
        Ok(RootScanResult {
            version: ScannedVersion::None,
        })
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut map: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let next_depth = self.depth + 1;
        if next_depth > MAX_JSON_DEPTH {
            return Err(de::Error::custom("JSON nesting depth exceeds limit"));
        }
        let mut keys = HashSet::new();
        let mut version = ScannedVersion::None;
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key.clone()) {
                return Err(de::Error::custom(format!("duplicate JSON key: {key}")));
            }
            let capture_int = self.is_root && key == "v";
            let child = map.next_value_seed(StrictScanSeed {
                depth: next_depth,
                capture_int,
            })?;
            if capture_int {
                version = child.version;
            }
        }
        Ok(RootScanResult { version })
    }
}

struct StrictScanSeed {
    depth: usize,
    capture_int: bool,
}

impl<'de> de::DeserializeSeed<'de> for StrictScanSeed {
    type Value = RootScanResult;

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        if self.capture_int {
            deserializer.deserialize_any(VersionCaptureVisitor)
        } else {
            deserializer.deserialize_any(StrictScanVisitor {
                depth: self.depth,
                is_root: false,
            })
        }
    }
}

struct VersionCaptureVisitor;

impl<'de> Visitor<'de> for VersionCaptureVisitor {
    type Value = RootScanResult;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sketch version integer")
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::Int(v),
        })
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
        let version = u64::try_from(v).map_or(ScannedVersion::Invalid, ScannedVersion::Int);
        Ok(RootScanResult { version })
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::Invalid,
        })
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::Invalid,
        })
    }

    fn visit_str<E: de::Error>(self, _: &str) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::Invalid,
        })
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(RootScanResult {
            version: ScannedVersion::Invalid,
        })
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(RootScanResult {
            version: ScannedVersion::Invalid,
        })
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut map: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(RootScanResult {
            version: ScannedVersion::Invalid,
        })
    }
}

pub fn parse_sketch(bytes: &[u8], expected_id: Option<&str>) -> Result<SketchDoc> {
    if bytes.len() > MAX_SKETCH_BYTES {
        return Err(Error::Invalid(format!(
            "sketch file exceeds maximum size ({MAX_SKETCH_BYTES} bytes)"
        )));
    }
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let scan = de
        .deserialize_map(StrictScanVisitor {
            depth: 0,
            is_root: true,
        })
        .map_err(|e| Error::Invalid(format!("invalid sketch JSON: {e}")))?;
    de.end()
        .map_err(|e| Error::Invalid(format!("invalid trailing JSON in sketch: {e}")))?;

    match scan.version {
        ScannedVersion::Int(v) if v > u64::from(SKETCH_VERSION) => {
            return Err(Error::UnsupportedVersion(format!(
                "sketch format v{v} requires a newer Kalem"
            )));
        }
        ScannedVersion::Int(v) if v == u64::from(SKETCH_VERSION) => {}
        _ => {
            return Err(Error::Invalid("missing or invalid sketch version".into()));
        }
    }

    let doc: SketchDoc = serde_json::from_slice(bytes)
        .map_err(|e| Error::Invalid(format!("invalid sketch schema: {e}")))?;
    validate_sketch(&doc, expected_id)?;
    Ok(doc)
}

pub fn serialize_sketch(doc: &SketchDoc) -> Result<Vec<u8>> {
    validate_sketch(doc, None)?;
    let mut out = String::with_capacity(512);
    out.push_str("{\n");
    let _ = writeln!(&mut out, "  \"v\": {},", doc.v);
    let _ = writeln!(
        &mut out,
        "  \"id\": {},",
        serde_json::to_string(&doc.id).map_err(|e| Error::Invalid(e.to_string()))?
    );
    let _ = writeln!(
        &mut out,
        "  \"kind\": {},",
        serde_json::to_string(&doc.kind).map_err(|e| Error::Invalid(e.to_string()))?
    );
    let _ = writeln!(
        &mut out,
        "  \"aspect\": {},",
        serde_json::to_string(&doc.aspect).map_err(|e| Error::Invalid(e.to_string()))?
    );
    let _ = writeln!(&mut out, "  \"vb\": [{}, {}],", doc.vb[0], doc.vb[1]);
    let _ = writeln!(
        &mut out,
        "  \"underlay\": {},",
        serde_json::to_string(&doc.underlay).map_err(|e| Error::Invalid(e.to_string()))?
    );
    let _ = writeln!(
        &mut out,
        "  \"underlay_opacity\": {},",
        doc.underlay_opacity
    );
    let _ = writeln!(
        &mut out,
        "  \"underlay_visible\": {},",
        doc.underlay_visible
    );
    let _ = writeln!(&mut out, "  \"underlay_rev\": {},", doc.underlay_rev);
    out.push_str("  \"layers\": {\n");
    let _ = writeln!(
        &mut out,
        "    \"rough\": {{ \"visible\": {}, \"opacity\": {} }},",
        doc.layers.rough.visible, doc.layers.rough.opacity
    );
    let _ = writeln!(
        &mut out,
        "    \"ink\": {{ \"visible\": {}, \"opacity\": {} }}",
        doc.layers.ink.visible, doc.layers.ink.opacity
    );
    out.push_str("  },\n");

    if doc.strokes.is_empty() {
        out.push_str("  \"strokes\": [],\n");
    } else {
        out.push_str("  \"strokes\": [\n");
        for (i, stroke) in doc.strokes.iter().enumerate() {
            let line = serde_json::to_string(stroke).map_err(|e| Error::Invalid(e.to_string()))?;
            out.push_str("    ");
            out.push_str(&line);
            if i + 1 < doc.strokes.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ],\n");
    }

    if doc.frames.is_empty() {
        out.push_str("  \"frames\": [],\n");
    } else {
        out.push_str("  \"frames\": [\n");
        for (i, frame) in doc.frames.iter().enumerate() {
            let line = serde_json::to_string(frame).map_err(|e| Error::Invalid(e.to_string()))?;
            out.push_str("    ");
            out.push_str(&line);
            if i + 1 < doc.frames.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ],\n");
    }

    if doc.tombstones.is_empty() {
        out.push_str("  \"tombstones\": []\n");
    } else {
        out.push_str("  \"tombstones\": [\n");
        for (i, tomb) in doc.tombstones.iter().enumerate() {
            let line = serde_json::to_string(tomb).map_err(|e| Error::Invalid(e.to_string()))?;
            out.push_str("    ");
            out.push_str(&line);
            if i + 1 < doc.tombstones.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]\n");
    }
    out.push_str("}\n");

    let bytes = out.into_bytes();
    if bytes.len() > MAX_SKETCH_BYTES {
        return Err(Error::Invalid(format!(
            "serialized sketch exceeds maximum size ({MAX_SKETCH_BYTES} bytes)"
        )));
    }
    Ok(bytes)
}

pub fn prepare_sketch_for_save(doc: &mut SketchDoc, expected_id: &str) -> Result<Vec<u8>> {
    normalize_tombstones(&mut doc.tombstones)?;
    validate_sketch(doc, Some(expected_id))?;
    serialize_sketch(doc)
}

pub fn clone_sketch_with_fresh_id(raw_bytes: &[u8], fresh_id: &str) -> Result<Vec<u8>> {
    if !is_valid_sketch_id(fresh_id) {
        return Err(Error::Invalid(format!(
            "invalid fresh sketch id: {fresh_id}"
        )));
    }
    let mut doc = parse_sketch(raw_bytes, None)?;
    doc.id = fresh_id.to_string();
    normalize_tombstones(&mut doc.tombstones)?;
    validate_sketch(&doc, Some(fresh_id))?;
    serialize_sketch(&doc)
}

struct TopLevelStringVisitor<'a> {
    target_key: &'a str,
}

enum FieldValue {
    Str(String),
    Other,
}

struct OptionalStringVisitor;

impl<'de> Visitor<'de> for OptionalStringVisitor {
    type Value = FieldValue;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any JSON value")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
        Ok(FieldValue::Str(v.to_string()))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Self::Value, E> {
        Ok(FieldValue::Other)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> std::result::Result<Self::Value, E> {
        Ok(FieldValue::Other)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> std::result::Result<Self::Value, E> {
        Ok(FieldValue::Other)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<Self::Value, E> {
        Ok(FieldValue::Other)
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        Ok(FieldValue::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(FieldValue::Other)
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut map: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(FieldValue::Other)
    }
}

struct OptionalStringSeed;

impl<'de> de::DeserializeSeed<'de> for OptionalStringSeed {
    type Value = FieldValue;

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        deserializer.deserialize_any(OptionalStringVisitor)
    }
}

impl<'de> Visitor<'de> for TopLevelStringVisitor<'_> {
    type Value = Option<String>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(
        self,
        mut map: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let mut found: Option<String> = None;
        let mut seen = false;
        while let Some(key) = map.next_key::<String>()? {
            if key == self.target_key {
                if seen {
                    return Err(de::Error::custom("duplicate target key"));
                }
                seen = true;
                if let FieldValue::Str(s) = map.next_value_seed(OptionalStringSeed)? {
                    found = Some(s);
                }
            } else {
                let _: IgnoredAny = map.next_value()?;
            }
        }
        Ok(found)
    }
}

fn extract_top_level_string(bytes: &[u8], key: &str) -> Option<String> {
    if bytes.len() > MAX_SKETCH_BYTES {
        return None;
    }
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let val = de
        .deserialize_map(TopLevelStringVisitor { target_key: key })
        .ok()?;
    de.end().ok()?;
    val
}

pub fn extract_sketch_id_streaming(bytes: &[u8]) -> Option<String> {
    extract_top_level_string(bytes, "id").filter(|id| is_valid_sketch_id(id))
}

pub fn extract_sketch_underlay_streaming(bytes: &[u8]) -> Option<String> {
    extract_top_level_string(bytes, "underlay").filter(|leaf| is_valid_underlay_leaf(leaf))
}

pub fn seed_spread_sketch(
    id: String,
    aspect: SketchAspect,
    leading: Option<&SketchDoc>,
    trailing: Option<&SketchDoc>,
    is_rtl: bool,
) -> Result<SketchDoc> {
    let mut doc = SketchDoc::empty(id, SketchKind::Spread, aspect);
    let half_w = doc.vb[0] / 2;
    let (lead_dx, trail_dx) = if is_rtl { (half_w, 0) } else { (0, half_w) };

    let mut append_half = |src: &SketchDoc, dx: i32| {
        let scale_x = if src.vb[0] > 0 {
            half_w as f64 / src.vb[0] as f64
        } else {
            1.0
        };
        let scale_y = if src.vb[1] > 0 {
            doc.vb[1] as f64 / src.vb[1] as f64
        } else {
            1.0
        };
        for s in &src.strokes {
            let pts: Vec<[i32; 3]> = s
                .pts
                .iter()
                .map(|&[x, y, p]| {
                    let nx = (x as f64 * scale_x).round() as i32 + dx;
                    let ny = (y as f64 * scale_y).round() as i32;
                    [
                        nx.clamp(-VIEWBOX_MARGIN, doc.vb[0] + VIEWBOX_MARGIN),
                        ny.clamp(-VIEWBOX_MARGIN, doc.vb[1] + VIEWBOX_MARGIN),
                        p,
                    ]
                })
                .collect();
            doc.strokes.push(SketchStroke {
                id: new_item_id('s'),
                layer: s.layer,
                color: s.color,
                size: s.size,
                pts,
            });
        }
        for f in &src.frames {
            if let Some(ref poly) = f.poly {
                let scaled: Vec<[i32; 2]> = poly
                    .iter()
                    .map(|&[px, py]| {
                        let nx = (px as f64 * scale_x).round() as i32 + dx;
                        let ny = (py as f64 * scale_y).round() as i32;
                        [
                            nx.clamp(-VIEWBOX_MARGIN, doc.vb[0] + VIEWBOX_MARGIN),
                            ny.clamp(-VIEWBOX_MARGIN, doc.vb[1] + VIEWBOX_MARGIN),
                        ]
                    })
                    .collect();
                if let Some((bx, by, bw, bh)) = poly_bounds(&scaled)
                    && bw >= MIN_FRAME_SIZE
                    && bh >= MIN_FRAME_SIZE
                    && poly_area2(&scaled) > 0
                {
                    doc.frames.push(SketchFrame {
                        id: new_item_id('f'),
                        layer: f.layer,
                        x: bx,
                        y: by,
                        w: bw,
                        h: bh,
                        poly: Some(scaled),
                    });
                }
                continue;
            }
            let nx = (f.x as f64 * scale_x).round() as i32 + dx;
            let ny = (f.y as f64 * scale_y).round() as i32;
            let nw = ((f.w as f64 * scale_x).round() as i32).max(MIN_FRAME_SIZE);
            let nh = ((f.h as f64 * scale_y).round() as i32).max(MIN_FRAME_SIZE);
            let cx = nx.clamp(-VIEWBOX_MARGIN, doc.vb[0] + VIEWBOX_MARGIN - MIN_FRAME_SIZE);
            let cy = ny.clamp(-VIEWBOX_MARGIN, doc.vb[1] + VIEWBOX_MARGIN - MIN_FRAME_SIZE);
            let cw = nw.min(doc.vb[0] + VIEWBOX_MARGIN - cx);
            let ch = nh.min(doc.vb[1] + VIEWBOX_MARGIN - cy);
            if cw >= MIN_FRAME_SIZE && ch >= MIN_FRAME_SIZE {
                doc.frames.push(SketchFrame {
                    id: new_item_id('f'),
                    layer: f.layer,
                    x: cx,
                    y: cy,
                    w: cw,
                    h: ch,
                    poly: None,
                });
            }
        }
    };

    if let Some(src) = leading {
        append_half(src, lead_dx);
    }
    if let Some(src) = trailing {
        append_half(src, trail_dx);
    }
    validate_sketch(&doc, None)?;
    Ok(doc)
}
