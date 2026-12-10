use std::f64::consts::PI;
use std::fmt::Write as _;
use std::io::Cursor;

use image::{ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect,
    Stroke, StrokeDash, Transform,
};

use super::roughs::ROUGH_MAX_DIM;
use super::sketch::{
    SketchAspect, SketchColor, SketchDoc, SketchFrame, SketchKind, SketchLayerId, SketchSize,
    SketchStroke,
};
use crate::core::model::{DrawingExportBackground, DrawingExportOptions, DrawingExportSize};
use crate::core::{Error, Result};

pub const FRAME_STROKE_WIDTH: f64 = 3.5;
pub const FRAME_COLOR_HEX: &str = "#1b1a18";
pub const PNG_LONG_EDGE: u32 = 1600;
pub const MAX_CANVAS_DIM: u32 = 30_000;
pub const MAX_CANVAS_PIXELS: u64 = 20_000_000;
pub const GUIDE_TRIM_INSET: i32 = 60;
pub const GUIDE_SAFE_INSET: i32 = 110;
pub const GUIDE_COLOR_RGB: (u8, u8, u8) = (0x8a, 0x86, 0x7e);
pub const GUIDE_OPACITY_U8: u8 = 56;
pub const KALEM_ROUGH_TEXT_PAYLOAD: &[u8] = b"Software\0Kalem rough export";
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const PNG_IHDR_HEADER: &[u8; 8] = b"\x00\x00\x00\x0dIHDR";
const PNG_IHDR_END: usize = 33;
const BLUE_PENCIL_R: f64 = 43.0;
const BLUE_PENCIL_G: f64 = 127.0;
const BLUE_PENCIL_BLACK_LUMA: f64 = (0.299 * 27.0 + 0.587 * 26.0 + 0.114 * 24.0) / 255.0;
const EXTERNAL_BLUE_PAPER_FLOOR: u32 = 230;
const EXTERNAL_KNOCKOUT_NOISE_FLOOR: u8 = 12;
const CAP_STEPS: usize = 6;
const EPS: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnderlayRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StrokeShape {
    Empty,
    Circle { cx: f64, cy: f64, r: f64 },
    Polygon(Vec<[f64; 2]>),
}

pub fn color_hex(color: SketchColor) -> &'static str {
    match color {
        SketchColor::Black => "#1b1a18",
        SketchColor::Blue => "#3b82c4",
        SketchColor::Gray => "#8a867e",
        SketchColor::Red => "#c44536",
    }
}

pub fn color_rgb(color: SketchColor) -> (u8, u8, u8) {
    match color {
        SketchColor::Black => (0x1b, 0x1a, 0x18),
        SketchColor::Blue => (0x3b, 0x82, 0xc4),
        SketchColor::Gray => (0x8a, 0x86, 0x7e),
        SketchColor::Red => (0xc4, 0x45, 0x36),
    }
}

pub fn base_radius(size: SketchSize) -> f64 {
    match size {
        SketchSize::Fine => 2.0,
        SketchSize::Med => 4.5,
        SketchSize::Bold => 9.0,
    }
}

pub fn radius_at(size: SketchSize, pressure: i32) -> f64 {
    let p = pressure.clamp(1, 255) as f64;
    base_radius(size) * (0.35 + 0.95 * (p / 255.0))
}

pub fn underlay_rect(vb_w: f64, vb_h: f64, img_w: f64, img_h: f64) -> UnderlayRect {
    if vb_w <= 0.0 || vb_h <= 0.0 || img_w <= 0.0 || img_h <= 0.0 {
        return UnderlayRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
    }
    let scale = (vb_w / img_w).min(vb_h / img_h);
    let w = img_w * scale;
    let h = img_h * scale;
    UnderlayRect {
        x: (vb_w - w) * 0.5,
        y: (vb_h - h) * 0.5,
        w,
        h,
    }
}

pub fn stroke_ribbon_polygon(pts: &[[i32; 3]], size: SketchSize) -> StrokeShape {
    if pts.is_empty() {
        return StrokeShape::Empty;
    }

    let mut clean: Vec<[f64; 3]> = Vec::with_capacity(pts.len());
    for &[x, y, p] in pts {
        let xf = x as f64;
        let yf = y as f64;
        let r = radius_at(size, p);
        if let Some(last) = clean.last_mut() {
            let dx = xf - last[0];
            let dy = yf - last[1];
            if dx * dx + dy * dy < EPS * EPS {
                if r > last[2] {
                    last[2] = r;
                }
                continue;
            }
        }
        clean.push([xf, yf, r]);
    }

    if clean.is_empty() {
        return StrokeShape::Empty;
    }
    if clean.len() == 1 {
        return StrokeShape::Circle {
            cx: clean[0][0],
            cy: clean[0][1],
            r: clean[0][2],
        };
    }

    let n = clean.len();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);

    for i in 0..n {
        let (tx, ty) = if i == 0 {
            unit_vec(clean[1][0] - clean[0][0], clean[1][1] - clean[0][1])
        } else if i == n - 1 {
            unit_vec(
                clean[n - 1][0] - clean[n - 2][0],
                clean[n - 1][1] - clean[n - 2][1],
            )
        } else {
            let (ix, iy) = unit_vec(clean[i][0] - clean[i - 1][0], clean[i][1] - clean[i - 1][1]);
            let (ox, oy) = unit_vec(clean[i + 1][0] - clean[i][0], clean[i + 1][1] - clean[i][1]);
            let sx = ix + ox;
            let sy = iy + oy;
            let slen = (sx * sx + sy * sy).sqrt();
            if slen > EPS {
                (sx / slen, sy / slen)
            } else {
                (ox, oy)
            }
        };
        let nx = -ty;
        let ny = tx;
        let r = clean[i][2];
        normals.push([nx, ny]);
        left.push([clean[i][0] + nx * r, clean[i][1] + ny * r]);
        right.push([clean[i][0] - nx * r, clean[i][1] - ny * r]);
    }

    let mut poly = Vec::with_capacity(n * 2 + CAP_STEPS * 2);
    poly.extend_from_slice(&left);

    let end = clean[n - 1];
    let end_angle = normals[n - 1][1].atan2(normals[n - 1][0]);
    for step in 1..CAP_STEPS {
        let theta = end_angle - PI * (step as f64) / (CAP_STEPS as f64);
        poly.push([end[0] + theta.cos() * end[2], end[1] + theta.sin() * end[2]]);
    }

    for pt in right.iter().rev() {
        poly.push(*pt);
    }

    let start = clean[0];
    let start_angle = (-normals[0][1]).atan2(-normals[0][0]);
    for step in 1..CAP_STEPS {
        let theta = start_angle - PI * (step as f64) / (CAP_STEPS as f64);
        poly.push([
            start[0] + theta.cos() * start[2],
            start[1] + theta.sin() * start[2],
        ]);
    }

    StrokeShape::Polygon(poly)
}

fn unit_vec(dx: f64, dy: f64) -> (f64, f64) {
    let len = (dx * dx + dy * dy).sqrt();
    if len > EPS {
        (dx / len, dy / len)
    } else {
        (1.0, 0.0)
    }
}

fn push_q1(out: &mut String, v: f64) {
    let tenths = (v * 10.0).round() as i64;
    if tenths == 0 {
        out.push('0');
        return;
    }
    let abs = tenths.unsigned_abs();
    if tenths < 0 {
        out.push('-');
    }
    let whole = abs / 10;
    let frac = abs % 10;
    if frac == 0 {
        let _ = write!(out, "{whole}");
    } else {
        let _ = write!(out, "{whole}.{frac}");
    }
}

fn render_svg_layer(
    out: &mut String,
    strokes: &[&SketchStroke],
    frames: &[&SketchFrame],
    opacity: u8,
) {
    if strokes.is_empty() && frames.is_empty() {
        return;
    }
    if opacity < 100 {
        let _ = write!(out, "<g opacity=\"{:.2}\">", opacity as f64 / 100.0);
    } else {
        out.push_str("<g>");
    }
    for s in strokes {
        let hex = color_hex(s.color);
        match stroke_ribbon_polygon(&s.pts, s.size) {
            StrokeShape::Empty => {}
            StrokeShape::Circle { cx, cy, r } => {
                out.push_str("<circle cx=\"");
                push_q1(out, cx);
                out.push_str("\" cy=\"");
                push_q1(out, cy);
                out.push_str("\" r=\"");
                push_q1(out, r);
                let _ = write!(out, "\" fill=\"{hex}\"/>");
            }
            StrokeShape::Polygon(pts) => {
                out.push_str("<path d=\"M");
                for (i, &[x, y]) in pts.iter().enumerate() {
                    if i > 0 {
                        out.push('L');
                    }
                    push_q1(out, x);
                    out.push(' ');
                    push_q1(out, y);
                }
                let _ = write!(out, "Z\" fill=\"{hex}\" fill-rule=\"nonzero\"/>");
            }
        }
    }
    for f in frames {
        if let Some(ref poly) = f.poly
            && poly.len() >= 3
        {
            out.push_str("<polygon points=\"");
            for (i, &[px, py]) in poly.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                let _ = write!(out, "{px},{py}");
            }
            let _ = write!(
                out,
                "\" fill=\"none\" stroke=\"{FRAME_COLOR_HEX}\" stroke-width=\"{FRAME_STROKE_WIDTH}\" stroke-linejoin=\"miter\"/>"
            );
        } else {
            let _ = write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{FRAME_COLOR_HEX}\" stroke-width=\"{FRAME_STROKE_WIDTH}\"/>",
                f.x, f.y, f.w, f.h
            );
        }
    }
    out.push_str("</g>");
}

pub fn render_sketch_svg(sketch: &SketchDoc, include_guides: bool) -> String {
    let vb_w = sketch.vb[0];
    let vb_h = sketch.vb[1];
    let mut out = String::with_capacity(512);
    let _ = write!(
        &mut out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {vb_w} {vb_h}\">"
    );
    if include_guides {
        let trim = 60;
        let safe = 110;
        if vb_w > trim * 2 && vb_h > trim * 2 {
            let _ = write!(
                &mut out,
                "<g opacity=\"0.22\"><rect x=\"{trim}\" y=\"{trim}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#8a867e\" stroke-width=\"1.5\"/>",
                vb_w - trim * 2,
                vb_h - trim * 2
            );
            if vb_w > safe * 2 && vb_h > safe * 2 {
                let _ = write!(
                    &mut out,
                    "<rect x=\"{safe}\" y=\"{safe}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#8a867e\" stroke-width=\"1\"/>",
                    vb_w - safe * 2,
                    vb_h - safe * 2
                );
            }
            if sketch.kind == super::sketch::SketchKind::Spread {
                let mid = vb_w / 2;
                let _ = write!(
                    &mut out,
                    "<path d=\"M{mid} 0L{mid} {vb_h}\" fill=\"none\" stroke=\"#8a867e\" stroke-width=\"1.5\"/>"
                );
            }
            out.push_str("</g>");
        }
    }

    if sketch.layers.rough.visible && sketch.layers.rough.opacity > 0 {
        let strokes: Vec<&SketchStroke> = sketch
            .strokes
            .iter()
            .filter(|s| s.layer == SketchLayerId::Rough)
            .collect();
        let frames: Vec<&SketchFrame> = sketch
            .frames
            .iter()
            .filter(|f| f.layer == SketchLayerId::Rough)
            .collect();
        render_svg_layer(&mut out, &strokes, &frames, sketch.layers.rough.opacity);
    }

    if sketch.layers.ink.visible && sketch.layers.ink.opacity > 0 {
        let strokes: Vec<&SketchStroke> = sketch
            .strokes
            .iter()
            .filter(|s| s.layer == SketchLayerId::Ink)
            .collect();
        let frames: Vec<&SketchFrame> = sketch
            .frames
            .iter()
            .filter(|f| f.layer == SketchLayerId::Ink)
            .collect();
        render_svg_layer(&mut out, &strokes, &frames, sketch.layers.ink.opacity);
    }

    out.push_str("</svg>");
    out
}

pub fn png_dimensions(vb: [i32; 2]) -> (u32, u32, f64) {
    let vb_w = vb[0].max(1) as f64;
    let vb_h = vb[1].max(1) as f64;
    let scale = PNG_LONG_EDGE as f64 / vb_w.max(vb_h);
    let w = (vb_w * scale).round().max(1.0) as u32;
    let h = (vb_h * scale).round().max(1.0) as u32;
    (w, h, scale)
}

pub fn export_dpi(size: DrawingExportSize) -> u32 {
    match size {
        DrawingExportSize::Print300 => 300,
        DrawingExportSize::Screen1600 => 72,
    }
}

pub fn canvas_dimensions(
    vb: [i32; 2],
    kind: SketchKind,
    aspect: SketchAspect,
    size: DrawingExportSize,
) -> Result<(u32, u32, f64)> {
    let (w, h, scale) = match size {
        DrawingExportSize::Print300 => match (kind, aspect) {
            (SketchKind::Page, SketchAspect::MangaB5) => (2150, 3040, 2.15),
            (SketchKind::Spread, SketchAspect::MangaB5) => (4300, 3040, 2.15),
            (SketchKind::Page, SketchAspect::ComicUs) => (2000, 3000, 2.00),
            (SketchKind::Spread, SketchAspect::ComicUs) => (4000, 3000, 2.00),
        },
        DrawingExportSize::Screen1600 => png_dimensions(vb),
    };
    if w == 0
        || h == 0
        || w > MAX_CANVAS_DIM
        || h > MAX_CANVAS_DIM
        || u64::from(w) * u64::from(h) > MAX_CANVAS_PIXELS
    {
        return Err(Error::Invalid(format!(
            "export canvas dimensions out of bounds: {w}x{h}"
        )));
    }
    Ok((w, h, scale))
}

pub(crate) fn blue_pencil_rgb(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let y = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.0;
    let t = ((y - BLUE_PENCIL_BLACK_LUMA) / (1.0 - BLUE_PENCIL_BLACK_LUMA)).clamp(0.0, 1.0);
    let out_r = (BLUE_PENCIL_R + (255.0 - BLUE_PENCIL_R) * t).round() as u8;
    let out_g = (BLUE_PENCIL_G + (255.0 - BLUE_PENCIL_G) * t).round() as u8;
    (out_r, out_g, 255)
}

pub(crate) fn paint_strokes_to_pixmap(
    target: &mut Pixmap,
    strokes: &[&SketchStroke],
    transform: Transform,
    blue_pencil: bool,
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    for s in strokes {
        let (raw_r, raw_g, raw_b) = color_rgb(s.color);
        let (r, g, b) = if blue_pencil {
            blue_pencil_rgb(raw_r, raw_g, raw_b)
        } else {
            (raw_r, raw_g, raw_b)
        };
        paint.set_color_rgba8(r, g, b, 255);
        let path = match stroke_ribbon_polygon(&s.pts, s.size) {
            StrokeShape::Empty => None,
            StrokeShape::Circle { cx, cy, r } => {
                PathBuilder::from_circle(cx as f32, cy as f32, r as f32)
            }
            StrokeShape::Polygon(pts) => {
                let mut pb = PathBuilder::new();
                if let Some(&[x0, y0]) = pts.first() {
                    pb.move_to(x0 as f32, y0 as f32);
                    for &[x, y] in &pts[1..] {
                        pb.line_to(x as f32, y as f32);
                    }
                    pb.close();
                }
                pb.finish()
            }
        };
        if let Some(path) = path {
            target.fill_path(&path, &paint, FillRule::Winding, transform, None);
        }
    }
}

pub(crate) fn paint_frames_to_pixmap(
    target: &mut Pixmap,
    frames: &[&SketchFrame],
    transform: Transform,
) {
    if frames.is_empty() {
        return;
    }
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let (r, g, b) = color_rgb(SketchColor::Black);
    paint.set_color_rgba8(r, g, b, 255);
    let stroke = Stroke {
        width: FRAME_STROKE_WIDTH as f32,
        ..Stroke::default()
    };
    for f in frames {
        if let Some(ref poly) = f.poly
            && poly.len() >= 3
        {
            let mut pb = PathBuilder::new();
            pb.move_to(poly[0][0] as f32, poly[0][1] as f32);
            for &[px, py] in &poly[1..] {
                pb.line_to(px as f32, py as f32);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, transform, None);
            }
        } else if let Some(rect) = Rect::from_xywh(f.x as f32, f.y as f32, f.w as f32, f.h as f32) {
            let path = PathBuilder::from_rect(rect);
            target.stroke_path(&path, &paint, &stroke, transform, None);
        }
    }
}

pub(crate) fn paint_guides_to_pixmap(
    target: &mut Pixmap,
    vb: [i32; 2],
    kind: SketchKind,
    transform: Transform,
    alpha: f32,
) {
    let vb_w = vb[0];
    let vb_h = vb[1];
    if vb_w <= GUIDE_TRIM_INSET * 2 || vb_h <= GUIDE_TRIM_INSET * 2 {
        return;
    }
    let alpha_u8 = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if alpha_u8 == 0 {
        return;
    }
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color_rgba8(
        GUIDE_COLOR_RGB.0,
        GUIDE_COLOR_RGB.1,
        GUIDE_COLOR_RGB.2,
        alpha_u8,
    );

    if let Some(trim_rect) = Rect::from_xywh(
        GUIDE_TRIM_INSET as f32,
        GUIDE_TRIM_INSET as f32,
        (vb_w - GUIDE_TRIM_INSET * 2) as f32,
        (vb_h - GUIDE_TRIM_INSET * 2) as f32,
    ) {
        let trim_stroke = Stroke {
            width: 1.5,
            ..Stroke::default()
        };
        let path = PathBuilder::from_rect(trim_rect);
        target.stroke_path(&path, &paint, &trim_stroke, transform, None);
    }

    if vb_w > GUIDE_SAFE_INSET * 2
        && vb_h > GUIDE_SAFE_INSET * 2
        && let Some(safe_rect) = Rect::from_xywh(
            GUIDE_SAFE_INSET as f32,
            GUIDE_SAFE_INSET as f32,
            (vb_w - GUIDE_SAFE_INSET * 2) as f32,
            (vb_h - GUIDE_SAFE_INSET * 2) as f32,
        )
    {
        let safe_stroke = Stroke {
            width: 1.0,
            dash: StrokeDash::new(vec![8.0, 6.0], 0.0),
            ..Stroke::default()
        };
        let path = PathBuilder::from_rect(safe_rect);
        target.stroke_path(&path, &paint, &safe_stroke, transform, None);
    }

    if kind == SketchKind::Spread {
        let mid = (vb_w / 2) as f32;
        let mut pb = PathBuilder::new();
        pb.move_to(mid, 0.0);
        pb.line_to(mid, vb_h as f32);
        if let Some(path) = pb.finish() {
            let center_stroke = Stroke {
                width: 1.5,
                ..Stroke::default()
            };
            target.stroke_path(&path, &paint, &center_stroke, transform, None);
        }
    }
}

fn paint_layer_to_pixmap(
    target: &mut Pixmap,
    strokes: &[&SketchStroke],
    frames: &[&SketchFrame],
    transform: Transform,
) {
    paint_strokes_to_pixmap(target, strokes, transform, false);
    paint_frames_to_pixmap(target, frames, transform);
}

pub(crate) fn decode_jpeg_to_rgba(jpeg_bytes: &[u8]) -> Result<RgbaImage> {
    let reader = ImageReader::new(Cursor::new(jpeg_bytes))
        .with_guessed_format()
        .map_err(|_| Error::Invalid("invalid JPEG image".into()))?;
    if reader.format() != Some(ImageFormat::Jpeg) {
        return Err(Error::Invalid("image must be a JPEG".into()));
    }
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| Error::Invalid("could not decode JPEG".into()))?;
    let (img_w, img_h) = decoder.dimensions();
    if img_w == 0 || img_h == 0 || img_w > ROUGH_MAX_DIM || img_h > ROUGH_MAX_DIM {
        return Err(Error::Invalid("JPEG dimensions invalid".into()));
    }
    let orient = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut limits = Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| Error::Invalid("JPEG exceeds decode cap".into()))?;
    decoder
        .set_limits(limits)
        .map_err(|_| Error::Invalid("JPEG exceeds decode cap".into()))?;
    let mut img = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| Error::Invalid("failed to decode JPEG".into()))?;
    img.apply_orientation(orient);
    Ok(img.into_rgba8())
}

pub(crate) fn paint_underlay_rgba_to_pixmap(
    pixmap: &mut Pixmap,
    rgba: RgbaImage,
    vb: [i32; 2],
    scale: f64,
    opacity: f32,
) -> Result<()> {
    let (w, h) = rgba.dimensions();
    let Some(size) = tiny_skia::IntSize::from_wh(w, h) else {
        return Err(Error::Invalid("invalid underlay dimensions".into()));
    };
    let Some(src) = Pixmap::from_vec(rgba.into_raw(), size) else {
        return Err(Error::Invalid("failed to construct underlay pixmap".into()));
    };

    let r = underlay_rect(vb[0] as f64, vb[1] as f64, w as f64, h as f64);
    let sx = (r.w * scale / w as f64) as f32;
    let sy = (r.h * scale / h as f64) as f32;
    let tx = (r.x * scale) as f32;
    let ty = (r.y * scale) as f32;
    let transform = Transform::from_row(sx, 0.0, 0.0, sy, tx, ty);
    let paint = PixmapPaint {
        opacity,
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, transform, None);
    Ok(())
}

pub(crate) fn paint_external_rough_rgba_to_pixmap(
    pixmap: &mut Pixmap,
    rgba: RgbaImage,
    vb: [i32; 2],
    scale: f64,
    blue_pencil: bool,
    transparent_knockout: bool,
) -> Result<()> {
    let (w, h) = rgba.dimensions();
    let Some(size) = tiny_skia::IntSize::from_wh(w, h) else {
        return Err(Error::Invalid("invalid rough dimensions".into()));
    };
    let mut raw = rgba.into_raw();
    // adr:storyboard-drawing-export
    let (pixels, _) = raw.as_chunks_mut::<4>();
    if blue_pencil {
        for px in pixels {
            let luma =
                (77 * u32::from(px[0]) + 150 * u32::from(px[1]) + 29 * u32::from(px[2])) >> 8;
            if luma >= EXTERNAL_BLUE_PAPER_FLOOR {
                *px = [0, 0, 0, 0];
            } else {
                let a = ((EXTERNAL_BLUE_PAPER_FLOOR - luma) * 255 + EXTERNAL_BLUE_PAPER_FLOOR / 2)
                    / EXTERNAL_BLUE_PAPER_FLOOR;
                px[0] = ((43 * a + 127) / 255) as u8;
                px[1] = ((127 * a + 127) / 255) as u8;
                px[2] = a as u8;
                px[3] = a as u8;
            }
        }
    } else if transparent_knockout {
        for px in pixels {
            let min_c = px[0].min(px[1]).min(px[2]);
            let a = 255 - min_c;
            if a <= EXTERNAL_KNOCKOUT_NOISE_FLOOR {
                *px = [0, 0, 0, 0];
            } else {
                px[0] -= min_c;
                px[1] -= min_c;
                px[2] -= min_c;
                px[3] = a;
            }
        }
    }
    let Some(src) = Pixmap::from_vec(raw, size) else {
        return Err(Error::Invalid("failed to construct rough pixmap".into()));
    };
    let r = underlay_rect(vb[0] as f64, vb[1] as f64, w as f64, h as f64);
    let sx = (r.w * scale / w as f64) as f32;
    let sy = (r.h * scale / h as f64) as f32;
    let tx = (r.x * scale) as f32;
    let ty = (r.y * scale) as f32;
    let transform = Transform::from_row(sx, 0.0, 0.0, sy, tx, ty);
    let paint = PixmapPaint {
        opacity: 1.0,
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, transform, None);
    Ok(())
}

fn composite_underlay_jpeg(
    pixmap: &mut Pixmap,
    jpeg_bytes: &[u8],
    vb: [i32; 2],
    scale: f64,
    opacity: u8,
) -> Result<()> {
    let rgba = decode_jpeg_to_rgba(jpeg_bytes)?;
    paint_underlay_rgba_to_pixmap(pixmap, rgba, vb, scale, opacity as f32 / 100.0)
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn push_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(payload);
    let crc = crc32_ieee(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

pub fn inject_png_metadata(png: &[u8], dpi: u32) -> Result<Vec<u8>> {
    // adr:storyboard-drawing-export
    if png.len() < PNG_IHDR_END || &png[0..8] != PNG_SIGNATURE || &png[8..16] != PNG_IHDR_HEADER {
        return Err(Error::Invalid(
            "invalid PNG header for metadata injection".into(),
        ));
    }
    let ppu: u32 = match dpi {
        300 => 11_811,
        72 => 2_835,
        other => ((f64::from(other.max(1)) / 0.0254).round() as u32).max(1),
    };
    let mut phys = [0u8; 9];
    phys[0..4].copy_from_slice(&ppu.to_be_bytes());
    phys[4..8].copy_from_slice(&ppu.to_be_bytes());
    phys[8] = 1;

    let mut out = Vec::with_capacity(png.len() + 21 + 12 + KALEM_ROUGH_TEXT_PAYLOAD.len());
    out.extend_from_slice(&png[..PNG_IHDR_END]);
    push_png_chunk(&mut out, b"pHYs", &phys);
    push_png_chunk(&mut out, b"tEXt", KALEM_ROUGH_TEXT_PAYLOAD);
    out.extend_from_slice(&png[PNG_IHDR_END..]);
    Ok(out)
}

fn composite_stroke_layer(
    pixmap: &mut Pixmap,
    strokes: &[&SketchStroke],
    opacity_pct: u8,
    transform: Transform,
    blue_pencil: bool,
) -> Result<()> {
    if strokes.is_empty() || opacity_pct == 0 {
        return Ok(());
    }
    let mut layer_pm = Pixmap::new(pixmap.width(), pixmap.height())
        .ok_or_else(|| Error::Invalid("failed to allocate layer surface".into()))?;
    paint_strokes_to_pixmap(&mut layer_pm, strokes, transform, blue_pencil);
    let paint = PixmapPaint {
        opacity: opacity_pct.min(100) as f32 / 100.0,
        blend_mode: BlendMode::Multiply,
        quality: FilterQuality::Nearest,
    };
    pixmap.draw_pixmap(0, 0, layer_pm.as_ref(), &paint, Transform::identity(), None);
    Ok(())
}

pub fn render_sketch_png_with_options(
    sketch: &SketchDoc,
    underlay_jpeg: Option<&[u8]>,
    opts: &DrawingExportOptions,
) -> Result<Vec<u8>> {
    let (px_w, px_h, scale) = canvas_dimensions(sketch.vb, sketch.kind, sketch.aspect, opts.size)?;
    let mut pixmap = Pixmap::new(px_w, px_h)
        .ok_or_else(|| Error::Invalid("failed to allocate sketch PNG surface".into()))?;
    if opts.background == DrawingExportBackground::WhitePaper {
        pixmap.fill(Color::WHITE);
    }

    if opts.include_underlay
        && sketch.underlay_visible
        && sketch.underlay_opacity > 0
        && let Some(jpeg) = underlay_jpeg
    {
        composite_underlay_jpeg(&mut pixmap, jpeg, sketch.vb, scale, sketch.underlay_opacity)?;
    }

    let transform = Transform::from_scale(scale as f32, scale as f32);

    if sketch.layers.rough.visible && sketch.layers.rough.opacity > 0 {
        let rough_strokes: Vec<&SketchStroke> = sketch
            .strokes
            .iter()
            .filter(|s| s.layer == SketchLayerId::Rough)
            .collect();
        composite_stroke_layer(
            &mut pixmap,
            &rough_strokes,
            sketch.layers.rough.opacity,
            transform,
            opts.blue_pencil,
        )?;
    }

    if sketch.layers.ink.visible && sketch.layers.ink.opacity > 0 {
        let ink_strokes: Vec<&SketchStroke> = sketch
            .strokes
            .iter()
            .filter(|s| s.layer == SketchLayerId::Ink)
            .collect();
        composite_stroke_layer(
            &mut pixmap,
            &ink_strokes,
            sketch.layers.ink.opacity,
            transform,
            false,
        )?;
    }

    let visible_frames: Vec<&SketchFrame> = sketch
        .frames
        .iter()
        .filter(|f| match f.layer {
            SketchLayerId::Rough => sketch.layers.rough.visible,
            SketchLayerId::Ink => sketch.layers.ink.visible,
        })
        .collect();
    if !visible_frames.is_empty() {
        let mut frame_pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate frame surface".into()))?;
        paint_frames_to_pixmap(&mut frame_pm, &visible_frames, transform);
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::Multiply,
            quality: FilterQuality::Nearest,
        };
        pixmap.draw_pixmap(0, 0, frame_pm.as_ref(), &paint, Transform::identity(), None);
    }

    if opts.include_guides {
        let mut guide_pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate guide surface".into()))?;
        paint_guides_to_pixmap(
            &mut guide_pm,
            sketch.vb,
            sketch.kind,
            transform,
            f32::from(GUIDE_OPACITY_U8) / 255.0,
        );
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::Multiply,
            quality: FilterQuality::Nearest,
        };
        pixmap.draw_pixmap(0, 0, guide_pm.as_ref(), &paint, Transform::identity(), None);
    }

    let encoded = pixmap
        .encode_png()
        .map_err(|e| Error::Invalid(format!("failed to encode sketch PNG: {e}")))?;
    inject_png_metadata(&encoded, export_dpi(opts.size))
}

pub fn render_external_rough_png(
    jpeg: &[u8],
    kind: SketchKind,
    aspect: SketchAspect,
    opts: &DrawingExportOptions,
) -> Result<Vec<u8>> {
    let vb = super::sketch::expected_vb(kind, aspect);
    let (px_w, px_h, scale) = canvas_dimensions(vb, kind, aspect, opts.size)?;
    let mut pixmap = Pixmap::new(px_w, px_h)
        .ok_or_else(|| Error::Invalid("failed to allocate rough PNG surface".into()))?;
    if opts.background == DrawingExportBackground::WhitePaper {
        pixmap.fill(Color::WHITE);
    }

    let rgba = decode_jpeg_to_rgba(jpeg)?;
    let transparent_knockout = opts.background == DrawingExportBackground::Transparent;
    paint_external_rough_rgba_to_pixmap(
        &mut pixmap,
        rgba,
        vb,
        scale,
        opts.blue_pencil,
        transparent_knockout,
    )?;

    if opts.include_guides {
        let transform = Transform::from_scale(scale as f32, scale as f32);
        let mut guide_pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate guide surface".into()))?;
        paint_guides_to_pixmap(
            &mut guide_pm,
            vb,
            kind,
            transform,
            f32::from(GUIDE_OPACITY_U8) / 255.0,
        );
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::Multiply,
            quality: FilterQuality::Nearest,
        };
        pixmap.draw_pixmap(0, 0, guide_pm.as_ref(), &paint, Transform::identity(), None);
    }

    let encoded = pixmap
        .encode_png()
        .map_err(|e| Error::Invalid(format!("failed to encode rough PNG: {e}")))?;
    inject_png_metadata(&encoded, export_dpi(opts.size))
}

pub fn render_sketch_png(
    sketch: &SketchDoc,
    underlay_jpeg: Option<&[u8]>,
    include_underlay: bool,
) -> Result<Vec<u8>> {
    let (px_w, px_h, scale) = png_dimensions(sketch.vb);
    let mut pixmap = Pixmap::new(px_w, px_h)
        .ok_or_else(|| Error::Invalid("failed to allocate sketch PNG surface".into()))?;
    pixmap.fill(Color::WHITE);

    if include_underlay
        && sketch.underlay_visible
        && sketch.underlay_opacity > 0
        && let Some(jpeg) = underlay_jpeg
    {
        composite_underlay_jpeg(&mut pixmap, jpeg, sketch.vb, scale, sketch.underlay_opacity)?;
    }

    let transform = Transform::from_scale(scale as f32, scale as f32);

    for (layer_id, state) in [
        (SketchLayerId::Rough, sketch.layers.rough),
        (SketchLayerId::Ink, sketch.layers.ink),
    ] {
        if !state.visible || state.opacity == 0 {
            continue;
        }
        let strokes: Vec<&SketchStroke> = sketch
            .strokes
            .iter()
            .filter(|s| s.layer == layer_id)
            .collect();
        let frames: Vec<&SketchFrame> = sketch
            .frames
            .iter()
            .filter(|f| f.layer == layer_id)
            .collect();
        if strokes.is_empty() && frames.is_empty() {
            continue;
        }
        if state.opacity == 100 {
            paint_layer_to_pixmap(&mut pixmap, &strokes, &frames, transform);
        } else {
            let mut layer_pm = Pixmap::new(px_w, px_h)
                .ok_or_else(|| Error::Invalid("failed to allocate layer surface".into()))?;
            paint_layer_to_pixmap(&mut layer_pm, &strokes, &frames, transform);
            let paint = PixmapPaint {
                opacity: state.opacity as f32 / 100.0,
                quality: FilterQuality::Nearest,
                ..PixmapPaint::default()
            };
            pixmap.draw_pixmap(0, 0, layer_pm.as_ref(), &paint, Transform::identity(), None);
        }
    }

    pixmap
        .encode_png()
        .map_err(|e| Error::Invalid(format!("failed to encode sketch PNG: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{DrawingExportFolderMode, DrawingExportFormat};

    fn base_png_opts() -> DrawingExportOptions {
        DrawingExportOptions {
            format: DrawingExportFormat::Png,
            blue_pencil: true,
            include_guides: false,
            include_underlay: false,
            include_empty_pages: false,
            background: DrawingExportBackground::Transparent,
            size: DrawingExportSize::Screen1600,
            folder_mode: DrawingExportFolderMode::AddMissing,
        }
    }

    fn make_jpeg(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
        let mut cur = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut cur, ImageFormat::Jpeg)
            .unwrap();
        cur.into_inner()
    }

    #[test]
    fn blue_pencil_ramp_matches_verified_values() {
        assert_eq!(blue_pencil_rgb(0x1b, 0x1a, 0x18), (43, 127, 255));
        assert_eq!(blue_pencil_rgb(0x8a, 0x86, 0x7e), (143, 188, 255));
        assert_eq!(blue_pencil_rgb(255, 255, 255), (255, 255, 255));
    }

    #[test]
    fn inject_png_metadata_validates_ihdr_and_writes_phys_and_text() {
        assert!(inject_png_metadata(b"not a png", 300).is_err());
        let mut bad_ihdr = vec![0u8; 40];
        bad_ihdr[0..8].copy_from_slice(PNG_SIGNATURE);
        bad_ihdr[8..16].copy_from_slice(b"\x00\x00\x00\x0dBAD!");
        assert!(inject_png_metadata(&bad_ihdr, 300).is_err());

        let pm = Pixmap::new(8, 8).unwrap();
        let raw = pm.encode_png().unwrap();
        let out = inject_png_metadata(&raw, 300).unwrap();
        assert_eq!(&out[37..41], b"pHYs");
        let ppu_x = u32::from_be_bytes(out[41..45].try_into().unwrap());
        let ppu_y = u32::from_be_bytes(out[45..49].try_into().unwrap());
        assert_eq!((ppu_x, ppu_y, out[49]), (11_811, 11_811, 1));
        let phys_crc = u32::from_be_bytes(out[50..54].try_into().unwrap());
        assert_eq!(phys_crc, crc32_ieee(&out[37..50]));

        let text_start = 54;
        let text_len =
            u32::from_be_bytes(out[text_start..text_start + 4].try_into().unwrap()) as usize;
        assert_eq!(&out[text_start + 4..text_start + 8], b"tEXt");
        assert_eq!(
            &out[text_start + 8..text_start + 8 + text_len],
            KALEM_ROUGH_TEXT_PAYLOAD
        );
        let text_crc = u32::from_be_bytes(
            out[text_start + 8 + text_len..text_start + 12 + text_len]
                .try_into()
                .unwrap(),
        );
        assert_eq!(
            text_crc,
            crc32_ieee(&out[text_start + 4..text_start + 8 + text_len])
        );

        let decoded = ImageReader::new(Cursor::new(&out))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!((decoded.width(), decoded.height()), (8, 8));

        let out72 = inject_png_metadata(&raw, 72).unwrap();
        let ppu72 = u32::from_be_bytes(out72[41..45].try_into().unwrap());
        assert_eq!(ppu72, 2_835);
    }

    #[test]
    fn transparent_png_skips_hidden_underlay_and_knocks_out_offwhite_paper() {
        let mut doc = SketchDoc::empty(
            "sk-000000000010".into(),
            SketchKind::Page,
            SketchAspect::MangaB5,
        );
        doc.underlay = Some("bg.jpg".into());
        doc.underlay_visible = false;
        doc.underlay_opacity = 80;
        let underlay = make_jpeg(32, 32, [200, 10, 10]);

        let mut opts = base_png_opts();
        opts.include_underlay = true;
        let png = render_sketch_png_with_options(&doc, Some(&underlay), &opts).unwrap();
        let img = ImageReader::new(Cursor::new(&png))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap()
            .into_rgba8();
        assert_eq!(img.get_pixel(500, 500).0[3], 0);

        let offwhite = make_jpeg(64, 64, [235, 235, 235]);
        let blue_png =
            render_external_rough_png(&offwhite, SketchKind::Page, SketchAspect::MangaB5, &opts)
                .unwrap();
        let blue_img = ImageReader::new(Cursor::new(&blue_png))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap()
            .into_rgba8();
        assert_eq!(blue_img.get_pixel(566, 800).0[3], 0);

        let red_line = make_jpeg(64, 64, [220, 40, 40]);
        opts.blue_pencil = false;
        let knockout_png =
            render_external_rough_png(&red_line, SketchKind::Page, SketchAspect::MangaB5, &opts)
                .unwrap();
        let ko_img = ImageReader::new(Cursor::new(&knockout_png))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap()
            .into_rgba8();
        let px = ko_img.get_pixel(566, 800).0;
        assert!(px[3] > 180);
        assert!(px[0] > px[1] + 100);
    }
}
