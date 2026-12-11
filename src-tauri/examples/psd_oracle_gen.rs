use std::env;
use std::fs;
use std::path::PathBuf;

use kalem_lib::core::model::{
    DrawingExportBackground, DrawingExportFolderMode, DrawingExportFormat, DrawingExportOptions,
    DrawingExportSize,
};
use kalem_lib::core::storyboard::sketch::{
    SketchAspect, SketchColor, SketchDoc, SketchFrame, SketchKind, SketchLayerId, SketchLayerState,
    SketchLayers, SketchSize, SketchStroke, expected_vb,
};
use kalem_lib::core::storyboard::sketch_psd::{render_external_rough_psd, render_sketch_psd};
use serde_json::{Value, json};

fn make_jpeg(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let mut img = image::RgbImage::new(w, h);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let r = seed.wrapping_add((x % 200) as u8);
        let g = seed.wrapping_mul(3).wrapping_add((y % 200) as u8);
        let b = 180u8.wrapping_sub(((x + y) % 120) as u8);
        *px = image::Rgb([r, g, b]);
    }
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80);
    enc.encode_image(&img).unwrap();
    out
}

fn opts(
    size: DrawingExportSize,
    background: DrawingExportBackground,
    blue_pencil: bool,
    include_guides: bool,
    include_underlay: bool,
) -> DrawingExportOptions {
    DrawingExportOptions {
        format: DrawingExportFormat::Psd,
        blue_pencil,
        include_guides,
        include_underlay,
        include_empty_pages: true,
        background,
        size,
        folder_mode: DrawingExportFolderMode::AddMissing,
    }
}

fn stroke(
    id: &str,
    layer: SketchLayerId,
    color: SketchColor,
    size: SketchSize,
    pts: Vec<[i32; 3]>,
) -> SketchStroke {
    SketchStroke {
        id: id.into(),
        layer,
        color,
        size,
        pts,
    }
}

fn rect_frame(id: &str, layer: SketchLayerId, x: i32, y: i32, w: i32, h: i32) -> SketchFrame {
    SketchFrame {
        id: id.into(),
        layer,
        x,
        y,
        w,
        h,
        poly: None,
    }
}

fn poly_frame(id: &str, layer: SketchLayerId, pts: Vec<[i32; 2]>) -> SketchFrame {
    let min_x = pts.iter().map(|p| p[0]).min().unwrap_or(0);
    let max_x = pts.iter().map(|p| p[0]).max().unwrap_or(100);
    let min_y = pts.iter().map(|p| p[1]).min().unwrap_or(0);
    let max_y = pts.iter().map(|p| p[1]).max().unwrap_or(100);
    SketchFrame {
        id: id.into(),
        layer,
        x: min_x,
        y: min_y,
        w: (max_x - min_x).max(20),
        h: (max_y - min_y).max(20),
        poly: Some(pts),
    }
}

fn layer_spec(name: &str, blend: &str, opacity: u8, visible: bool, empty_bbox: bool) -> Value {
    json!({
        "name": name,
        "blend": blend,
        "opacity": opacity,
        "visible": visible,
        "empty_bbox": empty_bbox,
    })
}

struct PinFixture {
    file: &'static str,
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    dpi: u32,
    transparent: bool,
    guide_count: usize,
    layers: Vec<Value>,
}

fn build_tier1_pins() -> (Value, Vec<PinFixture>) {
    let mut d1 = SketchDoc::empty(
        "sk-000000000101".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    d1.strokes.push(stroke(
        "s-0194f1a2b300000000000101",
        SketchLayerId::Rough,
        SketchColor::Black,
        SketchSize::Med,
        vec![[180, 220, 200], [520, 480, 220]],
    ));
    d1.strokes.push(stroke(
        "s-0194f1a2b300000000000102",
        SketchLayerId::Ink,
        SketchColor::Black,
        SketchSize::Bold,
        vec![[220, 620, 230], [740, 880, 240]],
    ));
    d1.frames.push(rect_frame(
        "f-0194f1a2b300000000000101",
        SketchLayerId::Ink,
        120,
        140,
        760,
        1100,
    ));
    let b1 = render_sketch_psd(
        &d1,
        None,
        &opts(
            DrawingExportSize::Screen1600,
            DrawingExportBackground::WhitePaper,
            true,
            true,
            false,
        ),
    )
    .unwrap();

    let d2 = SketchDoc::empty(
        "sk-000000000102".into(),
        SketchKind::Page,
        SketchAspect::ComicUs,
    );
    let b2 = render_sketch_psd(
        &d2,
        None,
        &opts(
            DrawingExportSize::Screen1600,
            DrawingExportBackground::Transparent,
            false,
            false,
            false,
        ),
    )
    .unwrap();

    let jpg = make_jpeg(160, 224, 42);
    let b3 = render_external_rough_psd(
        &jpg,
        SketchKind::Page,
        SketchAspect::MangaB5,
        &opts(
            DrawingExportSize::Screen1600,
            DrawingExportBackground::WhitePaper,
            true,
            true,
            false,
        ),
    )
    .unwrap();

    let mut d4 = SketchDoc::empty(
        "sk-000000000104".into(),
        SketchKind::Spread,
        SketchAspect::MangaB5,
    );
    d4.underlay = Some("pin-ul.jpg".into());
    d4.underlay_visible = true;
    d4.underlay_opacity = 50;
    d4.layers = SketchLayers {
        rough: SketchLayerState {
            visible: false,
            opacity: 60,
        },
        ink: SketchLayerState {
            visible: true,
            opacity: 85,
        },
    };
    d4.strokes.push(stroke(
        "s-0194f1a2b300000000000104",
        SketchLayerId::Rough,
        SketchColor::Blue,
        SketchSize::Fine,
        vec![[220, 220, 180], [900, 700, 200]],
    ));
    d4.strokes.push(stroke(
        "s-0194f1a2b300000000000105",
        SketchLayerId::Ink,
        SketchColor::Black,
        SketchSize::Med,
        vec![[300, 320, 200], [1640, 1080, 220]],
    ));
    d4.frames.push(poly_frame(
        "f-0194f1a2b300000000000104",
        SketchLayerId::Ink,
        vec![[160, 160], [920, 200], [880, 1220], [160, 1180]],
    ));
    let ul_jpg = make_jpeg(240, 170, 55);
    let b4 = render_sketch_psd(
        &d4,
        Some(&ul_jpg),
        &opts(
            DrawingExportSize::Screen1600,
            DrawingExportBackground::Transparent,
            true,
            true,
            true,
        ),
    )
    .unwrap();

    (
        json!({
            "screen1600_manga_paper_blue_guides": blake3::hash(&b1).to_hex().to_string(),
            "screen1600_empty_transparent_fallback": blake3::hash(&b2).to_hex().to_string(),
            "screen1600_external_jpeg_paper_guides": blake3::hash(&b3).to_hex().to_string(),
            "screen1600_spread_transparent_underlay_poly_hidden": blake3::hash(&b4).to_hex().to_string(),
        }),
        vec![
            PinFixture {
                file: "pin_01_screen1600_manga_paper_blue_guides.psd",
                bytes: b1,
                width: 1132,
                height: 1600,
                dpi: 72,
                transparent: false,
                guide_count: 8,
                layers: vec![
                    layer_spec("Paper", "normal", 255, true, false),
                    layer_spec("Draft", "multiply", 179, true, false),
                    layer_spec("Lines", "multiply", 255, true, false),
                    layer_spec("Panel Frames", "multiply", 255, true, false),
                    layer_spec("Guides", "multiply", 56, true, false),
                ],
            },
            PinFixture {
                file: "pin_03_screen1600_external_jpeg_paper_guides.psd",
                bytes: b3,
                width: 1132,
                height: 1600,
                dpi: 72,
                transparent: false,
                guide_count: 8,
                layers: vec![
                    layer_spec("Paper", "normal", 255, true, false),
                    layer_spec("Draft", "multiply", 255, true, false),
                    layer_spec("Guides", "multiply", 56, true, false),
                ],
            },
            PinFixture {
                file: "pin_04_screen1600_spread_transparent_underlay_poly_hidden.psd",
                bytes: b4,
                width: 1600,
                height: 1131,
                dpi: 72,
                transparent: true,
                guide_count: 9,
                layers: vec![
                    layer_spec("Underlay", "normal", 128, true, false),
                    layer_spec("Draft", "multiply", 153, false, false),
                    layer_spec("Lines", "multiply", 217, true, false),
                    layer_spec("Panel Frames", "multiply", 255, true, false),
                    layer_spec("Guides", "multiply", 56, true, false),
                ],
            },
        ],
    )
}

fn main() {
    let out_dir = env::args()
        .nth(1)
        .or_else(|| env::var("KALEM_PSD_ORACLE_DIR").ok())
        .map(PathBuf::from)
        .expect("pass output dir as argv[1] or KALEM_PSD_ORACLE_DIR");
    fs::create_dir_all(&out_dir).unwrap();

    let mut fixtures: Vec<Value> = Vec::new();
    let underlay_jpg = make_jpeg(320, 226, 77);
    let ext_jpg = make_jpeg(400, 300, 91);

    let mut emit = |file: &str,
                    bytes: Vec<u8>,
                    width: u32,
                    height: u32,
                    dpi: u32,
                    transparent: bool,
                    guide_count: usize,
                    layers: Vec<Value>| {
        let hash = blake3::hash(&bytes).to_hex().to_string();
        fs::write(out_dir.join(file), &bytes).unwrap();
        fixtures.push(json!({
            "file": file,
            "bytes": bytes.len(),
            "blake3": hash,
            "width": width,
            "height": height,
            "dpi": dpi,
            "transparent": transparent,
            "guide_count": guide_count,
            "layers": layers,
        }));
    };

    let mut f1 = SketchDoc::empty(
        "sk-000000000001".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    f1.strokes.push(stroke(
        "s-0194f1a2b300000000000001",
        SketchLayerId::Rough,
        SketchColor::Black,
        SketchSize::Med,
        vec![[200, 260, 210], [720, 420, 220], [500, 900, 190]],
    ));
    f1.strokes.push(stroke(
        "s-0194f1a2b300000000000002",
        SketchLayerId::Ink,
        SketchColor::Black,
        SketchSize::Bold,
        vec![[240, 620, 240], [760, 1080, 230]],
    ));
    f1.frames.push(rect_frame(
        "f-0194f1a2b300000000000001",
        SketchLayerId::Ink,
        120,
        140,
        760,
        1130,
    ));
    emit(
        "01_manga_b5_300dpi_paper_blue_guides.psd",
        render_sketch_psd(
            &f1,
            None,
            &opts(
                DrawingExportSize::Print300,
                DrawingExportBackground::WhitePaper,
                true,
                true,
                false,
            ),
        )
        .unwrap(),
        2150,
        3040,
        300,
        false,
        8,
        vec![
            layer_spec("Paper", "normal", 255, true, false),
            layer_spec("Draft", "multiply", 179, true, false),
            layer_spec("Lines", "multiply", 255, true, false),
            layer_spec("Panel Frames", "multiply", 255, true, false),
            layer_spec("Guides", "multiply", 56, true, false),
        ],
    );

    let mut f2 = SketchDoc::empty(
        "sk-000000000002".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    f2.strokes.push(stroke(
        "s-0194f1a2b300000000000003",
        SketchLayerId::Rough,
        SketchColor::Blue,
        SketchSize::Fine,
        vec![[180, 300, 180], [820, 1100, 210]],
    ));
    f2.strokes.push(stroke(
        "s-0194f1a2b300000000000004",
        SketchLayerId::Ink,
        SketchColor::Red,
        SketchSize::Med,
        vec![[760, 280, 200], [220, 1160, 200]],
    ));
    emit(
        "02_manga_b5_72dpi_transparent_no_guides.psd",
        render_sketch_psd(
            &f2,
            None,
            &opts(
                DrawingExportSize::Screen1600,
                DrawingExportBackground::Transparent,
                false,
                false,
                false,
            ),
        )
        .unwrap(),
        1132,
        1600,
        72,
        true,
        0,
        vec![
            layer_spec("Draft", "multiply", 179, true, false),
            layer_spec("Lines", "multiply", 255, true, false),
        ],
    );

    let mut f3 = SketchDoc::empty(
        "sk-000000000003".into(),
        SketchKind::Spread,
        SketchAspect::MangaB5,
    );
    f3.underlay = Some("ref-hidden.jpg".into());
    f3.underlay_visible = false;
    f3.underlay_opacity = 45;
    f3.strokes.push(stroke(
        "s-0194f1a2b300000000000005",
        SketchLayerId::Ink,
        SketchColor::Black,
        SketchSize::Bold,
        vec![[300, 300, 220], [1700, 1100, 220]],
    ));
    f3.frames.push(poly_frame(
        "f-0194f1a2b300000000000002",
        SketchLayerId::Ink,
        vec![[140, 140], [940, 220], [860, 1260], [140, 1200]],
    ));
    f3.frames.push(poly_frame(
        "f-0194f1a2b300000000000003",
        SketchLayerId::Ink,
        vec![[1060, 200], [1860, 140], [1860, 1240], [1020, 1160]],
    ));
    emit(
        "03_manga_b5_300dpi_spread_hidden_underlay.psd",
        render_sketch_psd(
            &f3,
            Some(&underlay_jpg),
            &opts(
                DrawingExportSize::Print300,
                DrawingExportBackground::WhitePaper,
                true,
                true,
                true,
            ),
        )
        .unwrap(),
        4300,
        3040,
        300,
        false,
        9,
        vec![
            layer_spec("Paper", "normal", 255, true, false),
            layer_spec("Underlay", "normal", 115, false, false),
            layer_spec("Lines", "multiply", 255, true, false),
            layer_spec("Panel Frames", "multiply", 255, true, false),
            layer_spec("Guides", "multiply", 56, true, false),
        ],
    );

    let mut f4 = f3.clone();
    f4.id = "sk-000000000004".into();
    f4.underlay_visible = true;
    f4.underlay_opacity = 60;
    f4.strokes.push(stroke(
        "s-0194f1a2b300000000000006",
        SketchLayerId::Rough,
        SketchColor::Black,
        SketchSize::Med,
        vec![[420, 960, 200], [1560, 380, 200]],
    ));
    emit(
        "04_manga_b5_300dpi_spread_visible_underlay.psd",
        render_sketch_psd(
            &f4,
            Some(&underlay_jpg),
            &opts(
                DrawingExportSize::Print300,
                DrawingExportBackground::WhitePaper,
                true,
                true,
                true,
            ),
        )
        .unwrap(),
        4300,
        3040,
        300,
        false,
        9,
        vec![
            layer_spec("Paper", "normal", 255, true, false),
            layer_spec("Underlay", "normal", 153, true, false),
            layer_spec("Draft", "multiply", 179, true, false),
            layer_spec("Lines", "multiply", 255, true, false),
            layer_spec("Panel Frames", "multiply", 255, true, false),
            layer_spec("Guides", "multiply", 56, true, false),
        ],
    );

    let f5 = SketchDoc::empty(
        "sk-000000000005".into(),
        SketchKind::Page,
        SketchAspect::ComicUs,
    );
    emit(
        "05_empty_transparent_no_guides_fallback.psd",
        render_sketch_psd(
            &f5,
            None,
            &opts(
                DrawingExportSize::Screen1600,
                DrawingExportBackground::Transparent,
                false,
                false,
                false,
            ),
        )
        .unwrap(),
        1067,
        1600,
        72,
        true,
        0,
        vec![layer_spec("Draft", "multiply", 255, true, true)],
    );

    emit(
        "06_comic_us_300dpi_spread_external_jpeg.psd",
        render_external_rough_psd(
            &ext_jpg,
            SketchKind::Spread,
            SketchAspect::ComicUs,
            &opts(
                DrawingExportSize::Print300,
                DrawingExportBackground::Transparent,
                true,
                true,
                false,
            ),
        )
        .unwrap(),
        4000,
        3000,
        300,
        true,
        9,
        vec![
            layer_spec("Draft", "multiply", 255, true, false),
            layer_spec("Guides", "multiply", 56, true, false),
        ],
    );

    let mut f7 = SketchDoc::empty(
        "sk-000000000007".into(),
        SketchKind::Page,
        SketchAspect::MangaB5,
    );
    f7.vb = expected_vb(SketchKind::Page, SketchAspect::MangaB5);
    f7.layers = SketchLayers {
        rough: SketchLayerState {
            visible: false,
            opacity: 55,
        },
        ink: SketchLayerState {
            visible: true,
            opacity: 90,
        },
    };
    for i in 0..200u32 {
        let layer = if i % 2 == 0 {
            SketchLayerId::Rough
        } else {
            SketchLayerId::Ink
        };
        let color = match i % 4 {
            0 => SketchColor::Black,
            1 => SketchColor::Blue,
            2 => SketchColor::Gray,
            _ => SketchColor::Red,
        };
        let size = match i % 3 {
            0 => SketchSize::Fine,
            1 => SketchSize::Med,
            _ => SketchSize::Bold,
        };
        let x0 = 100 + ((i * 37) % 720) as i32;
        let y0 = 120 + ((i * 53) % 1120) as i32;
        let x1 = (x0 + 80 + (i % 40) as i32).min(920);
        let y1 = (y0 + 60 + ((i * 7) % 50) as i32).min(1320);
        f7.strokes.push(stroke(
            &format!("s-0194f1a2b30000000000{:04x}", i + 100),
            layer,
            color,
            size,
            vec![[x0, y0, 140], [(x0 + x1) / 2, y0 + 25, 220], [x1, y1, 160]],
        ));
    }
    for i in 0..12i32 {
        let col = i % 3;
        let row = i / 3;
        let x = 100 + col * 260;
        let y = 120 + row * 290;
        f7.frames.push(poly_frame(
            &format!("f-0194f1a2b30000000000{:04x}", i + 100),
            SketchLayerId::Ink,
            vec![
                [x, y + 10],
                [x + 230, y],
                [x + 220, y + 250],
                [x + 12, y + 260],
            ],
        ));
    }
    emit(
        "07_stress_200_strokes_12_polys_hidden_draft.psd",
        render_sketch_psd(
            &f7,
            None,
            &opts(
                DrawingExportSize::Print300,
                DrawingExportBackground::WhitePaper,
                true,
                true,
                false,
            ),
        )
        .unwrap(),
        2150,
        3040,
        300,
        false,
        8,
        vec![
            layer_spec("Paper", "normal", 255, true, false),
            layer_spec("Draft", "multiply", 140, false, false),
            layer_spec("Lines", "multiply", 230, true, false),
            layer_spec("Panel Frames", "multiply", 255, true, false),
            layer_spec("Guides", "multiply", 56, true, false),
        ],
    );

    let (tier1_pins, pin_fixtures) = build_tier1_pins();
    for pin in pin_fixtures {
        emit(
            pin.file,
            pin.bytes,
            pin.width,
            pin.height,
            pin.dpi,
            pin.transparent,
            pin.guide_count,
            pin.layers,
        );
    }

    let manifest = json!({
        "tier1_pins": tier1_pins,
        "fixtures": fixtures,
    });
    fs::write(
        out_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    println!(
        "generated {} PSD fixtures in {}",
        fixtures.len(),
        out_dir.display()
    );
}
