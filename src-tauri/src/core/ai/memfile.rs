use std::path::{Path, PathBuf};

use super::model::SceneMemory;
use crate::core::fs::ProjectFs;

pub const DIR: &str = ".kalem/ai";
pub const SCENES: &str = ".kalem/ai/scenes";

pub fn hash(title: &str, body: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(title.as_bytes());
    h.update(b"\n");
    h.update(body.as_bytes());
    h.finalize().to_hex().to_string()
}

pub fn scenes_dir(root: &Path) -> PathBuf {
    root.join(".kalem").join("ai").join("scenes")
}

pub fn file_path(root: &Path, id: &str) -> PathBuf {
    scenes_dir(root).join(format!("{id}.json"))
}

pub fn to_bytes(m: &SceneMemory) -> Vec<u8> {
    let mut s = serde_json::to_string_pretty(m).expect("plain data");
    s.push('\n');
    s.into_bytes()
}

pub const SHAPE_LEN: usize = 64;

pub const SHAPE_MIN: f64 = 0.85;

pub const SMALL_GRAMS: f64 = 12.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    pub grams: u32,
    pub mins: Vec<u32>,
}

fn units(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if super::tokens::is_cjk(c) {
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
            out.push(c.to_string());
        } else if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        } else if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn shape(title: &str, body: &str) -> Shape {
    let u = units(&format!("{title}\n{body}"));
    let n = u.len().clamp(1, 3);
    let grams: Vec<u64> = if u.is_empty() {
        vec![0]
    } else {
        u.windows(n)
            .map(|w| {
                let h = blake3::hash(w.join(" ").as_bytes());
                u64::from_le_bytes(h.as_bytes()[..8].try_into().expect("8 bytes"))
            })
            .collect()
    };
    let mins = (0..SHAPE_LEN as u64)
        .map(|i| {
            let seed = mix(i);
            grams.iter().map(|g| mix(g ^ seed)).min().unwrap_or(0) as u32
        })
        .collect();
    Shape {
        grams: grams.len().min(u32::MAX as usize) as u32,
        mins,
    }
}

pub fn shape_text(shape: &Shape) -> String {
    let mut s = String::with_capacity(3 + (1 + shape.mins.len()) * 8);
    s.push_str("v1:");
    for n in std::iter::once(&shape.grams).chain(&shape.mins) {
        s.push_str(&format!("{n:08x}"));
    }
    s
}

pub fn parse_shape(text: &str) -> Option<Shape> {
    let hex = text.strip_prefix("v1:")?;
    if hex.len() != (1 + SHAPE_LEN) * 8 || !hex.is_ascii() {
        return None;
    }
    let mut n = (0..=SHAPE_LEN).map(|i| u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).ok());
    let grams = n.next()??;
    let mins = n.collect::<Option<Vec<u32>>>()?;
    Some(Shape { grams, mins })
}

pub fn close(was: &Shape, now: &Shape) -> bool {
    if was.grams <= 2 {
        return false;
    }
    let j = similarity(&was.mins, &now.mins);
    if j >= SHAPE_MIN {
        return true;
    }
    let apart = (was.grams as f64 + now.grams as f64) * (1.0 - j) / (1.0 + j);
    j >= 0.5 && apart <= SMALL_GRAMS
}

pub fn similarity(a: &[u32], b: &[u32]) -> f64 {
    if a.len() != SHAPE_LEN || b.len() != SHAPE_LEN {
        return 0.0;
    }
    a.iter().zip(b).filter(|(x, y)| x == y).count() as f64 / SHAPE_LEN as f64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Exact,
    Close,
    Off,
}

pub fn fit(m: &SceneMemory, title: &str, body: &str) -> Fit {
    if m.hash == hash(title, body) {
        return Fit::Exact;
    }
    match m.shape.as_deref().and_then(parse_shape) {
        Some(s) if close(&s, &shape(title, body)) => Fit::Close,
        _ => Fit::Off,
    }
}

pub fn current(m: &SceneMemory, title: &str, body: &str) -> bool {
    fit(m, title, body) != Fit::Off
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Built,
    Stale,
    Missing,
}

pub fn read(fs: &dyn ProjectFs, root: &Path, id: &str) -> Option<SceneMemory> {
    let bytes = fs.read(&file_path(root, id)).ok()?;
    let m: SceneMemory = serde_json::from_slice(&bytes).ok()?;
    (m.v == 1 && m.id == id).then_some(m)
}
