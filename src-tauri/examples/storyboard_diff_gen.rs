use std::env;
use std::fs;
use std::path::PathBuf;

use kalem_lib::core::model::{ComicFormat, PageSide};
use kalem_lib::core::storyboard::{
    ScriptLineKind, SheetMode, format_sheet, format_sheet_with_options, layout, parse, serialize,
};
use serde_json::{Value, json};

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

    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.range(den) < num
    }
}

fn generate_case(seed: u64) -> Value {
    let mut rng = SplitMix64(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1337));
    let formats = [
        (ComicFormat::Manga, "manga"),
        (ComicFormat::Comic, "comic"),
        (ComicFormat::Webtoon, "webtoon"),
    ];
    let (format, format_str) = formats[rng.range(formats.len())];
    let sides = [(PageSide::Left, "left"), (PageSide::Right, "right")];
    let (first_page_side, side_str) = sides[rng.range(sides.len())];
    let first_folio = (rng.range(9) + 1) as u32;
    let page_target = if rng.chance(1, 2) {
        Some(((rng.range(4) + 1) * 8) as u32)
    } else {
        None
    };

    let nl = if rng.chance(1, 2) { "\r\n" } else { "\n" };
    let bom = if rng.chance(1, 4) { "\u{FEFF}" } else { "" };
    let codex_names: Vec<String> = if rng.chance(1, 2) {
        vec!["Ren".into(), "Aya".into(), "Zo\u{00EB}".into()]
    } else {
        vec!["KAI".into()]
    };

    let mut body = String::from(bom);
    if rng.chance(1, 3) {
        body.push_str(&format!("Preamble note for seed {seed}.{nl}{nl}"));
    }

    let blocks = 1 + rng.range(6);
    for b in 0..blocks {
        let kind_roll = rng.range(5);
        if kind_roll == 0 {
            body.push_str(&format!("## Blank{nl}{nl}"));
            continue;
        }
        let is_spread = kind_roll == 1;
        let has_label = rng.chance(2, 3);
        let heading = match (is_spread, has_label) {
            (true, true) => format!("## Spread \u{2014} Scene {seed}_{b}"),
            (true, false) => "## Spread".to_string(),
            (false, true) => format!("## Page \u{2014} Beat {seed}_{b}"),
            (false, false) => "## Page".to_string(),
        };
        body.push_str(&heading);
        body.push_str(nl);

        if is_spread && rng.chance(1, 2) {
            body.push_str(&format!(
                "<!-- spread-meta: {{\"lead_label\":\"L{b}\",\"trail_label\":\"T{b}\",\"rough_side\":\"leading\"}} -->{nl}"
            ));
        }

        if rng.chance(2, 3) {
            let ext = if rng.chance(1, 2) {
                "sketch.json"
            } else {
                "jpg"
            };
            body.push_str(&format!(
                "![rough](../_assets/roughs/s{seed}-b{b}.{ext}){nl}"
            ));
            if ext == "sketch.json" && rng.chance(1, 3) {
                body.push_str(&format!(
                    "![rough underlay](../_assets/roughs/s{seed}-u{b}.jpg){nl}"
                ));
            }
            if is_spread && rng.chance(1, 3) {
                body.push_str(&format!(
                    "![prior rough (leading)](../_assets/roughs/s{seed}-pl{b}.jpg){nl}"
                ));
                body.push_str(&format!(
                    "![prior rough (trailing)](../_assets/roughs/s{seed}-pt{b}.jpg){nl}"
                ));
            }
        }

        let panels = rng.range(5);
        for p in 0..panels {
            body.push_str(nl);
            if rng.chance(1, 3) {
                body.push_str(&format!("### Panel \u{2014} P{p}{nl}"));
            } else {
                body.push_str(&format!("### Panel{nl}"));
            }

            let lines = 1 + rng.range(5);
            for l in 0..lines {
                let reveal = if rng.chance(1, 6) { "[reveal] " } else { "" };
                let line_kind = rng.range(7);
                match line_kind {
                    0 => {
                        body.push_str(&format!("{reveal}[wide] Action beat {b}_{p}_{l}.{nl}"));
                    }
                    1 => {
                        let sp = if rng.chance(1, 2) {
                            "REN"
                        } else {
                            "ZO\u{00CB}"
                        };
                        let modi = if rng.chance(1, 2) { " (whisper)" } else { "" };
                        body.push_str(&format!("{reveal}{sp}{modi}: Line {b}_{p}_{l}.{nl}"));
                        if rng.chance(1, 2) {
                            body.push_str(&format!("  Continuation {b}_{p}_{l}.{nl}"));
                        }
                    }
                    2 => {
                        body.push_str(&format!("SFX: KRAKOOM_{b}_{p}_{l}{nl}"));
                    }
                    3 => {
                        body.push_str(&format!("CAPTION: Caption {b}_{p}_{l}.{nl}"));
                    }
                    4 => {
                        body.push_str(&format!(
                            "REN: Keep {{++added {l}++}} and {{--gone--}} here.{nl}"
                        ));
                    }
                    5 => {
                        body.push_str(&format!("<!-- hidden note {b}_{p}_{l} -->{nl}"));
                    }
                    _ => {
                        body.push_str(&format!(
                            "REN: Split {{~~old~>new~~}} line {l}[^fn{seed}].{nl}"
                        ));
                    }
                }
            }
        }

        if rng.chance(1, 10) && b + 1 < blocks {
            body.push_str(&format!("{{++cross block {b}{nl}"));
            body.push_str(&format!("## Page \u{2014} Inside Critic {b}++}}{nl}"));
        }
        body.push_str(nl);
    }

    if rng.chance(1, 2) {
        body.push_str(&format!("## Notes{nl}Chapter end notes {seed}.{nl}{nl}"));
    }
    if rng.chance(1, 2) {
        body.push_str(&format!("[^fn{seed}]: Footnote body {seed}.{nl}"));
    }

    let doc = parse(&body, &codex_names);
    assert_eq!(
        serialize(&doc),
        body,
        "Rust roundtrip failed for seed {seed}"
    );
    let laid = layout(&doc, format, first_page_side, first_folio, page_target);

    let blocks_json: Vec<Value> = doc
        .blocks
        .iter()
        .map(|b| {
            let panels_json: Vec<Value> = b
                .panels
                .iter()
                .map(|p| {
                    let lines_json: Vec<Value> = p
                        .lines
                        .iter()
                        .filter(|l| l.kind != ScriptLineKind::Blank)
                        .map(|l| {
                            let mut obj = serde_json::Map::new();
                            obj.insert("kind".into(), serde_json::to_value(l.kind).unwrap());
                            obj.insert("cues".into(), json!(l.cues));
                            if let Some(sp) = &l.speaker {
                                obj.insert("speaker".into(), json!(sp));
                            }
                            if let Some(md) = &l.modifier {
                                obj.insert("modifier".into(), json!(md));
                            }
                            if let Some(dl) = &l.delimiter {
                                obj.insert("delimiter".into(), json!(dl));
                            }
                            obj.insert("text".into(), json!(l.text));
                            Value::Object(obj)
                        })
                        .collect();
                    json!({
                        "label": p.label,
                        "has_reveal": p.has_reveal,
                        "lines": lines_json,
                    })
                })
                .collect();
            let mut obj = serde_json::Map::new();
            obj.insert("kind".into(), serde_json::to_value(b.kind).unwrap());
            obj.insert("label".into(), json!(b.label));
            if let Some(sm) = &b.spread_meta {
                obj.insert("spread_meta".into(), serde_json::to_value(sm).unwrap());
            }
            if let Some(r) = &b.rough {
                obj.insert("rough".into(), json!(r.path));
            }
            if let Some(r) = &b.rough_underlay {
                obj.insert("rough_underlay".into(), json!(r.path));
            }
            if let Some(r) = &b.prior_rough_leading {
                obj.insert("prior_rough_leading".into(), json!(r.path));
            }
            if let Some(r) = &b.prior_rough_trailing {
                obj.insert("prior_rough_trailing".into(), json!(r.path));
            }
            obj.insert("has_reveal".into(), json!(b.has_reveal));
            obj.insert(
                "critic_crosses_boundary".into(),
                json!(b.critic_crosses_boundary),
            );
            obj.insert("panels".into(), Value::Array(panels_json));
            Value::Object(obj)
        })
        .collect();

    let rows_json: Vec<Value> = laid
        .rows
        .iter()
        .map(|r| {
            json!({
                "kind": r.kind,
                "turn_after": r.turn_after,
                "slots": r.slots,
            })
        })
        .collect();

    let diag_kinds: Vec<Value> = doc
        .diagnostics
        .iter()
        .map(|d| serde_json::to_value(d.kind).unwrap())
        .collect();

    json!({
        "name": format!("diff_seed_{seed:04}"),
        "format": format_str,
        "first_page_side": side_str,
        "first_folio": first_folio,
        "page_target": page_target,
        "codex_names": codex_names,
        "body": body,
        "expect": {
            "has_bom": doc.has_bom,
            "newline": doc.newline,
            "has_conflict_markers": doc.has_conflict_markers,
            "diagnostics": diag_kinds,
            "blocks": blocks_json,
            "layout": {
                "lead_side": laid.lead_side,
                "trail_side": laid.trail_side,
                "page_count": laid.page_count,
                "script_only": laid.script_only,
                "straddle_blocks": laid.straddle_blocks,
                "reveal_passes": laid.reveal_passes,
                "reveal_warns": laid.reveal_warns,
                "next_chapter": laid.next_chapter,
                "rows": rows_json,
            },
            "sheet_lettering": format_sheet(&doc, &laid, SheetMode::Lettering),
            "sheet_full": format_sheet(&doc, &laid, SheetMode::Full),
            "sheet_balloons": format_sheet_with_options(&doc, &laid, SheetMode::Balloons, false),
            "sheet_balloons_sfx": format_sheet_with_options(&doc, &laid, SheetMode::Balloons, true),
        }
    })
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let count: u64 = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .or_else(|| {
            env::var("KALEM_PARITY_DOCS")
                .ok()
                .and_then(|s| s.parse().ok())
        })
        .unwrap_or(500);
    let out_path: Option<PathBuf> = args.get(2).map(PathBuf::from);

    let cases: Vec<Value> = (1..=count).map(generate_case).collect();
    let payload = serde_json::to_string(&json!({ "cases": cases })).unwrap();

    if let Some(path) = out_path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, payload).unwrap();
    } else {
        println!("{payload}");
    }
}
