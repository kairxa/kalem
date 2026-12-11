use tiny_skia::{BlendMode, Color, FilterQuality, Pixmap, PixmapPaint, Transform};

use super::sketch::{
    SketchAspect, SketchDoc, SketchFrame, SketchKind, SketchLayerId, SketchLayerState,
    SketchStroke, expected_vb,
};
use super::sketch_render::{
    GUIDE_OPACITY_U8, GUIDE_SAFE_INSET, GUIDE_TRIM_INSET, canvas_dimensions, decode_jpeg_to_rgba,
    export_dpi, paint_external_rough_rgba_to_pixmap, paint_frames_to_pixmap,
    paint_guides_to_pixmap, paint_strokes_to_pixmap, paint_underlay_rgba_to_pixmap,
};
use crate::core::model::{DrawingExportBackground, DrawingExportOptions};
use crate::core::{Error, Result};

const PSD_SIGNATURE: &[u8; 4] = b"8BPS";
const PSD_VERSION: u16 = 1;
const PSD_DEPTH_8BIT: u16 = 8;
const PSD_COLOR_MODE_RGB: u16 = 3;
const PSD_RESOURCE_SIG: &[u8; 4] = b"8BIM";
const RES_ID_RESOLUTION_INFO: u16 = 0x03ED;
const RES_ID_GRID_AND_GUIDES: u16 = 0x0408;
const RES_UNIT_PIXELS_PER_INCH: i16 = 1;
const RES_UNIT_INCHES: i16 = 1;
const GUIDE_VERSION: u32 = 1;
const GUIDE_GRID_DEFAULT: u32 = 576;
const GUIDE_DIR_VERTICAL: u8 = 0;
const GUIDE_DIR_HORIZONTAL: u8 = 1;
const BLEND_NORMAL: [u8; 4] = *b"norm";
const BLEND_MULTIPLY: [u8; 4] = *b"mul ";
const LAYER_FLAG_HIDDEN: u8 = 0x02;
const COMPRESSION_RAW: u16 = 0;
const COMPRESSION_PACKBITS: u16 = 1;
const LAYER_CHANNEL_IDS: [i16; 4] = [-1, 0, 1, 2];

enum LayerChannels {
    Empty,
    SolidRow {
        row_bytes: Vec<u8>,
        row_count: usize,
    },
    Compressed {
        row_counts: [Vec<u16>; 4],
        data: [Vec<u8>; 4],
    },
}

struct EncodedLayer {
    name: &'static str,
    rect: [i32; 4],
    blend_key: [u8; 4],
    opacity: u8,
    visible: bool,
    channels: LayerChannels,
}

fn pct_to_u8(pct: u8) -> u8 {
    ((u16::from(pct.min(100)) * 255 + 50) / 100) as u8
}

fn layer_state(doc: &SketchDoc, id: SketchLayerId) -> SketchLayerState {
    match id {
        SketchLayerId::Rough => doc.layers.rough,
        SketchLayerId::Ink => doc.layers.ink,
    }
}

pub(crate) fn packbits_encode_row(src: &[u8], dst: &mut Vec<u8>) {
    let mut i = 0;
    let n = src.len();
    let mut lit_start: Option<usize> = None;

    let flush_lit = |dst: &mut Vec<u8>, start: &mut Option<usize>, end: usize| {
        if let Some(mut s) = start.take() {
            while s < end {
                let chunk = (end - s).min(128);
                dst.push((chunk - 1) as u8);
                dst.extend_from_slice(&src[s..s + chunk]);
                s += chunk;
            }
        }
    };

    while i < n {
        let b = src[i];
        let mut run = 1usize;
        while i + run < n && run < 128 && src[i + run] == b {
            run += 1;
        }
        let emit_run = run >= 3 || (run == 2 && lit_start.is_none());
        if emit_run {
            flush_lit(dst, &mut lit_start, i);
            // adr:storyboard-drawing-export
            dst.push((1 - run as isize) as i8 as u8);
            dst.push(b);
            i += run;
        } else {
            if lit_start.is_none() {
                lit_start = Some(i);
            }
            i += 1;
            if let Some(s) = lit_start
                && i - s == 128
            {
                flush_lit(dst, &mut lit_start, i);
            }
        }
    }
    flush_lit(dst, &mut lit_start, n);
}

fn make_paper_layer(width: u32, height: u32) -> Result<EncodedLayer> {
    let mut row_bytes = Vec::new();
    let white_row = vec![0xFFu8; width as usize];
    packbits_encode_row(&white_row, &mut row_bytes);
    let _ = u16::try_from(row_bytes.len())
        .map_err(|_| Error::Invalid("paper PackBits row exceeds u16".into()))?;
    Ok(EncodedLayer {
        name: "Paper",
        rect: [0, 0, height as i32, width as i32],
        blend_key: BLEND_NORMAL,
        opacity: 255,
        visible: true,
        channels: LayerChannels::SolidRow {
            row_bytes,
            row_count: height as usize,
        },
    })
}

fn make_empty_layer(
    name: &'static str,
    blend_key: [u8; 4],
    opacity: u8,
    visible: bool,
) -> EncodedLayer {
    EncodedLayer {
        name,
        rect: [0, 0, 0, 0],
        blend_key,
        opacity,
        visible,
        channels: LayerChannels::Empty,
    }
}

fn encode_pixmap_layer(
    name: &'static str,
    pixmap: &Pixmap,
    blend_key: [u8; 4],
    opacity: u8,
    visible: bool,
) -> Result<EncodedLayer> {
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    let pixels = pixmap.pixels();

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in 0..h {
        let row = &pixels[y * w..(y + 1) * w];
        for (x, px) in row.iter().enumerate() {
            if px.alpha() != 0 {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if !found {
        return Ok(make_empty_layer(name, blend_key, opacity, visible));
    }

    let rect_w = max_x - min_x + 1;
    let rect_h = max_y - min_y + 1;
    let mut row_counts = [
        Vec::with_capacity(rect_h),
        Vec::with_capacity(rect_h),
        Vec::with_capacity(rect_h),
        Vec::with_capacity(rect_h),
    ];
    let mut data = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut row_a = vec![0u8; rect_w];
    let mut row_r = vec![0u8; rect_w];
    let mut row_g = vec![0u8; rect_w];
    let mut row_b = vec![0u8; rect_w];

    for y in min_y..=max_y {
        let row = &pixels[y * w..(y + 1) * w];
        for (dx, px) in row[min_x..=max_x].iter().enumerate() {
            let straight = px.demultiply();
            row_a[dx] = straight.alpha();
            row_r[dx] = straight.red();
            row_g[dx] = straight.green();
            row_b[dx] = straight.blue();
        }
        for (ch, row_slice) in [
            row_a.as_slice(),
            row_r.as_slice(),
            row_g.as_slice(),
            row_b.as_slice(),
        ]
        .into_iter()
        .enumerate()
        {
            let before = data[ch].len();
            packbits_encode_row(row_slice, &mut data[ch]);
            let encoded_len = data[ch].len() - before;
            let len_u16 = u16::try_from(encoded_len)
                .map_err(|_| Error::Invalid("PackBits layer row exceeds u16".into()))?;
            row_counts[ch].push(len_u16);
        }
    }

    // adr:storyboard-drawing-export
    Ok(EncodedLayer {
        name,
        rect: [
            min_y as i32,
            min_x as i32,
            (max_y + 1) as i32,
            (max_x + 1) as i32,
        ],
        blend_key,
        opacity,
        visible,
        channels: LayerChannels::Compressed { row_counts, data },
    })
}

fn composite_layer_onto(
    composite: &mut Pixmap,
    layer_pm: &Pixmap,
    blend_key: [u8; 4],
    opacity: u8,
    visible: bool,
) {
    if !visible || opacity == 0 {
        return;
    }
    let paint = PixmapPaint {
        opacity: f32::from(opacity) / 255.0,
        blend_mode: if blend_key == BLEND_MULTIPLY {
            BlendMode::Multiply
        } else {
            BlendMode::SourceOver
        },
        quality: FilterQuality::Nearest,
    };
    composite.draw_pixmap(0, 0, layer_pm.as_ref(), &paint, Transform::identity(), None);
}

fn push_resource_block(out: &mut Vec<u8>, id: u16, payload: &[u8]) {
    out.extend_from_slice(PSD_RESOURCE_SIG);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0u8, 0u8]);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0u8);
    }
}

fn build_resources_section(
    dpi: u32,
    vb: [i32; 2],
    kind: SketchKind,
    scale: f64,
    include_guides: bool,
) -> Vec<u8> {
    let mut res = Vec::with_capacity(128);
    let fixed_dpi = dpi << 16;
    let mut res_info = Vec::with_capacity(16);
    res_info.extend_from_slice(&fixed_dpi.to_be_bytes());
    res_info.extend_from_slice(&RES_UNIT_PIXELS_PER_INCH.to_be_bytes());
    res_info.extend_from_slice(&RES_UNIT_INCHES.to_be_bytes());
    res_info.extend_from_slice(&fixed_dpi.to_be_bytes());
    res_info.extend_from_slice(&RES_UNIT_PIXELS_PER_INCH.to_be_bytes());
    res_info.extend_from_slice(&RES_UNIT_INCHES.to_be_bytes());
    push_resource_block(&mut res, RES_ID_RESOLUTION_INFO, &res_info);

    if include_guides && vb[0] > GUIDE_TRIM_INSET * 2 && vb[1] > GUIDE_TRIM_INSET * 2 {
        let mut guides: Vec<(i32, u8)> = Vec::with_capacity(9);
        let to_guide_pos =
            |coord_vb: i32| -> i32 { (f64::from(coord_vb) * scale * 32.0).round() as i32 };
        guides.push((to_guide_pos(GUIDE_TRIM_INSET), GUIDE_DIR_VERTICAL));
        guides.push((to_guide_pos(vb[0] - GUIDE_TRIM_INSET), GUIDE_DIR_VERTICAL));
        guides.push((to_guide_pos(GUIDE_TRIM_INSET), GUIDE_DIR_HORIZONTAL));
        guides.push((to_guide_pos(vb[1] - GUIDE_TRIM_INSET), GUIDE_DIR_HORIZONTAL));

        if vb[0] > GUIDE_SAFE_INSET * 2 && vb[1] > GUIDE_SAFE_INSET * 2 {
            guides.push((to_guide_pos(GUIDE_SAFE_INSET), GUIDE_DIR_VERTICAL));
            guides.push((to_guide_pos(vb[0] - GUIDE_SAFE_INSET), GUIDE_DIR_VERTICAL));
            guides.push((to_guide_pos(GUIDE_SAFE_INSET), GUIDE_DIR_HORIZONTAL));
            guides.push((to_guide_pos(vb[1] - GUIDE_SAFE_INSET), GUIDE_DIR_HORIZONTAL));
        }

        if kind == SketchKind::Spread {
            guides.push((to_guide_pos(vb[0] / 2), GUIDE_DIR_VERTICAL));
        }

        let mut payload = Vec::with_capacity(16 + guides.len() * 5);
        payload.extend_from_slice(&GUIDE_VERSION.to_be_bytes());
        payload.extend_from_slice(&GUIDE_GRID_DEFAULT.to_be_bytes());
        payload.extend_from_slice(&GUIDE_GRID_DEFAULT.to_be_bytes());
        payload.extend_from_slice(&(guides.len() as u32).to_be_bytes());
        for (loc, dir) in guides {
            payload.extend_from_slice(&loc.to_be_bytes());
            payload.push(dir);
        }
        push_resource_block(&mut res, RES_ID_GRID_AND_GUIDES, &payload);
    }

    res
}

fn padded_pascal_name(name: &str) -> Vec<u8> {
    let bytes = name.as_bytes();
    let len = bytes.len().min(255);
    let mut out = Vec::with_capacity((len + 4) & !3);
    out.push(len as u8);
    out.extend_from_slice(&bytes[..len]);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

fn channel_data_len(channels: &LayerChannels, ch_idx: usize) -> Result<u32> {
    let total = match channels {
        LayerChannels::Empty => 2usize,
        LayerChannels::SolidRow {
            row_bytes,
            row_count,
        } => 2 + 2 * row_count + row_bytes.len() * row_count,
        LayerChannels::Compressed { row_counts, data } => {
            2 + 2 * row_counts[ch_idx].len() + data[ch_idx].len()
        }
    };
    u32::try_from(total).map_err(|_| Error::Invalid("PSD channel exceeds u32".into()))
}

fn write_layer_and_mask_section(
    out: &mut Vec<u8>,
    layers: &[EncodedLayer],
    transparent: bool,
) -> Result<()> {
    let mut layer_info = Vec::new();
    let count_i16 =
        i16::try_from(layers.len()).map_err(|_| Error::Invalid("too many PSD layers".into()))?;
    let signed_count = if transparent { -count_i16 } else { count_i16 };
    layer_info.extend_from_slice(&signed_count.to_be_bytes());

    for layer in layers {
        for coord in layer.rect {
            layer_info.extend_from_slice(&coord.to_be_bytes());
        }
        layer_info.extend_from_slice(&(LAYER_CHANNEL_IDS.len() as u16).to_be_bytes());
        for (ch_idx, &ch_id) in LAYER_CHANNEL_IDS.iter().enumerate() {
            let len = channel_data_len(&layer.channels, ch_idx)?;
            layer_info.extend_from_slice(&ch_id.to_be_bytes());
            layer_info.extend_from_slice(&len.to_be_bytes());
        }
        layer_info.extend_from_slice(PSD_RESOURCE_SIG);
        layer_info.extend_from_slice(&layer.blend_key);
        layer_info.push(layer.opacity);
        layer_info.push(0u8);
        layer_info.push(if layer.visible {
            0u8
        } else {
            LAYER_FLAG_HIDDEN
        });
        layer_info.push(0u8);

        let pascal = padded_pascal_name(layer.name);
        let extra_len = (4 + 4 + pascal.len()) as u32;
        layer_info.extend_from_slice(&extra_len.to_be_bytes());
        layer_info.extend_from_slice(&0u32.to_be_bytes());
        layer_info.extend_from_slice(&0u32.to_be_bytes());
        layer_info.extend_from_slice(&pascal);
    }

    for layer in layers {
        match &layer.channels {
            LayerChannels::Empty => {
                for _ in 0..LAYER_CHANNEL_IDS.len() {
                    layer_info.extend_from_slice(&COMPRESSION_RAW.to_be_bytes());
                }
            }
            LayerChannels::SolidRow {
                row_bytes,
                row_count,
            } => {
                let row_len_be = (row_bytes.len() as u16).to_be_bytes();
                for _ in 0..LAYER_CHANNEL_IDS.len() {
                    layer_info.extend_from_slice(&COMPRESSION_PACKBITS.to_be_bytes());
                    for _ in 0..*row_count {
                        layer_info.extend_from_slice(&row_len_be);
                    }
                    for _ in 0..*row_count {
                        layer_info.extend_from_slice(row_bytes);
                    }
                }
            }
            LayerChannels::Compressed { row_counts, data } => {
                for ch_idx in 0..LAYER_CHANNEL_IDS.len() {
                    layer_info.extend_from_slice(&COMPRESSION_PACKBITS.to_be_bytes());
                    for &rc in &row_counts[ch_idx] {
                        layer_info.extend_from_slice(&rc.to_be_bytes());
                    }
                    layer_info.extend_from_slice(&data[ch_idx]);
                }
            }
        }
    }

    while layer_info.len() % 4 != 0 {
        layer_info.push(0u8);
    }

    let layer_info_len = u32::try_from(layer_info.len())
        .map_err(|_| Error::Invalid("PSD layer info exceeds u32".into()))?;
    let section_len = layer_info_len
        .checked_add(8)
        .ok_or_else(|| Error::Invalid("PSD layer section exceeds u32".into()))?;

    out.extend_from_slice(&section_len.to_be_bytes());
    out.extend_from_slice(&layer_info_len.to_be_bytes());
    out.extend_from_slice(&layer_info);
    out.extend_from_slice(&0u32.to_be_bytes());
    Ok(())
}

fn write_merged_composite_section(
    out: &mut Vec<u8>,
    composite: &Pixmap,
    transparent: bool,
) -> Result<()> {
    let w = composite.width() as usize;
    let h = composite.height() as usize;
    let num_channels = if transparent { 4usize } else { 3usize };
    let pixels = composite.pixels();

    let mut row_counts: Vec<u16> = Vec::with_capacity(h * num_channels);
    let mut channel_data: Vec<Vec<u8>> = (0..num_channels).map(|_| Vec::new()).collect();
    let mut scanline = vec![0u8; w];

    // adr:storyboard-drawing-export
    for (ch, ch_buf) in channel_data.iter_mut().enumerate() {
        for y in 0..h {
            let row = &pixels[y * w..(y + 1) * w];
            for (x, px) in row.iter().enumerate() {
                scanline[x] = if transparent {
                    let a = px.alpha();
                    let inv_a = 255 - a;
                    match ch {
                        0 => px.red().saturating_add(inv_a),
                        1 => px.green().saturating_add(inv_a),
                        2 => px.blue().saturating_add(inv_a),
                        _ => a,
                    }
                } else {
                    match ch {
                        0 => px.red(),
                        1 => px.green(),
                        _ => px.blue(),
                    }
                };
            }
            let before = ch_buf.len();
            packbits_encode_row(&scanline, ch_buf);
            let encoded_len = ch_buf.len() - before;
            let len_u16 = u16::try_from(encoded_len)
                .map_err(|_| Error::Invalid("PackBits composite row exceeds u16".into()))?;
            row_counts.push(len_u16);
        }
    }

    out.extend_from_slice(&COMPRESSION_PACKBITS.to_be_bytes());
    for rc in row_counts {
        out.extend_from_slice(&rc.to_be_bytes());
    }
    for ch_buf in channel_data {
        out.extend_from_slice(&ch_buf);
    }
    Ok(())
}

struct PsdCanvasSpec {
    width: u32,
    height: u32,
    dpi: u32,
    vb: [i32; 2],
    kind: SketchKind,
    scale: f64,
    include_guides: bool,
    transparent: bool,
}

fn assemble_psd(
    spec: &PsdCanvasSpec,
    layers: &[EncodedLayer],
    composite: &Pixmap,
) -> Result<Vec<u8>> {
    let num_channels: u16 = if spec.transparent { 4 } else { 3 };
    let resources = build_resources_section(
        spec.dpi,
        spec.vb,
        spec.kind,
        spec.scale,
        spec.include_guides,
    );
    let mut out = Vec::with_capacity(64 * 1024);

    out.extend_from_slice(PSD_SIGNATURE);
    out.extend_from_slice(&PSD_VERSION.to_be_bytes());
    out.extend_from_slice(&[0u8; 6]);
    out.extend_from_slice(&num_channels.to_be_bytes());
    out.extend_from_slice(&spec.height.to_be_bytes());
    out.extend_from_slice(&spec.width.to_be_bytes());
    out.extend_from_slice(&PSD_DEPTH_8BIT.to_be_bytes());
    out.extend_from_slice(&PSD_COLOR_MODE_RGB.to_be_bytes());

    out.extend_from_slice(&0u32.to_be_bytes());

    out.extend_from_slice(&(resources.len() as u32).to_be_bytes());
    out.extend_from_slice(&resources);

    write_layer_and_mask_section(&mut out, layers, spec.transparent)?;
    write_merged_composite_section(&mut out, composite, spec.transparent)?;

    Ok(out)
}

pub fn render_sketch_psd(
    sketch: &SketchDoc,
    underlay_jpeg: Option<&[u8]>,
    opts: &DrawingExportOptions,
) -> Result<Vec<u8>> {
    let (px_w, px_h, scale) = canvas_dimensions(sketch.vb, sketch.kind, sketch.aspect, opts.size)?;
    let transparent = opts.background == DrawingExportBackground::Transparent;
    let transform = Transform::from_scale(scale as f32, scale as f32);

    let mut composite = Pixmap::new(px_w, px_h)
        .ok_or_else(|| Error::Invalid("failed to allocate PSD composite surface".into()))?;
    let mut layers: Vec<EncodedLayer> = Vec::with_capacity(6);

    if !transparent {
        composite.fill(Color::WHITE);
        layers.push(make_paper_layer(px_w, px_h)?);
    }

    if opts.include_underlay
        && let Some(jpeg) = underlay_jpeg
    {
        let rgba = decode_jpeg_to_rgba(jpeg)?;
        let mut pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate PSD underlay surface".into()))?;
        paint_underlay_rgba_to_pixmap(&mut pm, rgba, sketch.vb, scale, 1.0)?;
        let opacity = pct_to_u8(sketch.underlay_opacity);
        let visible = sketch.underlay_visible;
        layers.push(encode_pixmap_layer(
            "Underlay",
            &pm,
            BLEND_NORMAL,
            opacity,
            visible,
        )?);
        composite_layer_onto(&mut composite, &pm, BLEND_NORMAL, opacity, visible);
    }

    let rough_strokes: Vec<&SketchStroke> = sketch
        .strokes
        .iter()
        .filter(|s| s.layer == SketchLayerId::Rough)
        .collect();
    if !rough_strokes.is_empty() {
        let mut pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate PSD draft surface".into()))?;
        paint_strokes_to_pixmap(&mut pm, &rough_strokes, transform, opts.blue_pencil);
        let opacity = pct_to_u8(sketch.layers.rough.opacity);
        let visible = sketch.layers.rough.visible;
        layers.push(encode_pixmap_layer(
            "Draft",
            &pm,
            BLEND_MULTIPLY,
            opacity,
            visible,
        )?);
        composite_layer_onto(&mut composite, &pm, BLEND_MULTIPLY, opacity, visible);
    }

    let ink_strokes: Vec<&SketchStroke> = sketch
        .strokes
        .iter()
        .filter(|s| s.layer == SketchLayerId::Ink)
        .collect();
    if !ink_strokes.is_empty() {
        let mut pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate PSD lines surface".into()))?;
        paint_strokes_to_pixmap(&mut pm, &ink_strokes, transform, false);
        let opacity = pct_to_u8(sketch.layers.ink.opacity);
        let visible = sketch.layers.ink.visible;
        layers.push(encode_pixmap_layer(
            "Lines",
            &pm,
            BLEND_MULTIPLY,
            opacity,
            visible,
        )?);
        composite_layer_onto(&mut composite, &pm, BLEND_MULTIPLY, opacity, visible);
    }

    if !sketch.frames.is_empty() {
        let any_frame_visible = sketch
            .frames
            .iter()
            .any(|f| layer_state(sketch, f.layer).visible);
        let frames_to_draw: Vec<&SketchFrame> = if any_frame_visible {
            sketch
                .frames
                .iter()
                .filter(|f| layer_state(sketch, f.layer).visible)
                .collect()
        } else {
            sketch.frames.iter().collect()
        };
        let mut pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate PSD frames surface".into()))?;
        paint_frames_to_pixmap(&mut pm, &frames_to_draw, transform);
        layers.push(encode_pixmap_layer(
            "Panel Frames",
            &pm,
            BLEND_MULTIPLY,
            255,
            any_frame_visible,
        )?);
        composite_layer_onto(&mut composite, &pm, BLEND_MULTIPLY, 255, any_frame_visible);
    }

    if opts.include_guides {
        let mut pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate PSD guides surface".into()))?;
        paint_guides_to_pixmap(&mut pm, sketch.vb, sketch.kind, transform, 1.0);
        layers.push(encode_pixmap_layer(
            "Guides",
            &pm,
            BLEND_MULTIPLY,
            GUIDE_OPACITY_U8,
            true,
        )?);
        composite_layer_onto(&mut composite, &pm, BLEND_MULTIPLY, GUIDE_OPACITY_U8, true);
    }

    if layers.is_empty() {
        layers.push(make_empty_layer("Draft", BLEND_MULTIPLY, 255, true));
    }

    assemble_psd(
        &PsdCanvasSpec {
            width: px_w,
            height: px_h,
            dpi: export_dpi(opts.size),
            vb: sketch.vb,
            kind: sketch.kind,
            scale,
            include_guides: opts.include_guides,
            transparent,
        },
        &layers,
        &composite,
    )
}

pub fn render_external_rough_psd(
    jpeg: &[u8],
    kind: SketchKind,
    aspect: SketchAspect,
    opts: &DrawingExportOptions,
) -> Result<Vec<u8>> {
    let vb = expected_vb(kind, aspect);
    let (px_w, px_h, scale) = canvas_dimensions(vb, kind, aspect, opts.size)?;
    let transparent = opts.background == DrawingExportBackground::Transparent;
    let transform = Transform::from_scale(scale as f32, scale as f32);

    let mut composite = Pixmap::new(px_w, px_h)
        .ok_or_else(|| Error::Invalid("failed to allocate PSD composite surface".into()))?;
    let mut layers: Vec<EncodedLayer> = Vec::with_capacity(3);

    if !transparent {
        composite.fill(Color::WHITE);
        layers.push(make_paper_layer(px_w, px_h)?);
    }

    let rgba = decode_jpeg_to_rgba(jpeg)?;
    let mut draft_pm = Pixmap::new(px_w, px_h)
        .ok_or_else(|| Error::Invalid("failed to allocate PSD draft surface".into()))?;
    paint_external_rough_rgba_to_pixmap(
        &mut draft_pm,
        rgba,
        vb,
        scale,
        opts.blue_pencil,
        transparent,
    )?;
    layers.push(encode_pixmap_layer(
        "Draft",
        &draft_pm,
        BLEND_MULTIPLY,
        255,
        true,
    )?);
    composite_layer_onto(&mut composite, &draft_pm, BLEND_MULTIPLY, 255, true);

    if opts.include_guides {
        let mut pm = Pixmap::new(px_w, px_h)
            .ok_or_else(|| Error::Invalid("failed to allocate PSD guides surface".into()))?;
        paint_guides_to_pixmap(&mut pm, vb, kind, transform, 1.0);
        layers.push(encode_pixmap_layer(
            "Guides",
            &pm,
            BLEND_MULTIPLY,
            GUIDE_OPACITY_U8,
            true,
        )?);
        composite_layer_onto(&mut composite, &pm, BLEND_MULTIPLY, GUIDE_OPACITY_U8, true);
    }

    assemble_psd(
        &PsdCanvasSpec {
            width: px_w,
            height: px_h,
            dpi: export_dpi(opts.size),
            vb,
            kind,
            scale,
            include_guides: opts.include_guides,
            transparent,
        },
        &layers,
        &composite,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{DrawingExportFolderMode, DrawingExportFormat, DrawingExportSize};
    use crate::core::storyboard::sketch::{SketchColor, SketchSize};

    #[derive(Debug)]
    struct ParsedLayer {
        name: String,
        rect: [i32; 4],
        blend: [u8; 4],
        opacity: u8,
        flags: u8,
        channels: Vec<(i16, Vec<u8>)>,
    }

    #[derive(Debug)]
    struct ParsedPsd {
        channels: u16,
        height: u32,
        width: u32,
        dpi_h: u32,
        dpi_v: u32,
        guides: Vec<(i32, u8)>,
        layer_count_raw: i16,
        layers: Vec<ParsedLayer>,
        composite_channels: Vec<Vec<u8>>,
    }

    fn read_u16(buf: &[u8], pos: &mut usize) -> u16 {
        let v = u16::from_be_bytes(buf[*pos..*pos + 2].try_into().unwrap());
        *pos += 2;
        v
    }

    fn read_i16(buf: &[u8], pos: &mut usize) -> i16 {
        let v = i16::from_be_bytes(buf[*pos..*pos + 2].try_into().unwrap());
        *pos += 2;
        v
    }

    fn read_u32(buf: &[u8], pos: &mut usize) -> u32 {
        let v = u32::from_be_bytes(buf[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        v
    }

    fn read_i32(buf: &[u8], pos: &mut usize) -> i32 {
        let v = i32::from_be_bytes(buf[*pos..*pos + 4].try_into().unwrap());
        *pos += 4;
        v
    }

    fn packbits_decode(src: &[u8], expected_len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(expected_len);
        let mut i = 0;
        while i < src.len() {
            let n = src[i] as i8;
            i += 1;
            assert_ne!(n, -128, "PackBits must never emit -128");
            if n >= 0 {
                let count = (n as usize) + 1;
                out.extend_from_slice(&src[i..i + count]);
                i += count;
            } else {
                let count = (1 - n as isize) as usize;
                let byte = src[i];
                i += 1;
                for _ in 0..count {
                    out.push(byte);
                }
            }
        }
        assert_eq!(out.len(), expected_len);
        out
    }

    fn parse_psd(buf: &[u8]) -> ParsedPsd {
        let mut pos = 0;
        assert_eq!(&buf[0..4], b"8BPS");
        pos += 4;
        assert_eq!(read_u16(buf, &mut pos), 1);
        assert_eq!(&buf[pos..pos + 6], &[0u8; 6]);
        pos += 6;
        let channels = read_u16(buf, &mut pos);
        let height = read_u32(buf, &mut pos);
        let width = read_u32(buf, &mut pos);
        assert_eq!(read_u16(buf, &mut pos), 8);
        assert_eq!(read_u16(buf, &mut pos), 3);

        assert_eq!(read_u32(buf, &mut pos), 0);

        let res_len = read_u32(buf, &mut pos) as usize;
        let res_end = pos + res_len;
        let mut dpi_h = 0;
        let mut dpi_v = 0;
        let mut guides = Vec::new();
        while pos < res_end {
            assert_eq!(&buf[pos..pos + 4], b"8BIM");
            pos += 4;
            let id = read_u16(buf, &mut pos);
            let name_len = buf[pos] as usize;
            pos += 1 + name_len;
            if (1 + name_len) % 2 == 1 {
                pos += 1;
            }
            let data_len = read_u32(buf, &mut pos) as usize;
            let data = &buf[pos..pos + data_len];
            pos += data_len;
            if data_len % 2 == 1 {
                assert_eq!(buf[pos], 0);
                pos += 1;
            }
            if id == RES_ID_RESOLUTION_INFO {
                assert_eq!(data_len, 16);
                dpi_h = u32::from_be_bytes(data[0..4].try_into().unwrap()) >> 16;
                dpi_v = u32::from_be_bytes(data[8..12].try_into().unwrap()) >> 16;
            } else if id == RES_ID_GRID_AND_GUIDES {
                let mut gpos = 0;
                assert_eq!(read_u32(data, &mut gpos), 1);
                let _gh = read_u32(data, &mut gpos);
                let _gv = read_u32(data, &mut gpos);
                let count = read_u32(data, &mut gpos) as usize;
                assert_eq!(data_len, 16 + count * 5);
                for _ in 0..count {
                    let loc = read_i32(data, &mut gpos);
                    let dir = data[gpos];
                    gpos += 1;
                    guides.push((loc, dir));
                }
            }
        }
        assert_eq!(pos, res_end);

        let sec4_len = read_u32(buf, &mut pos) as usize;
        let sec4_end = pos + sec4_len;
        let layer_info_len = read_u32(buf, &mut pos) as usize;
        assert_eq!(layer_info_len % 4, 0);
        let layer_info_end = pos + layer_info_len;
        let layer_count_raw = read_i16(buf, &mut pos);
        let layer_count = layer_count_raw.unsigned_abs() as usize;

        let mut meta = Vec::with_capacity(layer_count);
        for _ in 0..layer_count {
            let rect = [
                read_i32(buf, &mut pos),
                read_i32(buf, &mut pos),
                read_i32(buf, &mut pos),
                read_i32(buf, &mut pos),
            ];
            let ch_count = read_u16(buf, &mut pos) as usize;
            let mut ch_info = Vec::with_capacity(ch_count);
            for _ in 0..ch_count {
                let id = read_i16(buf, &mut pos);
                let len = read_u32(buf, &mut pos) as usize;
                ch_info.push((id, len));
            }
            assert_eq!(&buf[pos..pos + 4], b"8BIM");
            pos += 4;
            let blend: [u8; 4] = buf[pos..pos + 4].try_into().unwrap();
            pos += 4;
            let opacity = buf[pos];
            let _clip = buf[pos + 1];
            let flags = buf[pos + 2];
            let _filler = buf[pos + 3];
            pos += 4;
            let extra_len = read_u32(buf, &mut pos) as usize;
            let extra_end = pos + extra_len;
            let mask_len = read_u32(buf, &mut pos) as usize;
            pos += mask_len;
            let ranges_len = read_u32(buf, &mut pos) as usize;
            pos += ranges_len;
            let nlen = buf[pos] as usize;
            let name = String::from_utf8(buf[pos + 1..pos + 1 + nlen].to_vec()).unwrap();
            pos = extra_end;
            meta.push((name, rect, blend, opacity, flags, ch_info));
        }

        let mut layers = Vec::with_capacity(layer_count);
        for (name, rect, blend, opacity, flags, ch_info) in meta {
            let rect_h = (rect[2] - rect[0]).max(0) as usize;
            let rect_w = (rect[3] - rect[1]).max(0) as usize;
            let mut decoded_channels = Vec::with_capacity(ch_info.len());
            for (ch_id, ch_len) in ch_info {
                let ch_start = pos;
                let comp = read_u16(buf, &mut pos);
                if rect_h == 0 || rect_w == 0 {
                    assert_eq!(comp, COMPRESSION_RAW);
                    assert_eq!(ch_len, 2);
                    decoded_channels.push((ch_id, Vec::new()));
                } else {
                    assert_eq!(comp, COMPRESSION_PACKBITS);
                    let mut row_lens = Vec::with_capacity(rect_h);
                    for _ in 0..rect_h {
                        row_lens.push(read_u16(buf, &mut pos) as usize);
                    }
                    let mut plane = Vec::with_capacity(rect_w * rect_h);
                    for rl in row_lens {
                        plane.extend_from_slice(&packbits_decode(&buf[pos..pos + rl], rect_w));
                        pos += rl;
                    }
                    assert_eq!(pos - ch_start, ch_len);
                    decoded_channels.push((ch_id, plane));
                }
            }
            layers.push(ParsedLayer {
                name,
                rect,
                blend,
                opacity,
                flags,
                channels: decoded_channels,
            });
        }

        while pos < layer_info_end {
            assert_eq!(buf[pos], 0);
            pos += 1;
        }
        assert_eq!(read_u32(buf, &mut pos), 0);
        assert_eq!(pos, sec4_end);

        let comp = read_u16(buf, &mut pos);
        assert_eq!(comp, COMPRESSION_PACKBITS);
        let mut comp_row_lens = Vec::with_capacity(height as usize * channels as usize);
        for _ in 0..(height as usize * channels as usize) {
            comp_row_lens.push(read_u16(buf, &mut pos) as usize);
        }
        let mut composite_channels = Vec::with_capacity(channels as usize);
        for ch in 0..channels as usize {
            let mut plane = Vec::with_capacity((width * height) as usize);
            for y in 0..height as usize {
                let rl = comp_row_lens[ch * height as usize + y];
                plane.extend_from_slice(&packbits_decode(&buf[pos..pos + rl], width as usize));
                pos += rl;
            }
            composite_channels.push(plane);
        }
        assert_eq!(pos, buf.len());

        ParsedPsd {
            channels,
            height,
            width,
            dpi_h,
            dpi_v,
            guides,
            layer_count_raw,
            layers,
            composite_channels,
        }
    }

    fn sample_jpeg(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
        let mut cur = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut cur, image::ImageFormat::Jpeg)
            .unwrap();
        cur.into_inner()
    }

    fn base_opts() -> DrawingExportOptions {
        DrawingExportOptions {
            format: DrawingExportFormat::Psd,
            blue_pencil: true,
            include_guides: true,
            include_underlay: false,
            include_empty_pages: true,
            background: DrawingExportBackground::WhitePaper,
            size: DrawingExportSize::Print300,
            folder_mode: DrawingExportFolderMode::AddMissing,
        }
    }

    #[test]
    fn packbits_roundtrips_edge_cases() {
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![42],
            vec![7, 7],
            vec![7, 7, 7],
            vec![1, 2, 3, 4, 5],
            vec![1, 2, 2, 3, 4],
            vec![0xFF; 4300],
            (0..4300).map(|i| (i % 251) as u8).collect(),
            [vec![9; 130], vec![1, 2, 3], vec![8; 260]].concat(),
        ];
        for src in cases {
            let mut enc = Vec::new();
            packbits_encode_row(&src, &mut enc);
            let dec = packbits_decode(&enc, src.len());
            assert_eq!(dec, src);
        }
    }

    #[test]
    fn psd_dimensions_guides_and_layer_stack_verify() {
        let mut doc = SketchDoc::empty(
            "sk-000000000001".into(),
            SketchKind::Page,
            SketchAspect::MangaB5,
        );
        doc.strokes.push(SketchStroke {
            id: "s-1".into(),
            layer: SketchLayerId::Rough,
            color: SketchColor::Black,
            size: SketchSize::Med,
            pts: vec![[300, 400, 200], [500, 400, 200]],
        });
        doc.strokes.push(SketchStroke {
            id: "s-2".into(),
            layer: SketchLayerId::Ink,
            color: SketchColor::Black,
            size: SketchSize::Fine,
            pts: vec![[300, 600, 200], [500, 600, 200]],
        });
        doc.frames.push(SketchFrame {
            id: "f-1".into(),
            layer: SketchLayerId::Ink,
            x: 200,
            y: 200,
            w: 600,
            h: 800,
            poly: None,
        });

        let opts = base_opts();
        let bytes1 = render_sketch_psd(&doc, None, &opts).unwrap();
        let bytes2 = render_sketch_psd(&doc, None, &opts).unwrap();
        assert_eq!(bytes1, bytes2, "PSD output must be deterministic");

        let parsed = parse_psd(&bytes1);
        assert_eq!((parsed.width, parsed.height), (2150, 3040));
        assert_eq!(parsed.channels, 3);
        assert_eq!((parsed.dpi_h, parsed.dpi_v), (300, 300));
        assert_eq!(parsed.guides.len(), 8);
        assert_eq!(parsed.guides[0], (4128, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.guides[1], (64672, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.guides[3], (93155, GUIDE_DIR_HORIZONTAL));
        assert_eq!(parsed.guides[4], (7568, GUIDE_DIR_VERTICAL));

        let names: Vec<&str> = parsed.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Paper", "Draft", "Lines", "Panel Frames", "Guides"]
        );
        assert_eq!(parsed.layer_count_raw, 5);
        assert_eq!(parsed.layers[0].blend, BLEND_NORMAL);
        assert_eq!(parsed.layers[1].blend, BLEND_MULTIPLY);
        assert_eq!(parsed.layers[1].opacity, pct_to_u8(70));
        assert_eq!(parsed.layers[4].opacity, GUIDE_OPACITY_U8);
        assert_eq!(parsed.layers[4].flags, 0);

        let draft = &parsed.layers[1];
        let a_plane = &draft.channels[0].1;
        let r_plane = &draft.channels[1].1;
        let g_plane = &draft.channels[2].1;
        let b_plane = &draft.channels[3].1;
        let opaque_idx = a_plane.iter().position(|&a| a == 255).unwrap();
        assert_eq!(
            (
                r_plane[opaque_idx],
                g_plane[opaque_idx],
                b_plane[opaque_idx]
            ),
            (43, 127, 255)
        );
    }

    #[test]
    fn psd_spread_guides_hidden_underlay_and_transparent_composite() {
        let mut doc = SketchDoc::empty(
            "sk-000000000002".into(),
            SketchKind::Spread,
            SketchAspect::MangaB5,
        );
        doc.underlay = Some("ref.jpg".into());
        doc.underlay_visible = false;
        doc.underlay_opacity = 40;
        doc.strokes.push(SketchStroke {
            id: "s-1".into(),
            layer: SketchLayerId::Rough,
            color: SketchColor::Black,
            size: SketchSize::Bold,
            pts: vec![[500, 500, 220], [600, 500, 220]],
        });

        let underlay = sample_jpeg(64, 64, [20, 200, 20]);
        let mut opts = base_opts();
        opts.background = DrawingExportBackground::Transparent;
        opts.include_underlay = true;
        opts.size = DrawingExportSize::Screen1600;

        let bytes = render_sketch_psd(&doc, Some(&underlay), &opts).unwrap();
        let parsed = parse_psd(&bytes);
        assert_eq!((parsed.width, parsed.height), (1600, 1131));
        assert_eq!(parsed.channels, 4);
        assert_eq!((parsed.dpi_h, parsed.dpi_v), (72, 72));
        assert_eq!(parsed.guides.len(), 9);
        assert_eq!(parsed.guides[0], (1536, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.guides[4], (2816, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.guides[8], (25600, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.layer_count_raw, -3);

        let names: Vec<&str> = parsed.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["Underlay", "Draft", "Guides"]);
        assert_ne!(parsed.layers[0].flags & LAYER_FLAG_HIDDEN, 0);
        assert_eq!(parsed.layers[0].opacity, pct_to_u8(40));

        assert_eq!(parsed.composite_channels[0][0], 255);
        assert_eq!(parsed.composite_channels[1][0], 255);
        assert_eq!(parsed.composite_channels[2][0], 255);
        assert_eq!(parsed.composite_channels[3][0], 0);

        let semi_idx = parsed.composite_channels[3]
            .iter()
            .position(|&a| a > 0 && a < 255)
            .expect("anti-aliased stroke must have semi-transparent edge pixels");
        let a = parsed.composite_channels[3][semi_idx];
        assert!(parsed.composite_channels[0][semi_idx] >= 255 - a);
        assert!(parsed.composite_channels[1][semi_idx] >= 255 - a);
        assert!(parsed.composite_channels[2][semi_idx] >= 255 - a);
    }

    #[test]
    fn psd_empty_transparent_no_guides_emits_fallback_draft_layer() {
        let doc = SketchDoc::empty(
            "sk-000000000003".into(),
            SketchKind::Page,
            SketchAspect::ComicUs,
        );
        let mut opts = base_opts();
        opts.background = DrawingExportBackground::Transparent;
        opts.include_guides = false;
        opts.size = DrawingExportSize::Screen1600;

        let bytes = render_sketch_psd(&doc, None, &opts).unwrap();
        let parsed = parse_psd(&bytes);
        assert_eq!((parsed.width, parsed.height), (1067, 1600));
        assert_eq!(parsed.guides.len(), 0);
        assert_eq!(parsed.layer_count_raw, -1);
        assert_eq!(parsed.layers.len(), 1);
        assert_eq!(parsed.layers[0].name, "Draft");
        assert_eq!(parsed.layers[0].rect, [0, 0, 0, 0]);
    }

    #[test]
    fn psd_external_jpeg_renders_paper_draft_guides() {
        let jpg = sample_jpeg(100, 140, [40, 40, 40]);
        let mut opts = base_opts();
        opts.size = DrawingExportSize::Screen1600;
        let bytes = render_external_rough_psd(&jpg, SketchKind::Page, SketchAspect::MangaB5, &opts)
            .unwrap();
        let parsed = parse_psd(&bytes);
        let names: Vec<&str> = parsed.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["Paper", "Draft", "Guides"]);
        assert_eq!(parsed.layers[1].blend, BLEND_MULTIPLY);
    }

    #[test]
    fn psd_print300_spread_comic_us_exact_guides() {
        let doc = SketchDoc::empty(
            "sk-000000000004".into(),
            SketchKind::Spread,
            SketchAspect::ComicUs,
        );
        let opts = base_opts();
        let bytes = render_sketch_psd(&doc, None, &opts).unwrap();
        let parsed = parse_psd(&bytes);
        assert_eq!((parsed.width, parsed.height), (4000, 3000));
        assert_eq!(parsed.guides[0], (3840, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.guides[4], (7040, GUIDE_DIR_VERTICAL));
        assert_eq!(parsed.guides[8], (64000, GUIDE_DIR_VERTICAL));
    }

    #[test]
    fn psd_oracle_blake3_byte_pin_matches_receipt() {
        let receipt_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/psd-oracle-receipt.json");
        let raw = std::fs::read_to_string(&receipt_path).expect("read psd-oracle-receipt.json");
        let receipt: serde_json::Value =
            serde_json::from_str(&raw).expect("parse psd-oracle-receipt.json");
        let pins = receipt["tier1_pins"]
            .as_object()
            .expect("tier1_pins object");

        let mut d1 = SketchDoc::empty(
            "sk-000000000101".into(),
            SketchKind::Page,
            SketchAspect::MangaB5,
        );
        d1.strokes.push(SketchStroke {
            id: "s-0194f1a2b300000000000101".into(),
            layer: SketchLayerId::Rough,
            color: SketchColor::Black,
            size: SketchSize::Med,
            pts: vec![[180, 220, 200], [520, 480, 220]],
        });
        d1.strokes.push(SketchStroke {
            id: "s-0194f1a2b300000000000102".into(),
            layer: SketchLayerId::Ink,
            color: SketchColor::Black,
            size: SketchSize::Bold,
            pts: vec![[220, 620, 230], [740, 880, 240]],
        });
        d1.frames.push(SketchFrame {
            id: "f-0194f1a2b300000000000101".into(),
            layer: SketchLayerId::Ink,
            x: 120,
            y: 140,
            w: 760,
            h: 1100,
            poly: None,
        });
        let mut o1 = base_opts();
        o1.size = DrawingExportSize::Screen1600;
        o1.include_underlay = false;
        let b1 = render_sketch_psd(&d1, None, &o1).unwrap();

        let d2 = SketchDoc::empty(
            "sk-000000000102".into(),
            SketchKind::Page,
            SketchAspect::ComicUs,
        );
        let mut o2 = base_opts();
        o2.size = DrawingExportSize::Screen1600;
        o2.background = DrawingExportBackground::Transparent;
        o2.blue_pencil = false;
        o2.include_guides = false;
        o2.include_underlay = false;
        let b2 = render_sketch_psd(&d2, None, &o2).unwrap();

        let mut img = image::RgbImage::new(160, 224);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let r = 42u8.wrapping_add((x % 200) as u8);
            let g = 42u8.wrapping_mul(3).wrapping_add((y % 200) as u8);
            let b = 180u8.wrapping_sub(((x + y) % 120) as u8);
            *px = image::Rgb([r, g, b]);
        }
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80)
            .encode_image(&img)
            .unwrap();
        let b3 =
            render_external_rough_psd(&jpg, SketchKind::Page, SketchAspect::MangaB5, &o1).unwrap();

        let mut d4 = SketchDoc::empty(
            "sk-000000000104".into(),
            SketchKind::Spread,
            SketchAspect::MangaB5,
        );
        d4.underlay = Some("pin-ul.jpg".into());
        d4.underlay_visible = true;
        d4.underlay_opacity = 50;
        d4.layers = crate::core::storyboard::sketch::SketchLayers {
            rough: SketchLayerState {
                visible: false,
                opacity: 60,
            },
            ink: SketchLayerState {
                visible: true,
                opacity: 85,
            },
        };
        d4.strokes.push(SketchStroke {
            id: "s-0194f1a2b300000000000104".into(),
            layer: SketchLayerId::Rough,
            color: SketchColor::Blue,
            size: SketchSize::Fine,
            pts: vec![[220, 220, 180], [900, 700, 200]],
        });
        d4.strokes.push(SketchStroke {
            id: "s-0194f1a2b300000000000105".into(),
            layer: SketchLayerId::Ink,
            color: SketchColor::Black,
            size: SketchSize::Med,
            pts: vec![[300, 320, 200], [1640, 1080, 220]],
        });
        d4.frames.push(SketchFrame {
            id: "f-0194f1a2b300000000000104".into(),
            layer: SketchLayerId::Ink,
            x: 160,
            y: 160,
            w: 760,
            h: 1060,
            poly: Some(vec![[160, 160], [920, 200], [880, 1220], [160, 1180]]),
        });
        let mut ul_img = image::RgbImage::new(240, 170);
        for (x, y, px) in ul_img.enumerate_pixels_mut() {
            let r = 55u8.wrapping_add((x % 200) as u8);
            let g = 55u8.wrapping_mul(3).wrapping_add((y % 200) as u8);
            let b = 180u8.wrapping_sub(((x + y) % 120) as u8);
            *px = image::Rgb([r, g, b]);
        }
        let mut ul_jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut ul_jpg, 80)
            .encode_image(&ul_img)
            .unwrap();
        let mut o4 = base_opts();
        o4.size = DrawingExportSize::Screen1600;
        o4.background = DrawingExportBackground::Transparent;
        o4.include_underlay = true;
        let b4 = render_sketch_psd(&d4, Some(&ul_jpg), &o4).unwrap();

        let computed = [
            ("screen1600_manga_paper_blue_guides", b1),
            ("screen1600_empty_transparent_fallback", b2),
            ("screen1600_external_jpeg_paper_guides", b3),
            ("screen1600_spread_transparent_underlay_poly_hidden", b4),
        ];
        for (name, bytes) in computed {
            let got = blake3::hash(&bytes).to_hex().to_string();
            let want = pins.get(name).and_then(|v| v.as_str()).unwrap_or_default();
            assert_eq!(
                got, want,
                "PSD output bytes changed for {name} — run `scripts/qa-psd-oracle.sh`, open the generated PSDs once in Krita/CSP, and refresh `src-tauri/tests/psd-oracle-receipt.json`."
            );
        }
    }
}
