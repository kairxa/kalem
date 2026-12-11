use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage};
use serde_json::Value;

use super::with_history;
use crate::core::Error;
use crate::core::export::pdf::bundled_fonts;
use crate::core::model::{
    CheckpointReason, CombineMode, ComicPdfMode, ComicPdfOptions, ConflictFileKind,
    DiffGranularity, PageSize, ProjectTemplate, Resolution, RoughAttachInput, SketchReadOutcome,
    SpreadSeed,
};
use crate::core::project::Project;
use crate::core::storyboard::ast;
use crate::core::storyboard::roughs::{
    is_valid_rough_asset_rel_path, is_valid_rough_rel_path, is_valid_sketch_rel_path,
};
use crate::core::storyboard::sketch::{
    MAX_FRAMES, MAX_POINTS_PER_STROKE, MAX_SKETCH_BYTES, MAX_STROKES, MAX_TOMBSTONES,
    MAX_TOTAL_POINTS, SketchAspect, SketchColor, SketchDoc, SketchFrame, SketchKind, SketchLayerId,
    SketchSize, SketchStroke, clone_sketch_with_fresh_id, expected_vb, extract_sketch_id_streaming,
    extract_sketch_underlay_streaming, format_monotonic_id, is_valid_item_id, parse_sketch,
    prepare_sketch_for_save, seed_spread_sketch, serialize_sketch, validate_sketch,
};
use crate::core::storyboard::sketch_merge::merge_sketches;
use crate::core::storyboard::sketch_render::{
    StrokeShape, color_hex, png_dimensions, radius_at, render_sketch_png, render_sketch_svg,
    stroke_ribbon_polygon, underlay_rect,
};
use crate::core::watch::CoreEvent;

fn make_jpeg(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img = RgbImage::from_pixel(w, h, Rgb(rgb));
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&img)
        .unwrap();
    out
}

fn sample_stroke(
    id: &str,
    layer: SketchLayerId,
    color: SketchColor,
    x0: i32,
    y0: i32,
) -> SketchStroke {
    SketchStroke {
        id: id.to_string(),
        layer,
        color,
        size: SketchSize::Med,
        pts: vec![[x0, y0, 128], [x0 + 120, y0 + 40, 200]],
    }
}

fn sample_frame(id: &str, x: i32, y: i32, w: i32, h: i32) -> SketchFrame {
    SketchFrame {
        id: id.to_string(),
        layer: SketchLayerId::Ink,
        x,
        y,
        w,
        h,
        poly: None,
    }
}

fn backdate(path: &Path, secs: u64) {
    let t = SystemTime::now() - Duration::from_secs(secs);
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(t).unwrap();
}

#[test]
fn sketch_schema_limits_and_security_invariants() {
    assert_eq!(
        expected_vb(SketchKind::Page, SketchAspect::MangaB5),
        [1000, 1414]
    );
    assert_eq!(
        expected_vb(SketchKind::Page, SketchAspect::ComicUs),
        [1000, 1500]
    );
    assert_eq!(
        expected_vb(SketchKind::Spread, SketchAspect::MangaB5),
        [2000, 1414]
    );
    assert_eq!(
        expected_vb(SketchKind::Spread, SketchAspect::ComicUs),
        [2000, 1500]
    );

    assert!(is_valid_sketch_rel_path(
        "_assets/roughs/sk-0123456789ab.ksketch.json"
    ));
    assert!(!is_valid_sketch_rel_path(
        "_assets/roughs/SK-0123456789ab.ksketch.json"
    ));
    assert!(!is_valid_sketch_rel_path(
        "_assets/roughs/sk-0123456789AB.ksketch.json"
    ));
    assert!(!is_valid_sketch_rel_path(
        "_assets/roughs/sk-0123456789ab.jpg"
    ));
    assert!(is_valid_rough_asset_rel_path(
        "_assets/roughs/sk-0123456789ab.ksketch.json"
    ));
    assert!(is_valid_rough_asset_rel_path(
        "_assets/roughs/p01-abcdef123456.jpg"
    ));
    assert!(!is_valid_rough_rel_path(
        "_assets/roughs/sk-0123456789ab.ksketch.json"
    ));

    let id = "sk-0123456789ab";
    let base = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    let raw = serialize_sketch(&base).unwrap();
    assert_eq!(parse_sketch(&raw, Some(id)).unwrap(), base);
    assert!(parse_sketch(&raw, Some("sk-fedcba987654")).is_err());

    let bad_vb_zero = String::from_utf8(raw.clone())
        .unwrap()
        .replace("[1000, 1414]", "[0, 0]");
    assert!(parse_sketch(bad_vb_zero.as_bytes(), Some(id)).is_err());

    let bad_vb_huge = String::from_utf8(raw.clone())
        .unwrap()
        .replace("[1000, 1414]", "[10000000, 10000000]");
    assert!(parse_sketch(bad_vb_huge.as_bytes(), Some(id)).is_err());

    let mut empty_pts = base.clone();
    empty_pts.strokes.push(SketchStroke {
        id: "s-0194f1a2b3007f4c9a12e8d1".into(),
        layer: SketchLayerId::Ink,
        color: SketchColor::Black,
        size: SketchSize::Med,
        pts: vec![],
    });
    assert!(serialize_sketch(&empty_pts).is_err());

    let mut bad_opacity = base.clone();
    bad_opacity.underlay_opacity = 101;
    assert!(serialize_sketch(&bad_opacity).is_err());
    let mut bad_layer_opacity = base.clone();
    bad_layer_opacity.layers.rough.opacity = 101;
    assert!(serialize_sketch(&bad_layer_opacity).is_err());

    let dup_key = r#"{"v":1,"v":1,"id":"sk-0123456789ab","kind":"page","aspect":"manga_b5","vb":[1000,1414],"layers":{"rough":{"visible":true,"opacity":70},"ink":{"visible":true,"opacity":100}},"strokes":[],"frames":[]}"#;
    assert!(parse_sketch(dup_key.as_bytes(), Some(id)).is_err());

    let deep = r#"{"v":1,"a":[[[[[[[[1]]]]]]]]}"#;
    assert!(parse_sketch(deep.as_bytes(), Some(id)).is_err());

    let future_v2 = r#"{"v":2,"id":"sk-0123456789ab","future_field":[1.5,"ok"]}"#;
    assert!(matches!(
        parse_sketch(future_v2.as_bytes(), Some(id)),
        Err(Error::UnsupportedVersion(_))
    ));

    let unknown_v1 = r#"{"v":1,"id":"sk-0123456789ab","kind":"page","aspect":"manga_b5","vb":[1000,1414],"extra":1,"layers":{"rough":{"visible":true,"opacity":70},"ink":{"visible":true,"opacity":100}},"strokes":[],"frames":[]}"#;
    assert!(parse_sketch(unknown_v1.as_bytes(), Some(id)).is_err());

    let float_coord = r#"{"v":1,"id":"sk-0123456789ab","kind":"page","aspect":"manga_b5","vb":[1000,1414],"layers":{"rough":{"visible":true,"opacity":70},"ink":{"visible":true,"opacity":100}},"strokes":[{"id":"s-0194f1a2b3007f4c9a12e8d1","layer":"ink","color":"black","size":"med","pts":[[120.5,240,128]]}],"frames":[]}"#;
    assert!(parse_sketch(float_coord.as_bytes(), Some(id)).is_err());

    for bad_underlay in [
        "../secret.jpg",
        "sub/a.jpg",
        "p01\n.jpg",
        "p01.png",
        &format!("{}.jpg", "a".repeat(126)),
    ] {
        let mut d = base.clone();
        d.underlay = Some(bad_underlay.to_string());
        assert!(
            serialize_sketch(&d).is_err(),
            "must reject {bad_underlay:?}"
        );
    }

    let mut maxed = base.clone();
    for i in 0..MAX_STROKES {
        let pts_n = if i < 2000 { 13 } else { 12 };
        maxed.strokes.push(SketchStroke {
            id: format!("s-{i:030}"),
            layer: SketchLayerId::Ink,
            color: SketchColor::Black,
            size: SketchSize::Fine,
            pts: vec![[-200, -200, 255]; pts_n],
        });
    }
    assert_eq!(
        maxed.strokes.iter().map(|s| s.pts.len()).sum::<usize>(),
        MAX_TOTAL_POINTS
    );
    for i in 0..MAX_FRAMES {
        maxed.frames.push(SketchFrame {
            id: format!("f-{i:030}"),
            layer: SketchLayerId::Ink,
            x: 100,
            y: 100,
            w: 200,
            h: 200,
            poly: None,
        });
    }
    for i in 0..MAX_TOMBSTONES {
        maxed.tombstones.push(format!("s-{i:030}"));
    }
    let maxed_bytes = serialize_sketch(&maxed).unwrap();
    assert!(
        maxed_bytes.len() < MAX_SKETCH_BYTES,
        "worst-case maxed sketch ({} B) must stay below 2 MiB",
        maxed_bytes.len()
    );
    assert_eq!(
        extract_sketch_id_streaming(&maxed_bytes).as_deref(),
        Some(id)
    );

    let mut over_pts = maxed.clone();
    over_pts.strokes[0].pts.push([0, 0, 128]);
    assert!(serialize_sketch(&over_pts).is_err());

    let mut over_single = base.clone();
    over_single.strokes.push(SketchStroke {
        id: "s-0194f1a2b3007f4c9a12e8d1".into(),
        layer: SketchLayerId::Ink,
        color: SketchColor::Black,
        size: SketchSize::Fine,
        pts: vec![[10, 10, 128]; MAX_POINTS_PER_STROKE + 1],
    });
    assert!(serialize_sketch(&over_single).is_err());

    let mut over_tombs = base.clone();
    for i in 0..(MAX_TOMBSTONES + 5) {
        over_tombs.tombstones.push(format!("s-{i:024x}"));
    }
    let saved_bytes = prepare_sketch_for_save(&mut over_tombs, id).unwrap();
    let reparsed = parse_sketch(&saved_bytes, Some(id)).unwrap();
    assert_eq!(reparsed.tombstones.len(), MAX_TOMBSTONES);
    assert_eq!(reparsed.tombstones[0], format!("s-{:024x}", 5));

    let body = "## Page — One\n![rough](../_assets/roughs/sk-0123456789ab.ksketch.json)\n![rough underlay](../_assets/roughs/p01-abcdef123456.jpg)\n\n### Panel\nHello.\n";
    let parsed = ast::parse(body, &[]);
    assert_eq!(
        parsed.blocks[0]
            .rough_underlay
            .as_ref()
            .map(|r| r.path.as_str()),
        Some("../_assets/roughs/p01-abcdef123456.jpg")
    );
    let stripped = ast::strip_for_ai(body);
    assert!(!stripped.contains("rough underlay"));
    assert!(!stripped.contains("sk-0123456789ab"));
    assert!(stripped.contains("Hello."));

    let mut with_underlay = base.clone();
    with_underlay.underlay = Some("p01-abcdef123456.jpg".into());
    let u_bytes = serialize_sketch(&with_underlay).unwrap();
    assert_eq!(
        extract_sketch_underlay_streaming(&u_bytes).as_deref(),
        Some("p01-abcdef123456.jpg")
    );
}

#[test]
fn sketch_merge_algebra_and_undo_of_erase_survival() {
    let id = "sk-0123456789ab";
    let mut a = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    a.underlay = Some("a-000000000001.jpg".into());
    a.underlay_rev = 1;
    a.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000001",
        SketchLayerId::Rough,
        SketchColor::Blue,
        100,
        100,
    ));
    a.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000002",
        SketchLayerId::Ink,
        SketchColor::Black,
        200,
        200,
    ));
    a.frames
        .push(sample_frame("f-0194f1a2b300000000000001", 80, 80, 400, 400));

    let mut b = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    b.underlay = Some("z-000000000002.jpg".into());
    b.underlay_rev = 1;
    b.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000002",
        SketchLayerId::Ink,
        SketchColor::Red,
        250,
        260,
    ));
    b.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000003",
        SketchLayerId::Ink,
        SketchColor::Black,
        300,
        300,
    ));
    b.frames
        .push(sample_frame("f-0194f1a2b300000000000001", 90, 90, 420, 420));
    b.tombstones.push("s-0194f1a2b300000000000001".into());

    let ab = merge_sketches(&a, &b).unwrap();
    let ba = merge_sketches(&b, &a).unwrap();
    assert_eq!(
        serialize_sketch(&ab).unwrap(),
        serialize_sketch(&ba).unwrap(),
        "merge(A, B) must equal merge(B, A) byte-for-byte"
    );
    assert_eq!(ab.underlay.as_deref(), Some("z-000000000002.jpg"));
    assert!(
        !ab.strokes
            .iter()
            .any(|s| s.id == "s-0194f1a2b300000000000001"),
        "tombstone must win over stroke"
    );
    assert_eq!(ab.strokes.len(), 3);
    assert_eq!(ab.frames.len(), 2);
    for s in &ab.strokes {
        assert!(is_valid_item_id(&s.id));
    }

    let aa = merge_sketches(&a, &a).unwrap();
    let mut a_sorted = a.clone();
    a_sorted.strokes.sort_by(|x, y| x.id.cmp(&y.id));
    assert_eq!(
        serialize_sketch(&aa).unwrap(),
        serialize_sketch(&a_sorted).unwrap(),
        "merge must be idempotent"
    );

    let mut c = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    c.underlay = None;
    c.underlay_rev = 2;
    c.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000004",
        SketchLayerId::Ink,
        SketchColor::Gray,
        400,
        400,
    ));

    let ab_c = merge_sketches(&ab, &c).unwrap();
    let a_bc = merge_sketches(&a, &merge_sketches(&b, &c).unwrap()).unwrap();
    assert_eq!(
        serialize_sketch(&ab_c).unwrap(),
        serialize_sketch(&a_bc).unwrap(),
        "merge must be associative"
    );
    assert_eq!(
        ab_c.underlay, None,
        "higher underlay_rev clear must survive"
    );
    assert_eq!(ab_c.underlay_rev, 2);

    let mut erased_then_undone =
        SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    erased_then_undone
        .tombstones
        .push("s-0194f1a2b300000000000099".into());
    erased_then_undone.strokes.push(sample_stroke(
        "s-0194f1a2b301000000000099",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    let mut peer = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    peer.tombstones.push("s-0194f1a2b300000000000099".into());
    let combined = merge_sketches(&erased_then_undone, &peer).unwrap();
    assert!(
        combined
            .strokes
            .iter()
            .any(|s| s.id == "s-0194f1a2b301000000000099"),
        "undone stroke with fresh ID must survive peer's tombstone"
    );

    let mut m1 = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    let mut m2 = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    for i in 0..3_000 {
        m1.strokes.push(sample_stroke(
            &format!("s-0194f1a2b300a{i:011x}"),
            SketchLayerId::Ink,
            SketchColor::Black,
            100,
            100,
        ));
        m2.strokes.push(sample_stroke(
            &format!("s-0194f1a2b300b{i:011x}"),
            SketchLayerId::Ink,
            SketchColor::Black,
            100,
            100,
        ));
    }
    assert!(
        merge_sketches(&m1, &m2).is_err(),
        "combine exceeding MAX_STROKES must refuse cleanly"
    );

    let spread = SketchDoc::empty(id.into(), SketchKind::Spread, SketchAspect::MangaB5);
    assert!(merge_sketches(&a, &spread).is_err());

    let mut t1 = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    let mut t2 = SketchDoc::empty(id.into(), SketchKind::Page, SketchAspect::MangaB5);
    for i in 0..5_000 {
        t1.tombstones.push(format!("s-{i:024x}"));
        t2.tombstones.push(format!("s-{:024x}", 5_000 + i));
    }
    let mt = merge_sketches(&t1, &t2).unwrap();
    assert_eq!(mt.tombstones.len(), MAX_TOMBSTONES);
    assert_eq!(mt.tombstones[0], format!("s-{:024x}", 2_000));
}

#[test]
fn sketch_contract_fixture_and_render_parity() {
    let fixture_path = super::fixture_dir("contract").join("sketch.json");
    let raw = std::fs::read_to_string(&fixture_path).expect("contract/sketch.json present");
    let v: Value = serde_json::from_str(&raw).unwrap();

    for case in v["monotonic_ids"].as_array().unwrap() {
        let prefix = case["prefix"].as_str().unwrap().chars().next().unwrap();
        let ms = case["epoch_ms"].as_u64().unwrap();
        let rb_arr = case["rand_bytes"].as_array().unwrap();
        let mut rb = [0u8; 6];
        for (i, b) in rb_arr.iter().enumerate() {
            rb[i] = b.as_u64().unwrap() as u8;
        }
        let got = format_monotonic_id(prefix, ms, rb);
        let want = case["expected"].as_str().unwrap();
        assert_eq!(got, want);
        assert_eq!(got.len(), 26);
        assert!(is_valid_item_id(&got));
    }

    let pal = v["palette"].as_object().unwrap();
    assert_eq!(
        color_hex(SketchColor::Black),
        pal["black"].as_str().unwrap()
    );
    assert_eq!(color_hex(SketchColor::Blue), pal["blue"].as_str().unwrap());
    assert_eq!(color_hex(SketchColor::Gray), pal["gray"].as_str().unwrap());
    assert_eq!(color_hex(SketchColor::Red), pal["red"].as_str().unwrap());

    for case in v["underlay_rects"].as_array().unwrap() {
        let r = underlay_rect(
            case["vb_w"].as_f64().unwrap(),
            case["vb_h"].as_f64().unwrap(),
            case["img_w"].as_f64().unwrap(),
            case["img_h"].as_f64().unwrap(),
        );
        let exp = &case["expected"];
        assert!((r.x - exp["x"].as_f64().unwrap()).abs() < 1e-6);
        assert!((r.y - exp["y"].as_f64().unwrap()).abs() < 1e-6);
        assert!((r.w - exp["w"].as_f64().unwrap()).abs() < 1e-6);
        assert!((r.h - exp["h"].as_f64().unwrap()).abs() < 1e-6);
    }

    for case in v["ribbons"].as_array().unwrap() {
        let size = match case["size"].as_str().unwrap() {
            "fine" => SketchSize::Fine,
            "med" => SketchSize::Med,
            "bold" => SketchSize::Bold,
            other => panic!("unexpected size {other}"),
        };
        let pts: Vec<[i32; 3]> = case["pts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let a = p.as_array().unwrap();
                [
                    a[0].as_i64().unwrap() as i32,
                    a[1].as_i64().unwrap() as i32,
                    a[2].as_i64().unwrap() as i32,
                ]
            })
            .collect();
        let shape = stroke_ribbon_polygon(&pts, size);
        match case["kind"].as_str().unwrap() {
            "circle" => match shape {
                StrokeShape::Circle { cx, cy, r } => {
                    assert!((cx - case["cx"].as_f64().unwrap()).abs() < 1e-6);
                    assert!((cy - case["cy"].as_f64().unwrap()).abs() < 1e-6);
                    assert!((r - case["r"].as_f64().unwrap()).abs() < 1e-6);
                }
                other => panic!("expected circle, got {other:?}"),
            },
            "polygon" => match shape {
                StrokeShape::Polygon(poly) => {
                    let want = case["vertices"].as_array().unwrap();
                    assert_eq!(poly.len(), want.len());
                    for (got_pt, want_pt) in poly.iter().zip(want.iter()) {
                        let wa = want_pt.as_array().unwrap();
                        assert!((got_pt[0] - wa[0].as_f64().unwrap()).abs() < 1e-4);
                        assert!((got_pt[1] - wa[1].as_f64().unwrap()).abs() < 1e-4);
                    }
                }
                other => panic!("expected polygon, got {other:?}"),
            },
            other => panic!("unexpected kind {other}"),
        }
    }

    assert!((radius_at(SketchSize::Med, 128) - 3.7208823529411766).abs() < 1e-6);

    let mut zigzag = SketchDoc::empty(
        "sk-0123456789ab".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    zigzag.strokes.push(SketchStroke {
        id: "s-0194f1a2b300000000000010".into(),
        layer: SketchLayerId::Ink,
        color: SketchColor::Black,
        size: SketchSize::Bold,
        pts: vec![
            [400, 500, 255],
            [600, 500, 255],
            [400, 504, 255],
            [600, 504, 255],
        ],
    });
    let svg = render_sketch_svg(&zigzag, false);
    assert!(svg.contains("fill-rule=\"nonzero\""));
    assert!(!svg.contains("<script"));
    let svg_no_ns = svg.replace("xmlns=\"http://www.w3.org/2000/svg\"", "");
    assert!(
        !svg_no_ns.contains("http://")
            && !svg_no_ns.contains("https://")
            && !svg_no_ns.contains("href")
            && !svg_no_ns.contains("url(")
    );
    let png = render_sketch_png(&zigzag, None, false).unwrap();
    let img = ImageReader::new(std::io::Cursor::new(&png))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgb8();
    let (w, h, scale) = png_dimensions(zigzag.vb);
    assert_eq!((img.width(), img.height()), (w, h));
    let px = img.get_pixel(
        (500.0 * scale).round() as u32,
        (502.0 * scale).round() as u32,
    );
    assert!(
        px.0[0] < 60 && px.0[1] < 60 && px.0[2] < 60,
        "self-intersecting zig-zag center must stay filled solid under nonzero winding: {px:?}"
    );

    let mut four_panel = SketchDoc::empty(
        "sk-0123456789ab".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    four_panel.underlay = Some("u-000000000001.jpg".into());
    four_panel.underlay_opacity = 40;
    four_panel.underlay_visible = true;
    four_panel
        .frames
        .push(sample_frame("f-0194f1a2b300000000000001", 80, 80, 400, 600));
    four_panel.frames.push(sample_frame(
        "f-0194f1a2b300000000000002",
        520,
        80,
        400,
        600,
    ));
    four_panel.frames.push(sample_frame(
        "f-0194f1a2b300000000000003",
        80,
        720,
        400,
        600,
    ));
    four_panel.frames.push(sample_frame(
        "f-0194f1a2b300000000000004",
        520,
        720,
        400,
        600,
    ));
    four_panel.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000001",
        SketchLayerId::Rough,
        SketchColor::Blue,
        150,
        200,
    ));
    let underlay_jpg = make_jpeg(500, 707, [20, 120, 220]);
    let png_no_u = render_sketch_png(&four_panel, Some(&underlay_jpg), false).unwrap();
    let png_with_u = render_sketch_png(&four_panel, Some(&underlay_jpg), true).unwrap();
    let img_no_u = ImageReader::new(std::io::Cursor::new(&png_no_u))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgb8();
    let img_with_u = ImageReader::new(std::io::Cursor::new(&png_with_u))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .to_rgb8();
    assert_eq!(img_no_u.get_pixel(50, 50).0, [255, 255, 255]);
    let center_with_u = img_with_u.get_pixel(50, 50).0;
    assert!(
        center_with_u[0] < 200 && center_with_u[2] > 220,
        "underlay composited at 40% opacity must tint paper: {center_with_u:?}"
    );

    let mut spread = SketchDoc::empty(
        "sk-abcdef012345".into(),
        SketchKind::Spread,
        SketchAspect::MangaB5,
    );
    spread.frames.push(sample_frame(
        "f-0194f1a2b300000000000011",
        1100,
        100,
        800,
        1200,
    ));
    let spread_png = render_sketch_png(&spread, None, false).unwrap();
    let dec = ImageReader::new(std::io::Cursor::new(&spread_png))
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    assert_eq!(dec.dimensions(), (1600, 1131));
}

#[test]
fn comic_pdf_renders_40_dense_sketch_pages_with_and_without_underlay() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("pdf-40-sketches");
    let mut p = Project::create_options(
        &root,
        "Dense Manga",
        Some(ProjectTemplate::Comic),
        Some("en"),
    )
    .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let jpg = make_jpeg(400, 560, [180, 200, 220]);
    let b64 = base64::engine::general_purpose::STANDARD.encode(&jpg);
    let attached = p
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "u01.jpg".into(),
                data_b64: b64,
            },
        )
        .unwrap();
    let u_leaf = attached
        .asset
        .path
        .strip_prefix("_assets/roughs/")
        .unwrap()
        .to_string();

    let mut body = String::new();
    for page_idx in 0..40 {
        let created = p
            .storyboard_sketch_create(
                SketchKind::Page,
                SketchAspect::MangaB5,
                Some(u_leaf.clone()),
                None,
                None,
            )
            .unwrap();
        let mut sk = created.sketch;
        for s in 0..25 {
            let y = 100 + s * 45;
            sk.strokes.push(SketchStroke {
                id: format!("s-0194f1a2b3{:02x}{:012x}", page_idx, s),
                layer: if s % 2 == 0 {
                    SketchLayerId::Rough
                } else {
                    SketchLayerId::Ink
                },
                color: if s % 2 == 0 {
                    SketchColor::Blue
                } else {
                    SketchColor::Black
                },
                size: SketchSize::Med,
                pts: vec![
                    [80, y, 100],
                    [300, y + 12, 180],
                    [520, y - 8, 220],
                    [780, y + 6, 140],
                    [920, y, 90],
                ],
            });
        }
        sk.frames
            .push(sample_frame("f-0194f1a2b300000000000001", 70, 70, 860, 620));
        sk.frames.push(sample_frame(
            "f-0194f1a2b300000000000002",
            70,
            720,
            860,
            620,
        ));
        p.storyboard_sketch_save(&created.rel_path, sk, &created.rev_hash)
            .unwrap();
        body.push_str(&format!(
            "## Page — P{}\n![rough](../{})\n![rough underlay](../_assets/roughs/{})\n\n### Panel\nAction beat {}.\n\n",
            page_idx + 1,
            created.rel_path,
            u_leaf,
            page_idx + 1
        ));
    }

    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(&ch_id, &body, &doc.hash).unwrap();

    let out_no_u = tmp.path().join("dense-40-no-underlay.pdf");
    let res_no_u = p
        .comic_export_pdf(
            &ch_id,
            &ComicPdfOptions {
                mode: ComicPdfMode::RoughStoryboard,
                page: PageSize::A4,
                spread_pairs: true,
                include_sketch_underlay: false,
            },
            &out_no_u,
            bundled_fonts(),
        )
        .unwrap();
    assert!(res_no_u.pages >= 20);
    assert!(res_no_u.warnings.is_empty());
    let bytes_no_u = std::fs::read(&res_no_u.path).unwrap();
    assert!(bytes_no_u.starts_with(b"%PDF-"));

    let out_with_u = tmp.path().join("dense-40-with-underlay.pdf");
    let res_with_u = p
        .comic_export_pdf(
            &ch_id,
            &ComicPdfOptions {
                mode: ComicPdfMode::RoughStoryboard,
                page: PageSize::A4,
                spread_pairs: true,
                include_sketch_underlay: true,
            },
            &out_with_u,
            bundled_fonts(),
        )
        .unwrap();
    assert!(res_with_u.pages >= 20);
    let bytes_with_u = std::fs::read(&res_with_u.path).unwrap();
    assert!(bytes_with_u.starts_with(b"%PDF-"));
    assert!(bytes_with_u.len() > bytes_no_u.len());
}

#[test]
fn project_sketch_lifecycle_copy_on_write_recovery_live_resolve_and_events() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("sketch-lifecycle");
    let mut p =
        Project::create_options(&root, "Pad", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_events = Arc::clone(&events);
    p.set_sink(Arc::new(move |ev| {
        sink_events.lock().unwrap().push(ev);
    }));

    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let missing = p
        .storyboard_sketch_read("_assets/roughs/sk-000000000000.ksketch.json")
        .unwrap();
    assert!(matches!(missing, SketchReadOutcome::Missing { .. }));

    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    {
        let evs = events.lock().unwrap();
        assert!(evs.iter().any(|e| matches!(e, CoreEvent::Assets(_))));
        assert!(
            evs.iter()
                .any(|e| matches!(e, CoreEvent::SketchSaved(s) if s.path == created.rel_path))
        );
    }
    events.lock().unwrap().clear();

    let doc = p.doc_read(&ch_id).unwrap();
    let shared_body = format!(
        "## Page — 1\n![rough](../{})\n\n## Page — 2\n![rough](../{})\n",
        created.rel_path, created.rel_path
    );
    p.doc_write(&ch_id, &shared_body, &doc.hash).unwrap();

    let loaded = p.storyboard_sketch_read(&created.rel_path).unwrap();
    match loaded {
        SketchReadOutcome::Loaded { ref_count, .. } => {
            assert_eq!(
                ref_count, 2,
                "two pages in same chapter must report ref_count == 2"
            );
        }
        other => panic!("expected Loaded, got {other:?}"),
    }

    let cloned = p
        .storyboard_sketch_create(
            SketchKind::Page,
            SketchAspect::MangaB5,
            None,
            None,
            Some(created.rel_path.clone()),
        )
        .unwrap();
    assert_ne!(cloned.rel_path, created.rel_path);
    assert_ne!(cloned.sketch.id, created.sketch.id);
    assert!(cloned.rel_path.contains(&cloned.sketch.id));

    let mut sk = created.sketch.clone();
    sk.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000001",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    events.lock().unwrap().clear();
    let saved = p
        .storyboard_sketch_save(&created.rel_path, sk.clone(), &created.rev_hash)
        .unwrap();
    {
        let evs = events.lock().unwrap();
        assert!(
            evs.iter()
                .any(|e| matches!(e, CoreEvent::SketchSaved(s) if s.rev_hash == saved.rev_hash)),
            "save must emit SKETCH_SAVED"
        );
        assert!(
            !evs.iter().any(|e| matches!(e, CoreEvent::Assets(_))),
            "save must NOT emit spurious ASSETS_CHANGED"
        );
    }

    let conflict_err = p.storyboard_sketch_save(&created.rel_path, sk.clone(), &created.rev_hash);
    assert!(matches!(conflict_err, Err(Error::Conflict(_))));

    let mut unsaved_local = sk.clone();
    unsaved_local.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000077",
        SketchLayerId::Ink,
        SketchColor::Red,
        300,
        300,
    ));
    let rec_path = p
        .storyboard_sketch_keep_recovery(&created.rel_path, unsaved_local.clone())
        .unwrap();
    assert!(rec_path.starts_with(".kalem/recovery/live-sk-"));
    assert!(root.join(&rec_path).exists());

    let mut disk_edit = sk.clone();
    disk_edit.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000088",
        SketchLayerId::Rough,
        SketchColor::Blue,
        400,
        400,
    ));
    let saved2 = p
        .storyboard_sketch_save(&created.rel_path, disk_edit.clone(), &saved.rev_hash)
        .unwrap();

    let resolved_theirs = p
        .storyboard_sketch_resolve_live(
            &created.rel_path,
            unsaved_local.clone(),
            &saved2.rev_hash,
            CombineMode::KeepTheirs,
        )
        .unwrap();
    assert!(!resolved_theirs.recovery_copies.is_empty());
    assert!(
        resolved_theirs
            .sketch
            .strokes
            .iter()
            .any(|s| s.id == "s-0194f1a2b300000000000088")
    );

    let resolved_combine = p
        .storyboard_sketch_resolve_live(
            &created.rel_path,
            unsaved_local.clone(),
            &saved2.rev_hash,
            CombineMode::Combine,
        )
        .unwrap();
    assert!(
        resolved_combine
            .sketch
            .strokes
            .iter()
            .any(|s| s.id == "s-0194f1a2b300000000000077")
    );
    assert!(
        resolved_combine
            .sketch
            .strokes
            .iter()
            .any(|s| s.id == "s-0194f1a2b300000000000088")
    );

    let spread = p
        .storyboard_sketch_create(
            SketchKind::Spread,
            SketchAspect::MangaB5,
            None,
            Some(SpreadSeed {
                leading: Some(created.rel_path.clone()),
                trailing: Some(cloned.rel_path.clone()),
                is_rtl: true,
            }),
            None,
        )
        .unwrap();
    assert_eq!(spread.sketch.vb, [2000, 1414]);
    assert!(spread.sketch.strokes.iter().all(|s| s.pts[0][0] >= 1000));
}

#[test]
fn sketch_history_restore_sole_ref_shared_ref_and_project_wide() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("sketch-history");
    let repos = tmp.path().join("repos");
    let mut p =
        Project::create_options(&root, "Hist", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    with_history(&mut p, &repos);
    let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_events = Arc::clone(&events);
    p.set_sink(Arc::new(move |ev| {
        sink_events.lock().unwrap().push(ev);
    }));

    let tree = p.binder_tree().unwrap();
    let ch1 = tree.manuscript.children[0].id.clone();

    let jpg = make_jpeg(100, 140, [100, 120, 140]);
    let u = p
        .storyboard_attach_rough(
            &ch1,
            RoughAttachInput::Bytes {
                name: "bg.jpg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&jpg),
            },
        )
        .unwrap();
    let u_leaf = u
        .asset
        .path
        .strip_prefix("_assets/roughs/")
        .unwrap()
        .to_string();

    let created = p
        .storyboard_sketch_create(
            SketchKind::Page,
            SketchAspect::MangaB5,
            Some(u_leaf.clone()),
            None,
            None,
        )
        .unwrap();
    let mut sk_v1 = created.sketch.clone();
    sk_v1.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000001",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    let saved_v1 = p
        .storyboard_sketch_save(&created.rel_path, sk_v1.clone(), &created.rev_hash)
        .unwrap();
    let d1 = p.doc_read(&ch1).unwrap();
    p.doc_write(
        &ch1,
        &format!(
            "## Page\n![rough](../{})\n![rough underlay](../_assets/roughs/{})\n",
            created.rel_path, u_leaf
        ),
        &d1.hash,
    )
    .unwrap();
    let v1 = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();

    let mut sk_v2 = sk_v1.clone();
    sk_v2.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000002",
        SketchLayerId::Ink,
        SketchColor::Red,
        200,
        200,
    ));
    let saved_v2 = p
        .storyboard_sketch_save(&created.rel_path, sk_v2.clone(), &saved_v1.rev_hash)
        .unwrap();
    std::fs::remove_file(root.join(&u.asset.path)).unwrap();
    let _v2 = p
        .history_checkpoint(CheckpointReason::Manual)
        .unwrap()
        .unwrap();

    events.lock().unwrap().clear();
    let restored = p.history_restore(Some(&ch1), &v1.id).unwrap();
    assert!(restored.version.is_some());
    assert!(
        root.join(&u.asset.path).exists(),
        "missing underlay jpg must be restored"
    );
    let after_sole = p.storyboard_sketch_read(&created.rel_path).unwrap();
    match after_sole {
        SketchReadOutcome::Loaded { sketch, .. } => {
            assert_eq!(
                sketch.strokes.len(),
                1,
                "sole-ref sketch must restore v1 in-place"
            );
        }
        other => panic!("expected Loaded, got {other:?}"),
    }
    {
        let evs = events.lock().unwrap();
        assert!(evs.iter().any(|e| matches!(e, CoreEvent::Assets(_))));
        assert!(
            evs.iter()
                .any(|e| matches!(e, CoreEvent::SketchSaved(s) if s.path == created.rel_path))
        );
    }

    let after_sole_rev = match p.storyboard_sketch_read(&created.rel_path).unwrap() {
        SketchReadOutcome::Loaded { rev_hash, .. } => rev_hash,
        _ => unreachable!(),
    };
    let _saved_v3 = p
        .storyboard_sketch_save(&created.rel_path, sk_v2.clone(), &after_sole_rev)
        .unwrap();
    let ch2_created = p
        .node_create(
            &tree.manuscript.id,
            crate::core::model::NodeKind::Doc,
            "Chapter 2",
            None,
            None,
        )
        .unwrap();
    let ch2 = ch2_created.id;
    let d2 = p.doc_read(&ch2).unwrap();
    p.doc_write(
        &ch2,
        &format!("## Page\n![rough](../{})\n", created.rel_path),
        &d2.hash,
    )
    .unwrap();

    let shared_restore = p.history_restore(Some(&ch1), &v1.id).unwrap();
    assert_eq!(shared_restore.changed.len(), 1);
    let ch1_now = p.doc_read(&ch1).unwrap();
    assert_eq!(
        shared_restore.changed[0].hash, ch1_now.hash,
        "DocChange hash must match rewritten final_body hash"
    );
    assert!(
        !ch1_now.body.contains(&created.rel_path),
        "shared-ref restore must rewrite link to cloned sketch"
    );
    let orig_after_shared = p.storyboard_sketch_read(&created.rel_path).unwrap();
    match orig_after_shared {
        SketchReadOutcome::Loaded { sketch, .. } => {
            assert_eq!(
                sketch.strokes.len(),
                2,
                "other live chapter's sketch must remain untouched"
            );
        }
        _ => unreachable!(),
    }

    events.lock().unwrap().clear();
    let _proj_restore = p.history_restore(None, &v1.id).unwrap();
    let orig_after_proj = p.storyboard_sketch_read(&created.rel_path).unwrap();
    match orig_after_proj {
        SketchReadOutcome::Loaded { sketch, .. } => {
            assert_eq!(
                sketch.strokes.len(),
                1,
                "project-wide restore must restore v1 sketch"
            );
        }
        _ => unreachable!(),
    }
    assert_ne!(saved_v2.rev_hash, saved_v1.rev_hash);
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, CoreEvent::SketchSaved(_)))
    );
}

#[test]
fn sketch_prune_protection_and_roughs_list() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("sketch-prune");
    let mut p =
        Project::create_options(&root, "Prune", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let attach_jpg = |p: &Project, name: &str, rgb: [u8; 3]| -> String {
        let jpg = make_jpeg(80, 100, rgb);
        p.storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: name.into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&jpg),
            },
        )
        .unwrap()
        .asset
        .path
    };

    let u_linked = attach_jpg(&p, "u-linked.jpg", [10, 20, 30]);
    let u_exclude = attach_jpg(&p, "u-exclude.jpg", [40, 50, 60]);
    let u_conflict = attach_jpg(&p, "u-conflict.jpg", [70, 80, 90]);
    let u_recovery = attach_jpg(&p, "u-recovery.jpg", [100, 110, 120]);
    let u_md_only = attach_jpg(&p, "u-md.jpg", [130, 140, 150]);
    let u_orphan = attach_jpg(&p, "u-orphan.jpg", [160, 170, 180]);

    let sk_linked = p
        .storyboard_sketch_create(
            SketchKind::Page,
            SketchAspect::MangaB5,
            Some(u_linked.strip_prefix("_assets/roughs/").unwrap().into()),
            None,
            None,
        )
        .unwrap();
    let sk_exclude = p
        .storyboard_sketch_create(
            SketchKind::Page,
            SketchAspect::MangaB5,
            Some(u_exclude.strip_prefix("_assets/roughs/").unwrap().into()),
            None,
            None,
        )
        .unwrap();
    let sk_conflict_md = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let sk_orphan = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();

    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        &format!(
            "## Page\n![rough](../{})\n![rough underlay](../{})\n",
            sk_linked.rel_path, u_md_only
        ),
        &doc.hash,
    )
    .unwrap();

    std::fs::create_dir_all(root.join(".kalem/conflicts")).unwrap();
    std::fs::create_dir_all(root.join(".kalem/recovery")).unwrap();
    std::fs::write(
        root.join(".kalem/conflicts/ch.theirs.md"),
        format!("![rough](../{})\n", sk_conflict_md.rel_path),
    )
    .unwrap();
    let mut conflict_sk = SketchDoc::empty(
        "sk-aaaaaaaaaaaa".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    conflict_sk.underlay = Some(u_conflict.strip_prefix("_assets/roughs/").unwrap().into());
    std::fs::write(
        root.join(".kalem/conflicts/sk-aaaaaaaaaaaa.ksketch.kalem-sync.1.theirs-2.json"),
        serialize_sketch(&conflict_sk).unwrap(),
    )
    .unwrap();
    let mut recovery_sk = SketchDoc::empty(
        "sk-bbbbbbbbbbbb".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    recovery_sk.underlay = Some(u_recovery.strip_prefix("_assets/roughs/").unwrap().into());
    std::fs::write(
        root.join(".kalem/recovery/live-sk-bbbbbbbbbbbb-100.ksketch.json"),
        serialize_sketch(&recovery_sk).unwrap(),
    )
    .unwrap();

    p.shared().storyboard_clear_tokens();
    for rel in [
        &u_linked,
        &u_exclude,
        &u_conflict,
        &u_recovery,
        &u_md_only,
        &u_orphan,
        &sk_linked.rel_path,
        &sk_exclude.rel_path,
        &sk_conflict_md.rel_path,
        &sk_orphan.rel_path,
    ] {
        backdate(&root.join(rel), 48 * 3600);
    }

    let list = p.storyboard_roughs_list().unwrap();
    let sk_entry = list.iter().find(|a| a.path == sk_linked.rel_path).unwrap();
    assert_eq!(sk_entry.format, "ksketch");
    assert_eq!((sk_entry.width, sk_entry.height), (1000, 1414));
    assert_eq!(sk_entry.refs, 1);
    let u_linked_entry = list.iter().find(|a| a.path == u_linked).unwrap();
    assert!(
        u_linked_entry.refs >= 1,
        "transitive underlay must have ref count >= 1"
    );

    let exclude = vec![sk_exclude.rel_path.clone()];
    let unused = p.storyboard_unused_roughs(&exclude, 24 * 3600).unwrap();
    let unused_paths: Vec<&str> = unused.iter().map(|u| u.path.as_str()).collect();
    assert!(!unused_paths.contains(&sk_linked.rel_path.as_str()));
    assert!(!unused_paths.contains(&sk_exclude.rel_path.as_str()));
    assert!(!unused_paths.contains(&sk_conflict_md.rel_path.as_str()));
    assert!(!unused_paths.contains(&u_linked.as_str()));
    assert!(!unused_paths.contains(&u_exclude.as_str()));
    assert!(!unused_paths.contains(&u_conflict.as_str()));
    assert!(!unused_paths.contains(&u_recovery.as_str()));
    assert!(!unused_paths.contains(&u_md_only.as_str()));
    assert!(unused_paths.contains(&sk_orphan.rel_path.as_str()));
    assert!(unused_paths.contains(&u_orphan.as_str()));

    let pruned = p
        .storyboard_prune_unused_roughs(
            &[
                sk_linked.rel_path.clone(),
                sk_orphan.rel_path.clone(),
                u_orphan.clone(),
            ],
            &exclude,
            24 * 3600,
        )
        .unwrap();
    assert!(pruned.skipped.contains(&sk_linked.rel_path));
    assert_eq!(pruned.kept.len(), 2);
    assert!(root.join(&sk_linked.rel_path).exists());
    assert!(!root.join(&sk_orphan.rel_path).exists());
}

#[test]
fn sketch_conflicts_combine_diff_skip_and_validation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("sketch-conflicts");
    let mut p =
        Project::create_options(&root, "Conf", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let events: Arc<Mutex<Vec<CoreEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_events = Arc::clone(&events);
    p.set_sink(Arc::new(move |ev| {
        sink_events.lock().unwrap().push(ev);
    }));

    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let mut mine = created.sketch.clone();
    mine.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000001",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    let saved = p
        .storyboard_sketch_save(&created.rel_path, mine.clone(), &created.rev_hash)
        .unwrap();

    let mut theirs = created.sketch.clone();
    theirs.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000002",
        SketchLayerId::Rough,
        SketchColor::Blue,
        200,
        200,
    ));

    let plant_conflict = |root: &Path, copy_name: &str, bytes: &[u8]| {
        std::fs::create_dir_all(root.join(".kalem/conflicts")).unwrap();
        let sidecar = serde_json::json!({
            "path": created.rel_path,
            "source": "kalem-sync",
            "found_at": "2026-12-10T00:00:00Z",
            "owner": "other",
            "cause": "clash"
        });
        std::fs::write(
            root.join(format!(".kalem/conflicts/{copy_name}.json")),
            serde_json::to_vec_pretty(&sidecar).unwrap(),
        )
        .unwrap();
        std::fs::write(root.join(format!(".kalem/conflicts/{copy_name}")), bytes).unwrap();
    };

    let cid1 = format!("{}.ksketch.kalem-sync.100.theirs.json", created.sketch.id);
    plant_conflict(&root, &cid1, &serialize_sketch(&theirs).unwrap());

    let list = p.shared().conflicts_scoped(None).unwrap();
    assert_eq!(list.conflicts.len(), 1);
    assert_eq!(list.conflicts[0].kind, ConflictFileKind::Sketch);

    let cmp = p
        .shared()
        .conflict_compare(&list.instance, &cid1, DiffGranularity::Word)
        .unwrap();
    assert!(
        cmp.detail.diff.ops.is_empty(),
        "Sketch conflict must skip Myers diff"
    );
    assert!(cmp.detail.mine.is_none());
    assert!(cmp.saved_refusal.is_none());

    let bad_outcome = p.shared().conflict_choose(
        &list.instance,
        &cid1,
        &cmp.revision,
        &Resolution::Merged {
            text: "{not valid json".into(),
        },
    );
    assert!(matches!(
        bad_outcome,
        crate::core::model::ConflictOutcome::Refused {
            reason: crate::core::model::ConflictRefusal::Invalid,
            ..
        }
    ));

    let mut unsaved = mine.clone();
    unsaved.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000003",
        SketchLayerId::Ink,
        SketchColor::Red,
        300,
        300,
    ));
    events.lock().unwrap().clear();
    let combined = p
        .storyboard_sketch_combine(
            &created.rel_path,
            &cid1,
            Some(&cmp.revision),
            CombineMode::Combine,
            Some(unsaved.clone()),
        )
        .unwrap();
    assert_eq!(combined.sketch.strokes.len(), 3);
    {
        let evs = events.lock().unwrap();
        assert!(evs.iter().any(|e| matches!(e, CoreEvent::Assets(_))));
        assert!(evs.iter().any(|e| matches!(e, CoreEvent::SketchSaved(_))));
        assert!(
            evs.iter()
                .any(|e| matches!(e, CoreEvent::Conflicts(c) if c.is_empty()))
        );
    }

    let cid2 = format!("{}.ksketch.kalem-sync.200.theirs.json", created.sketch.id);
    plant_conflict(&root, &cid2, &serialize_sketch(&theirs).unwrap());
    let mut unsaved_keep_mine = combined.sketch.clone();
    unsaved_keep_mine.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000004",
        SketchLayerId::Ink,
        SketchColor::Gray,
        400,
        400,
    ));
    let kept_mine = p
        .storyboard_sketch_combine(
            &created.rel_path,
            &cid2,
            None,
            CombineMode::KeepMine,
            Some(unsaved_keep_mine),
        )
        .unwrap();
    assert!(
        kept_mine
            .sketch
            .strokes
            .iter()
            .any(|s| s.id == "s-0194f1a2b300000000000004")
    );

    let cid3 = format!("{}.ksketch.kalem-sync.300.theirs.json", created.sketch.id);
    plant_conflict(&root, &cid3, &serialize_sketch(&theirs).unwrap());
    let mut unsaved_before_theirs = kept_mine.sketch.clone();
    unsaved_before_theirs.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000005",
        SketchLayerId::Ink,
        SketchColor::Red,
        450,
        450,
    ));
    let kept_theirs = p
        .storyboard_sketch_combine(
            &created.rel_path,
            &cid3,
            None,
            CombineMode::KeepTheirs,
            Some(unsaved_before_theirs),
        )
        .unwrap();
    assert_eq!(kept_theirs.sketch.strokes.len(), 1);
    assert!(
        !kept_theirs.recovery_copies.is_empty(),
        "KeepTheirs with unsaved local_sketch must write recovery copy"
    );
    assert_ne!(saved.rev_hash, kept_theirs.rev_hash);
}

#[test]
fn drawing_export_chapter_validation_and_symlink_refusal() {
    use crate::core::model::{
        DrawingExportBackground, DrawingExportFolderMode, DrawingExportFormat,
        DrawingExportOptions, DrawingExportSize,
    };

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("export-proj");
    let external = tmp.path().join("export-dest");
    std::fs::create_dir_all(&external).unwrap();

    let mut p =
        Project::create_options(&root, "Exp", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let sk = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let jpg = make_jpeg(200, 280, [50, 60, 70]);
    let attached = p
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p02.jpg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&jpg),
            },
        )
        .unwrap();
    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        &format!(
            "## Page — 1\n![rough](../{})\n\n## Page — 2\n![rough]({})\n",
            sk.rel_path, attached.rel_path
        ),
        &doc.hash,
    )
    .unwrap();

    let mut png_opts = DrawingExportOptions {
        format: DrawingExportFormat::Png,
        blue_pencil: true,
        include_guides: false,
        include_underlay: false,
        include_empty_pages: false,
        background: DrawingExportBackground::Transparent,
        size: DrawingExportSize::Screen1600,
        folder_mode: DrawingExportFolderMode::FreshCopy,
    };

    assert!(
        p.storyboard_export_drawing_to_parent(&ch_id, &root, &png_opts, Some("en"))
            .is_err()
    );
    let inside = root.join("exports");
    std::fs::create_dir_all(&inside).unwrap();
    assert!(
        p.storyboard_export_drawing_to_parent(&ch_id, &inside, &png_opts, Some("en"))
            .is_err()
    );
    assert!(
        p.storyboard_export_drawing_to_parent(&ch_id, Path::new("/"), &png_opts, Some("en"))
            .is_err()
    );

    let res1 = p
        .storyboard_export_drawing_to_parent(&ch_id, &external, &png_opts, Some("en"))
        .unwrap();
    assert_eq!(res1.written, 2);
    assert_eq!(res1.skipped, 0);
    let dir1 = Path::new(&res1.output_path);
    assert!(dir1.join("p01-rough.png").exists());
    assert!(dir1.join("p02-rough.png").exists());
    let png_fmt = ImageReader::new(std::io::Cursor::new(
        std::fs::read(dir1.join("p01-rough.png")).unwrap(),
    ))
    .with_guessed_format()
    .unwrap()
    .format();
    assert_eq!(png_fmt, Some(ImageFormat::Png));
    let png2_fmt = ImageReader::new(std::io::Cursor::new(
        std::fs::read(dir1.join("p02-rough.png")).unwrap(),
    ))
    .with_guessed_format()
    .unwrap()
    .format();
    assert_eq!(png2_fmt, Some(ImageFormat::Png));

    png_opts.folder_mode = DrawingExportFolderMode::FreshCopy;
    let res2 = p
        .storyboard_export_drawing_to_parent(&ch_id, &external, &png_opts, Some("en"))
        .unwrap();
    assert_ne!(
        res1.output_path, res2.output_path,
        "fresh_copy export must never overwrite first subfolder"
    );

    #[cfg(unix)]
    {
        let planted_dir = tmp.path().join("planted");
        std::fs::create_dir_all(&planted_dir).unwrap();
        let decoy = tmp.path().join("decoy.txt");
        std::fs::write(&decoy, b"keep").unwrap();
        let sym = planted_dir.join("p01.png");
        std::os::unix::fs::symlink(&decoy, &sym).unwrap();
        let err = crate::core::project::storyboard::sketch::write_export_file_new(
            &crate::core::fs::StdFs,
            &sym,
            b"png",
        );
        assert!(err.is_err(), "pre-planted symlink must be refused");
        assert_eq!(std::fs::read(&decoy).unwrap(), b"keep");
    }
}

#[test]
fn disk_write_new_refuses_existing_and_clone_rewrites_id() {
    let tmp = tempfile::tempdir().unwrap();
    let fs = Arc::new(crate::core::fs::StdFs);
    let mut disk = crate::core::project::Disk::new(fs, tmp.path());
    disk.mkdir("_assets/roughs").unwrap();
    let rel = "_assets/roughs/sk-0123456789ab.ksketch.json";
    let doc = SketchDoc::empty(
        "sk-0123456789ab".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    let raw = serialize_sketch(&doc).unwrap();
    disk.write_new(rel, &raw).unwrap();
    assert!(matches!(
        disk.write_new(rel, b"overwrite"),
        Err(Error::AlreadyExists(_))
    ));
    assert_eq!(disk.read(rel).unwrap(), raw);

    let cloned = clone_sketch_with_fresh_id(&raw, "sk-fedcba987654").unwrap();
    let parsed = parse_sketch(&cloned, Some("sk-fedcba987654")).unwrap();
    assert_eq!(parsed.id, "sk-fedcba987654");
    assert_eq!(
        crate::core::project::conflicts::bytes_id(rel, &raw).as_deref(),
        Some("sk-0123456789ab")
    );
    assert_eq!(
        crate::core::project::conflicts::bytes_id("sk-0123456789ab.ksketch-DESKTOP.json", &raw)
            .as_deref(),
        Some("sk-0123456789ab")
    );
}

#[cfg(feature = "sync")]
#[test]
fn sync_put_copy_creates_sketch_conflict_for_combine() {
    use crate::core::model::{ConflictCause, ConflictOwner, ConflictSource};
    use crate::core::project::Disk;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("sync-sketch");
    let p = Project::create_options(&root, "SyncPad", Some(ProjectTemplate::Comic), Some("en"))
        .unwrap();
    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();
    let mut theirs = created.sketch.clone();
    theirs.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000055",
        SketchLayerId::Ink,
        SketchColor::Blue,
        150,
        150,
    ));
    let mut disk = Disk::new(Arc::new(crate::core::fs::StdFs), &root);
    let (copy_path, fresh) = crate::core::project::conflicts::put_copy_for_tests(
        &mut disk,
        &created.rel_path,
        &serialize_sketch(&theirs).unwrap(),
        1_700_000_000,
        ConflictOwner::Other,
        ConflictCause::Clash,
    )
    .unwrap();
    assert!(fresh);
    assert!(copy_path.starts_with(".kalem/conflicts/"));

    let list = p.conflicts_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].kind, ConflictFileKind::Sketch);
    assert_eq!(list[0].source, ConflictSource::KalemSync);

    let combined = p
        .storyboard_sketch_combine(
            &created.rel_path,
            &list[0].id,
            None,
            CombineMode::Combine,
            None,
        )
        .unwrap();
    assert_eq!(combined.sketch.strokes.len(), 1);
    assert!(p.conflicts_list().unwrap().is_empty());
}

#[test]
fn resolve_live_keep_mine_backs_up_disk_sketch_when_history_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("live-keep-mine-no-history");
    let p =
        Project::create_options(&root, "Pad", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();

    let mut remote = created.sketch.clone();
    remote.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000101",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    let remote_saved = p
        .storyboard_sketch_save(&created.rel_path, remote.clone(), &created.rev_hash)
        .unwrap();

    let mut local = created.sketch.clone();
    local.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000102",
        SketchLayerId::Rough,
        SketchColor::Blue,
        200,
        200,
    ));
    let resolved = p
        .storyboard_sketch_resolve_live(
            &created.rel_path,
            local,
            &remote_saved.rev_hash,
            CombineMode::KeepMine,
        )
        .unwrap();
    assert_eq!(resolved.sketch.strokes.len(), 1);
    assert_eq!(resolved.sketch.strokes[0].id, "s-0194f1a2b300000000000102");

    let recovery_dir = root.join(".kalem/recovery");
    let entries: Vec<String> = std::fs::read_dir(&recovery_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(
        entries
            .iter()
            .any(|n| n.starts_with(&format!("previous-{}-", created.sketch.id))),
        "KeepMine on live conflict must back up replaced disk sketch in .kalem/recovery: {entries:?}"
    );
    let backed = entries
        .iter()
        .find(|n| n.starts_with(&format!("previous-{}-", created.sketch.id)))
        .unwrap();
    let raw = std::fs::read(recovery_dir.join(backed)).unwrap();
    let parsed = parse_sketch(&raw, Some(&created.sketch.id)).unwrap();
    assert_eq!(parsed.strokes[0].id, "s-0194f1a2b300000000000101");
}

#[test]
fn combine_with_local_sketch_preserves_disk_only_strokes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("combine-3way");
    let p =
        Project::create_options(&root, "Pad", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();

    let mut disk_doc = created.sketch.clone();
    disk_doc.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000201",
        SketchLayerId::Ink,
        SketchColor::Black,
        110,
        110,
    ));
    let _ = p
        .storyboard_sketch_save(&created.rel_path, disk_doc, &created.rev_hash)
        .unwrap();

    let mut theirs_doc = created.sketch.clone();
    theirs_doc.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000202",
        SketchLayerId::Ink,
        SketchColor::Red,
        220,
        220,
    ));
    let copy_id = format!(
        "{}.ksketch.kalem-sync.1700000001.theirs.json",
        created.sketch.id
    );
    std::fs::create_dir_all(root.join(".kalem/conflicts")).unwrap();
    std::fs::write(
        root.join(".kalem/conflicts").join(&copy_id),
        serialize_sketch(&theirs_doc).unwrap(),
    )
    .unwrap();
    std::fs::write(
        root.join(".kalem/conflicts")
            .join(format!("{copy_id}.json")),
        serde_json::json!({
            "path": created.rel_path,
            "source": "kalem-sync",
            "found_at": "2026-12-10T00:00:00Z",
            "owner": "other",
            "cause": "clash"
        })
        .to_string(),
    )
    .unwrap();

    let mut local_doc = created.sketch.clone();
    local_doc.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000203",
        SketchLayerId::Rough,
        SketchColor::Blue,
        330,
        330,
    ));

    let combined = p
        .storyboard_sketch_combine(
            &created.rel_path,
            &copy_id,
            None,
            CombineMode::Combine,
            Some(local_doc),
        )
        .unwrap();
    let ids: std::collections::BTreeSet<&str> = combined
        .sketch
        .strokes
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(ids.contains("s-0194f1a2b300000000000201"));
    assert!(ids.contains("s-0194f1a2b300000000000202"));
    assert!(ids.contains("s-0194f1a2b300000000000203"));
}

#[test]
fn merge_payload_collision_is_idempotent_and_delete_wins() {
    let mut a = SketchDoc::empty(
        "sk-0123456789ab".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    let mut b = SketchDoc::empty(
        "sk-0123456789ab".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    let shared_id = "s-0194f1a2b300000000000301";
    a.strokes.push(sample_stroke(
        shared_id,
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    b.strokes.push(sample_stroke(
        shared_id,
        SketchLayerId::Rough,
        SketchColor::Red,
        400,
        400,
    ));

    let ab = merge_sketches(&a, &b).unwrap();
    let ba = merge_sketches(&b, &a).unwrap();
    assert_eq!(ab, ba);
    assert_eq!(ab.strokes.len(), 2);

    let abb = merge_sketches(&ab, &b).unwrap();
    let aba = merge_sketches(&ab, &a).unwrap();
    assert_eq!(abb, ab, "merge(merge(A,B), B) must be idempotent");
    assert_eq!(aba, ab, "merge(merge(A,B), A) must be idempotent");

    let derived_id = ab
        .strokes
        .iter()
        .find(|s| s.id != shared_id)
        .unwrap()
        .id
        .clone();
    let mut erased = ab.clone();
    erased.strokes.retain(|s| s.id != derived_id);
    erased.tombstones.push(derived_id.clone());

    let after_remerge = merge_sketches(&erased, &b).unwrap();
    assert_eq!(after_remerge.strokes.len(), 1);
    assert!(after_remerge.strokes.iter().all(|s| s.id != derived_id));
    assert!(after_remerge.tombstones.contains(&derived_id));
}

#[test]
fn same_second_recovery_collision_listed_by_read() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("same-sec-recovery");
    let p =
        Project::create_options(&root, "Pad", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();

    let mut v1 = created.sketch.clone();
    v1.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000401",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    let mut v2 = created.sketch.clone();
    v2.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000402",
        SketchLayerId::Ink,
        SketchColor::Blue,
        250,
        250,
    ));

    let p1 = p
        .storyboard_sketch_keep_recovery(&created.rel_path, v1)
        .unwrap();
    let p2 = p
        .storyboard_sketch_keep_recovery(&created.rel_path, v2)
        .unwrap();
    assert_ne!(p1, p2);

    match p.storyboard_sketch_read(&created.rel_path).unwrap() {
        SketchReadOutcome::Loaded {
            recovery_copies, ..
        } => {
            let paths: Vec<&str> = recovery_copies.iter().map(|c| c.path.as_str()).collect();
            assert!(
                paths.contains(&p1.as_str()) && paths.contains(&p2.as_str()),
                "both recovery copies including -2.json suffix must be listed: {paths:?}"
            );
        }
        other => panic!("expected Loaded, got {other:?}"),
    }
}

#[test]
fn tombstone_eviction_orders_by_timestamp_across_frames_and_strokes() {
    let mut tombstones = Vec::with_capacity(MAX_TOMBSTONES + 2);
    tombstones.push("s-000000000001000000000001".to_string());
    tombstones.push("f-000000000002000000000001".to_string());
    for i in 0..MAX_TOMBSTONES {
        tombstones.push(format!("s-{:012x}000000000001", 1000 + i));
    }
    let newest_frame = "f-0000ffffffff000000000001".to_string();
    tombstones.push(newest_frame.clone());

    crate::core::storyboard::sketch::normalize_tombstones(&mut tombstones).unwrap();
    assert_eq!(tombstones.len(), MAX_TOMBSTONES);
    assert!(
        tombstones.contains(&newest_frame),
        "newest frame tombstone must survive eviction ahead of older stroke tombstones"
    );
    assert!(!tombstones.contains(&"s-000000000001000000000001".to_string()));
    assert!(!tombstones.contains(&"f-000000000002000000000001".to_string()));
}

#[test]
fn combine_recovery_merges_and_clears_recovery_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("combine-recovery");
    let p =
        Project::create_options(&root, "Pad", Some(ProjectTemplate::Comic), Some("en")).unwrap();
    let created = p
        .storyboard_sketch_create(SketchKind::Page, SketchAspect::MangaB5, None, None, None)
        .unwrap();

    let mut on_disk = created.sketch.clone();
    on_disk.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000501",
        SketchLayerId::Ink,
        SketchColor::Black,
        100,
        100,
    ));
    let _ = p
        .storyboard_sketch_save(&created.rel_path, on_disk, &created.rev_hash)
        .unwrap();

    let mut recovered = created.sketch.clone();
    recovered.strokes.push(sample_stroke(
        "s-0194f1a2b300000000000502",
        SketchLayerId::Rough,
        SketchColor::Blue,
        240,
        240,
    ));
    let rec_path = p
        .storyboard_sketch_keep_recovery(&created.rel_path, recovered)
        .unwrap();
    let rec_name = rec_path.rsplit('/').next().unwrap().to_string();

    let res = p
        .storyboard_sketch_combine_recovery(&created.rel_path, &rec_name, None)
        .unwrap();
    assert_eq!(res.sketch.strokes.len(), 2);
    assert!(res.recovery_copies.is_empty());
    assert!(!root.join(&rec_path).exists());

    let bad = p.storyboard_sketch_combine_recovery(&created.rel_path, "../escape.json", None);
    assert!(matches!(bad, Err(Error::Invalid(_))));
}

#[test]
fn diagonal_polygon_frame_roundtrip_merge_render_and_spread_seed() {
    let mut doc = SketchDoc::empty(
        "sk-112233445566".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    let poly_a = vec![[110, 110], [890, 110], [890, 520], [110, 380]];
    let poly_b = vec![[110, 405], [890, 545], [890, 1304], [110, 1304]];
    doc.frames.push(SketchFrame {
        id: "f-0194f1a2b300000000000701".into(),
        layer: SketchLayerId::Ink,
        x: 110,
        y: 110,
        w: 780,
        h: 410,
        poly: Some(poly_a.clone()),
    });
    doc.frames.push(SketchFrame {
        id: "f-0194f1a2b300000000000702".into(),
        layer: SketchLayerId::Ink,
        x: 110,
        y: 405,
        w: 780,
        h: 899,
        poly: Some(poly_b),
    });

    let bytes = serialize_sketch(&doc).unwrap();
    let parsed = parse_sketch(&bytes, Some("sk-112233445566")).unwrap();
    assert_eq!(parsed, doc);

    let svg = render_sketch_svg(&parsed, false);
    assert!(svg.contains("<polygon points=\"110,110 890,110 890,520 110,380\""));
    let png = render_sketch_png(&parsed, None, false).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let spread = seed_spread_sketch(
        "sk-223344556677".into(),
        SketchAspect::MangaB5,
        Some(&parsed),
        None,
        true,
    )
    .unwrap();
    assert_eq!(spread.frames.len(), 2);
    assert_eq!(
        spread.frames[0].poly.as_deref(),
        Some(&[[1110, 110], [1890, 110], [1890, 520], [1110, 380]][..])
    );

    let mut alt = doc.clone();
    alt.frames[0].h = 370;
    alt.frames[0].poly = Some(vec![[110, 110], [890, 110], [890, 480], [110, 360]]);
    let ab = merge_sketches(&doc, &alt).unwrap();
    let ba = merge_sketches(&alt, &doc).unwrap();
    assert_eq!(ab, ba);
    assert_eq!(ab.frames.len(), 3);

    let mut bad_deg = doc.clone();
    bad_deg.frames[0].poly = Some(vec![[110, 110], [500, 110], [890, 110]]);
    assert!(matches!(
        validate_sketch(&bad_deg, None),
        Err(Error::Invalid(_))
    ));

    let mut bad_oob = doc.clone();
    bad_oob.frames[0].poly = Some(vec![[-300, 110], [890, 110], [890, 520]]);
    assert!(matches!(
        validate_sketch(&bad_oob, None),
        Err(Error::Invalid(_))
    ));

    let mut bad_verts = doc.clone();
    bad_verts.frames[0].poly = Some((0..17).map(|i| [110 + i * 20, 110 + i * 10]).collect());
    assert!(matches!(
        validate_sketch(&bad_verts, None),
        Err(Error::Invalid(_))
    ));

    let mut bad_concave = doc.clone();
    bad_concave.frames[0].poly = Some(vec![
        [110, 110],
        [890, 110],
        [500, 300],
        [890, 520],
        [110, 520],
    ]);
    assert!(matches!(
        validate_sketch(&bad_concave, None),
        Err(Error::Invalid(_))
    ));

    let mut bad_bbox = doc.clone();
    bad_bbox.frames[0].h = 400;
    assert!(matches!(
        validate_sketch(&bad_bbox, None),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn drawing_export_chapter_smart_reexport_single_page_and_android_share_safety() {
    use crate::core::model::{
        DrawingExportBackground, DrawingExportFolderMode, DrawingExportFormat,
        DrawingExportOptions, DrawingExportSize,
    };
    use crate::core::project::storyboard::export::{
        MAX_SHARE_BYTES, chapter_export_folder_name, prepare_android_share_file,
        sanitize_chapter_title,
    };
    use std::path::PathBuf;

    assert_eq!(sanitize_chapter_title("Ch: 1 / Rain?*"), "Ch 1 Rain");
    assert_eq!(sanitize_chapter_title("CON"), "_CON");
    assert_eq!(sanitize_chapter_title("..."), "");
    assert_eq!(
        chapter_export_folder_name("Chapter 1", DrawingExportFormat::Psd, Some("en")),
        "Chapter 1 - PSDs"
    );
    assert_eq!(
        chapter_export_folder_name("Bab 1", DrawingExportFormat::Png, Some("id")),
        "Bab 1 - Draf"
    );
    assert_eq!(
        chapter_export_folder_name("", DrawingExportFormat::Png, Some("en")),
        "Chapter - Roughs"
    );

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("draw-exp-proj");
    let external = tmp.path().join("draw-exp-dest");
    std::fs::create_dir_all(&external).unwrap();

    let mut p = Project::create_options(&root, "DrawExp", Some(ProjectTemplate::Comic), Some("en"))
        .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let underlay_jpg = make_jpeg(100, 140, [40, 120, 40]);
    let attached_underlay = p
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "ref.jpg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&underlay_jpg),
            },
        )
        .unwrap();
    let underlay_leaf = attached_underlay
        .asset
        .path
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();

    let mut sk = p
        .storyboard_sketch_create(
            SketchKind::Page,
            SketchAspect::MangaB5,
            Some(underlay_leaf.clone()),
            None,
            None,
        )
        .unwrap();
    sk.sketch.underlay_visible = false;
    sk.sketch.strokes.push(SketchStroke {
        id: "s-0194f1a2b300000000000801".into(),
        layer: SketchLayerId::Rough,
        color: SketchColor::Black,
        size: SketchSize::Med,
        pts: vec![[200, 200, 200], [400, 200, 200]],
    });
    p.storyboard_sketch_save(&sk.rel_path, sk.sketch.clone(), &sk.rev_hash)
        .unwrap();

    let ext_jpg = make_jpeg(200, 280, [50, 60, 70]);
    let attached_ext = p
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "p02.jpg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&ext_jpg),
            },
        )
        .unwrap();

    let doc = p.doc_read(&ch_id).unwrap();
    let body = format!(
        "## Page — 1\n![rough](../{})\n\n## Page — 2\n![rough]({})\n\n## Page — 3\n\n## Blank\n",
        sk.rel_path, attached_ext.rel_path
    );
    p.doc_write(&ch_id, &body, &doc.hash).unwrap();

    let opts = DrawingExportOptions {
        format: DrawingExportFormat::Psd,
        blue_pencil: true,
        include_guides: true,
        include_underlay: true,
        include_empty_pages: true,
        background: DrawingExportBackground::WhitePaper,
        size: DrawingExportSize::Screen1600,
        folder_mode: DrawingExportFolderMode::AddMissing,
    };

    for bad_dir in [&root, &root.join("_assets"), Path::new("/")] {
        let err = p
            .storyboard_export_drawing_to_parent(&ch_id, bad_dir, &opts, Some("en"))
            .unwrap_err();
        assert!(
            !err.to_string().contains("linked folder"),
            "export error should not leak linked folder copy: {err}"
        );
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home_path = PathBuf::from(home);
        if home_path.is_dir() {
            let err = p
                .storyboard_export_drawing_to_parent(&ch_id, &home_path, &opts, Some("en"))
                .unwrap_err();
            assert!(!err.to_string().contains("linked folder"));
            let page_err = p
                .storyboard_export_drawing_page(&ch_id, 0, &opts, &home_path.join("p01.psd"))
                .unwrap_err();
            assert!(!page_err.to_string().contains("linked folder"));
        }
    }

    let r1 = p
        .storyboard_export_drawing_to_parent(&ch_id, &external, &opts, Some("en"))
        .unwrap();
    assert_eq!(r1.folder_name, "Chapter 1 - PSDs");
    assert_eq!(r1.written, 3);
    assert_eq!(r1.existing, 0);
    assert_eq!(r1.skipped, 0);
    let out_dir = PathBuf::from(&r1.output_path);
    assert!(out_dir.join("p01.psd").exists());
    assert!(out_dir.join("p02.psd").exists());
    assert!(out_dir.join("p03.psd").exists());
    assert!(!out_dir.join("p04.psd").exists());
    assert!(
        std::fs::read(out_dir.join("p01.psd"))
            .unwrap()
            .starts_with(b"8BPS")
    );

    std::fs::write(out_dir.join("p01.psd"), b"artist-inked-work").unwrap();
    let doc2 = p.doc_read(&ch_id).unwrap();
    p.doc_write(&ch_id, &format!("{body}\n## Page — 4\n"), &doc2.hash)
        .unwrap();

    let r2 = p
        .storyboard_export_drawing_to_parent(&ch_id, &external, &opts, Some("en"))
        .unwrap();
    assert_eq!(r2.output_path, r1.output_path);
    assert_eq!(r2.written, 1);
    assert_eq!(r2.existing, 3);
    assert_eq!(
        std::fs::read(out_dir.join("p01.psd")).unwrap(),
        b"artist-inked-work"
    );
    assert!(out_dir.join("p05.psd").exists());

    let r3 = p
        .storyboard_export_drawing_to_parent(&ch_id, &external, &opts, Some("en"))
        .unwrap();
    assert_eq!(r3.written, 0);
    assert_eq!(r3.existing, 4);
    assert!(r3.first_file.is_some());

    let mut fresh_opts = opts.clone();
    fresh_opts.folder_mode = DrawingExportFolderMode::FreshCopy;
    let r_fresh = p
        .storyboard_export_drawing_to_parent(&ch_id, &external, &fresh_opts, Some("en"))
        .unwrap();
    assert_eq!(r_fresh.folder_name, "Chapter 1 - PSDs (2)");
    assert_eq!(r_fresh.written, 4);

    let single = p
        .storyboard_export_drawing_page(&ch_id, 0, &opts, &external.join("custom-p1"))
        .unwrap();
    assert!(single.output_path.ends_with("custom-p1.psd"));
    assert_eq!(single.written, 1);

    let mut png_opts = opts.clone();
    png_opts.format = DrawingExportFormat::Png;
    png_opts.background = DrawingExportBackground::Transparent;
    png_opts.include_empty_pages = false;
    let single_png = p
        .storyboard_export_drawing_page(&ch_id, 0, &png_opts, &external.join("custom-p1"))
        .unwrap();
    assert!(single_png.output_path.ends_with("custom-p1.png"));

    let empty_doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(&ch_id, "## Page — Empty Only\n", &empty_doc.hash)
        .unwrap();
    let empty_dest = tmp.path().join("empty-dest");
    std::fs::create_dir_all(&empty_dest).unwrap();
    let err_empty = p
        .storyboard_export_drawing_to_parent(&ch_id, &empty_dest, &png_opts, Some("en"))
        .unwrap_err();
    assert!(err_empty.to_string().contains("nothing_to_export"));
    assert!(!empty_dest.join("Chapter 1 - Roughs").exists());

    let mut big_body = String::new();
    for i in 1..=102 {
        big_body.push_str(&format!("## Page — P{i}\n\n"));
    }
    let big_doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(&ch_id, &big_body, &big_doc.hash).unwrap();
    let pad_dest = tmp.path().join("pad-dest");
    std::fs::create_dir_all(&pad_dest).unwrap();
    let r_pad = p
        .storyboard_export_drawing_to_parent(&ch_id, &pad_dest, &opts, Some("en"))
        .unwrap();
    assert_eq!(r_pad.written, 102);
    assert!(PathBuf::from(&r_pad.output_path).join("p001.psd").exists());
    assert!(PathBuf::from(&r_pad.output_path).join("p102.psd").exists());

    let spread_sk = p
        .storyboard_sketch_create(
            SketchKind::Spread,
            SketchAspect::MangaB5,
            Some(underlay_leaf),
            None,
            None,
        )
        .unwrap();
    let sp_doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        &format!("## Spread — Big\n![rough](../{})\n", spread_sk.rel_path),
        &sp_doc.hash,
    )
    .unwrap();
    let mut print_opts = opts.clone();
    print_opts.size = DrawingExportSize::Print300;
    let (fname, sp_bytes, clamped) = p
        .storyboard_render_drawing_page_bytes(&ch_id, 0, &print_opts, true)
        .unwrap();
    assert_eq!(fname, "p01-02.psd");
    assert!(clamped);
    assert!(sp_bytes.starts_with(b"8BPS"));

    let cache_root = tmp.path().join("android-cache");
    assert!(prepare_android_share_file(&cache_root, "p01.psd", &[]).is_err());
    assert!(
        prepare_android_share_file(&cache_root, "p01.psd", &vec![0u8; MAX_SHARE_BYTES + 1])
            .unwrap_err()
            .to_string()
            .contains("share_file_too_large")
    );
    for i in 0..10 {
        let p_out =
            prepare_android_share_file(&cache_root, &format!("p{i:02}.psd"), b"8BPSdata").unwrap();
        assert!(p_out.exists());
    }
    let slots = std::fs::read_dir(cache_root.join("share")).unwrap().count();
    assert!(slots <= 8, "share cache must bound slot count, got {slots}");
}

#[test]
fn drawing_export_review_hardening_external_clamp_corrupt_skip_and_nfd_refresh() {
    use crate::core::model::{
        DrawingExportBackground, DrawingExportFolderMode, DrawingExportFormat,
        DrawingExportOptions, DrawingExportSize, RefreshDecision,
    };
    use crate::core::storyboard::roughs::ROUGHS_DIR;
    use base64::Engine as _;
    use std::path::PathBuf;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("hardening-proj");
    let dest = tmp.path().join("dest");
    std::fs::create_dir_all(&dest).unwrap();

    let mut p =
        Project::create_options(&root, "Hardening", Some(ProjectTemplate::Comic), Some("en"))
            .unwrap();
    let ch_id = p.binder_tree().unwrap().manuscript.children[0].id.clone();

    let mut jpg_buf = Vec::new();
    let img = image::RgbImage::from_pixel(32, 32, image::Rgb([255, 255, 255]));
    img.write_to(
        &mut std::io::Cursor::new(&mut jpg_buf),
        image::ImageFormat::Jpeg,
    )
    .unwrap();
    let attached = p
        .storyboard_attach_rough(
            &ch_id,
            crate::core::model::RoughAttachInput::Bytes {
                name: "ext-spread.jpg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&jpg_buf),
            },
        )
        .unwrap();

    let doc = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        &format!("## Spread — External\n![rough]({})\n", attached.rel_path),
        &doc.hash,
    )
    .unwrap();
    let print_opts = DrawingExportOptions {
        format: DrawingExportFormat::Psd,
        blue_pencil: true,
        include_guides: true,
        include_underlay: true,
        include_empty_pages: false,
        background: DrawingExportBackground::Transparent,
        size: DrawingExportSize::Print300,
        folder_mode: DrawingExportFolderMode::AddMissing,
    };
    let (fname, bytes, clamped) = p
        .storyboard_render_drawing_page_bytes(&ch_id, 0, &print_opts, true)
        .unwrap();
    assert_eq!(fname, "p01-02.psd");
    assert!(clamped);
    let psd_width = u32::from_be_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    assert_eq!(psd_width, 1600);

    let corrupt_rel = format!("{ROUGHS_DIR}/corrupt01.jpg");
    std::fs::write(root.join(&corrupt_rel), b"not-a-valid-jpeg").unwrap();
    let doc2 = p.doc_read(&ch_id).unwrap();
    p.doc_write(
        &ch_id,
        &format!(
            "## Page — Corrupt\n![rough](../{corrupt_rel})\n\n## Page — Valid\n![rough]({})\n",
            attached.rel_path
        ),
        &doc2.hash,
    )
    .unwrap();
    let mut screen_opts = print_opts.clone();
    screen_opts.size = DrawingExportSize::Screen1600;
    let res = p
        .storyboard_export_drawing_to_parent(&ch_id, &dest, &screen_opts, Some("en"))
        .unwrap();
    assert_eq!(res.written, 1);
    assert_eq!(res.skipped, 1);
    assert!(PathBuf::from(&res.output_path).join("p02.psd").exists());
    assert!(!PathBuf::from(&res.output_path).join("p01.psd").exists());

    let nfd_root = tmp.path().join("nfd-refresh");
    let nfd_sub = nfd_root.join("Cafe\u{0301} - PSDs");
    std::fs::create_dir_all(&nfd_sub).unwrap();
    let mut png_buf = Vec::new();
    let art = image::RgbImage::from_pixel(24, 32, image::Rgb([30, 40, 50]));
    art.write_to(
        &mut std::io::Cursor::new(&mut png_buf),
        image::ImageFormat::Png,
    )
    .unwrap();
    std::fs::write(nfd_sub.join("p01.png"), &png_buf).unwrap();

    let snap = p.storyboard_scan_snapshot(&ch_id).unwrap();
    let parsed = crate::core::storyboard::parse(&snap.body, &[]);
    let laid = crate::core::storyboard::layout(
        &parsed,
        snap.format,
        snap.first_page_side,
        snap.first_folio,
        None,
    );
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (plan, held) = crate::core::storyboard::scan::scan_linked_folder(
        "s-nfd".into(),
        1,
        &ch_id,
        &snap.doc_path,
        &nfd_root,
        &parsed,
        &laid,
        None,
        &snap.existing_roughs,
        &cancel,
        |_, _| {},
    )
    .unwrap();
    let matched_entry = plan
        .entries
        .iter()
        .find(|e| e.file_name.ends_with("/p01.png"))
        .expect("NFD export subfolder file should be scanned");
    let applied = p
        .storyboard_apply_refresh(
            &ch_id,
            &held,
            &[RefreshDecision {
                entry_index: matched_entry.entry_index,
                target_block_index: 0,
            }],
            1,
        )
        .unwrap();
    assert_eq!(applied.replacements.len(), 1);
}
