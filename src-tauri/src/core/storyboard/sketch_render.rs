use std::f64::consts::PI;
use std::fmt::Write as _;
use std::io::Cursor;

use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke,
    Transform,
};

use super::roughs::ROUGH_MAX_DIM;
use super::sketch::{SketchColor, SketchDoc, SketchFrame, SketchLayerId, SketchSize, SketchStroke};
use crate::core::{Error, Result};

pub const FRAME_STROKE_WIDTH: f64 = 3.5;
pub const FRAME_COLOR_HEX: &str = "#1b1a18";
pub const PNG_LONG_EDGE: u32 = 1600;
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

fn paint_layer_to_pixmap(
    target: &mut Pixmap,
    strokes: &[&SketchStroke],
    frames: &[&SketchFrame],
    transform: Transform,
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    for s in strokes {
        let (r, g, b) = color_rgb(s.color);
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

    if !frames.is_empty() {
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
            } else if let Some(rect) =
                Rect::from_xywh(f.x as f32, f.y as f32, f.w as f32, f.h as f32)
            {
                let path = PathBuilder::from_rect(rect);
                target.stroke_path(&path, &paint, &stroke, transform, None);
            }
        }
    }
}

fn composite_underlay_jpeg(
    pixmap: &mut Pixmap,
    jpeg_bytes: &[u8],
    vb: [i32; 2],
    scale: f64,
    opacity: u8,
) -> Result<()> {
    let reader = ImageReader::new(Cursor::new(jpeg_bytes))
        .with_guessed_format()
        .map_err(|_| Error::Invalid("invalid underlay image".into()))?;
    if reader.format() != Some(ImageFormat::Jpeg) {
        return Err(Error::Invalid("underlay must be a JPEG image".into()));
    }
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| Error::Invalid("could not decode underlay JPEG".into()))?;
    let (img_w, img_h) = decoder.dimensions();
    if img_w == 0 || img_h == 0 || img_w > ROUGH_MAX_DIM || img_h > ROUGH_MAX_DIM {
        return Err(Error::Invalid("underlay JPEG dimensions invalid".into()));
    }
    let orient = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut limits = Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| Error::Invalid("underlay JPEG exceeds decode cap".into()))?;
    decoder
        .set_limits(limits)
        .map_err(|_| Error::Invalid("underlay JPEG exceeds decode cap".into()))?;
    let mut img = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| Error::Invalid("failed to decode underlay JPEG".into()))?;
    img.apply_orientation(orient);
    let rgba = img.to_rgba8();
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
        opacity: opacity as f32 / 100.0,
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, transform, None);
    Ok(())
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
