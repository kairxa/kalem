use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use base64::Engine as _;
use kalem_lib::core::export::{self, compile_to};
use kalem_lib::core::fs::StdFs;
use kalem_lib::core::model::{
    Alias, AliasCase, CodexKind, CompileFormat, DrawingExportBackground, DrawingExportFolderMode,
    DrawingExportFormat, DrawingExportOptions, DrawingExportSize, NodeKind, ProjectTemplate,
    RoughAttachInput,
};
use kalem_lib::core::project::Project;
use kalem_lib::core::storyboard::sketch::{
    SketchAspect, SketchColor, SketchFrame, SketchKind, SketchLayerId, SketchSize, SketchStroke,
};
use serde_json::{Value, json};

#[cfg(target_os = "linux")]
fn peak_rss_kib() -> Option<u64> {
    let raw = fs::read_to_string("/proc/self/status").ok()?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn peak_rss_kib() -> Option<u64> {
    None
}

fn make_scene_body(idx: usize) -> String {
    let mut out = String::with_capacity(3_400);
    let paragraph = concat!(
        "The evening ferry crossed the dark strait while Mira and Ren checked the harbour ledger ",
        "beneath the flickering brass lamps of the upper deck, counting forty barrels of salt, ",
        "three crates of inkstone, and a locked cedar chest bound for the eastern breakwater ",
        "before the tide shifted toward the outer islands at midnight. "
    );
    for p in 0..10 {
        out.push_str(paragraph);
        if p == 4 {
            out.push_str(&format!("See archive entry[^fn_{idx}]."));
        }
        out.push_str("\n\n");
    }
    out.push_str(&format!(
        "[^fn_{idx}]: Ledger remark {idx} logged at the outer harbour.\n"
    ));
    out
}

fn make_underlay_jpeg() -> Vec<u8> {
    let mut img = image::RgbImage::new(1132, 1600);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = image::Rgb([((x * 3 + y) % 240) as u8, ((x + y * 2) % 240) as u8, 200]);
    }
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 75);
    enc.encode_image(&img).unwrap();
    out
}

#[cfg(feature = "publish")]
fn run_publish_html_batch(project: &mut Project) -> (usize, usize, u64) {
    use kalem_lib::core::export::publish_html::{
        AssetCompileCache, PublishProjectSnapshot, compile_chapter,
    };
    use std::collections::{BTreeMap, HashSet};

    let t0 = Instant::now();
    let snap = PublishProjectSnapshot::from_project(project).unwrap();
    let published_ids: HashSet<String> = snap
        .plan
        .chapters
        .iter()
        .map(|c| c.node_id.clone())
        .collect();
    let mut asset_cache = AssetCompileCache::default();
    let mut out_assets = BTreeMap::new();
    let mut total_bytes = 0usize;

    for ch in &snap.plan.chapters {
        let mut owned: Vec<(&str, Option<&str>, &str)> = Vec::with_capacity(ch.scene_ids.len());
        for sid in &ch.scene_ids {
            if let Some((path, body)) = snap.scene_docs.get(sid) {
                owned.push((path.as_str(), None, body.as_str()));
            }
        }
        let compiled = compile_chapter(
            ch,
            &owned,
            &snap.project_file.lang,
            &published_ids,
            &snap.plan,
            &StdFs,
            &snap.root,
            5_000_000,
            &mut asset_cache,
            &mut out_assets,
        )
        .unwrap();
        total_bytes += compiled.html.len();
    }
    (
        snap.plan.chapters.len(),
        total_bytes,
        t0.elapsed().as_millis() as u64,
    )
}

#[cfg(not(feature = "publish"))]
fn run_publish_html_batch(_project: &mut Project) -> (usize, usize, u64) {
    (0, 0, 0)
}

fn run_prose_phase(out_dir: &Path) -> Value {
    let t_setup = Instant::now();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("torture-novel");
    let mut project = Project::create(&root, "Torture Novel").unwrap();
    let ms_id = project.binder_tree().unwrap().manuscript.id.clone();

    for c in 0..200usize {
        let kind = match c % 4 {
            0 => CodexKind::Character,
            1 => CodexKind::Place,
            2 => CodexKind::Item,
            _ => CodexKind::Lore,
        };
        let title = format!("Entity {c:03}");
        let alias = Alias {
            text: format!("Alias {c:03}"),
            case: AliasCase::Insensitive,
            disabled: false,
        };
        project.codex_create(kind, &title, &[alias], None).unwrap();
    }

    let mut total_words = 0usize;
    for ch in 0..30usize {
        let folder = project
            .node_create(
                &ms_id,
                NodeKind::Folder,
                &format!("Chapter {:02}", ch + 1),
                None,
                None,
            )
            .unwrap();
        for s in 0..10usize {
            let idx = ch * 10 + s;
            let scene = project
                .node_create(
                    &folder.id,
                    NodeKind::Doc,
                    &format!("Scene {:03}", idx + 1),
                    None,
                    None,
                )
                .unwrap();
            let doc = project.doc_read(&scene.id).unwrap();
            let body = make_scene_body(idx);
            total_words += body.split_whitespace().count();
            project.doc_write(&scene.id, &body, &doc.hash).unwrap();
        }
    }
    let setup_ms = t_setup.elapsed().as_millis() as u64;

    let formats = [
        (CompileFormat::Md, "torture.md"),
        (CompileFormat::Html, "torture.html"),
        (CompileFormat::Docx, "torture.docx"),
        (CompileFormat::Epub, "torture.epub"),
        (CompileFormat::Pdf, "torture.pdf"),
    ];
    let fonts = export::pdf::bundled_fonts();
    let mut fmt_stats = serde_json::Map::new();
    for (fmt, fname) in formats {
        let t0 = Instant::now();
        let preset = export::default_preset(fmt);
        let input = project.compile_input(&preset).unwrap();
        let dest = out_dir.join(fname);
        let res = compile_to(&input, &preset, &dest, &StdFs, fonts, 1, &mut |_| {}).unwrap();
        let ms = t0.elapsed().as_millis() as u64;
        println!(
            "qa_torture prose {fname}: {} bytes in {ms}ms (pages={:?})",
            res.bytes, res.pages
        );
        fmt_stats.insert(
            fname.to_string(),
            json!({ "bytes": res.bytes, "ms": ms, "pages": res.pages }),
        );
    }

    let (pub_chapters, pub_bytes, pub_ms) = run_publish_html_batch(&mut project);
    println!("qa_torture publish_html: {pub_chapters} chapters, {pub_bytes} bytes in {pub_ms}ms");

    json!({
        "scenes": 300,
        "codex": 200,
        "footnotes": 300,
        "words": total_words,
        "setup_ms": setup_ms,
        "formats": fmt_stats,
        "publish_html": {
            "enabled": cfg!(feature = "publish"),
            "chapters": pub_chapters,
            "bytes": pub_bytes,
            "ms": pub_ms,
        },
        "peak_rss_kib": peak_rss_kib(),
    })
}

fn run_psd_phase(out_dir: &Path) -> Value {
    let t_setup = Instant::now();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("torture-manga");
    let mut project = Project::create_options(
        &root,
        "Torture Manga",
        Some(ProjectTemplate::Comic),
        Some("en"),
    )
    .unwrap();
    let ch_id = project.binder_tree().unwrap().manuscript.children[0]
        .id
        .clone();

    let underlay_jpg = make_underlay_jpeg();
    let attached = project
        .storyboard_attach_rough(
            &ch_id,
            RoughAttachInput::Bytes {
                name: "underlay-1600.jpg".into(),
                data_b64: base64::engine::general_purpose::STANDARD.encode(&underlay_jpg),
            },
        )
        .unwrap();
    let underlay_leaf = attached.asset.path.rsplit('/').next().unwrap().to_string();

    let mut body = String::new();
    for page in 0..40usize {
        let mut created = project
            .storyboard_sketch_create(
                SketchKind::Page,
                SketchAspect::MangaB5,
                Some(underlay_leaf.clone()),
                None,
                None,
            )
            .unwrap();
        for s in 0..100u32 {
            let x0 = 120 + ((s * 31 + page as u32 * 13) % 700) as i32;
            let y0 = 140 + ((s * 47 + page as u32 * 19) % 1080) as i32;
            created.sketch.strokes.push(SketchStroke {
                id: format!("s-0194f1a2b300{:04x}{:08x}", page, s),
                layer: if s % 2 == 0 {
                    SketchLayerId::Rough
                } else {
                    SketchLayerId::Ink
                },
                color: if s % 3 == 0 {
                    SketchColor::Blue
                } else {
                    SketchColor::Black
                },
                size: SketchSize::Med,
                pts: vec![
                    [x0, y0, 180],
                    [x0 + 60, y0 + 35, 220],
                    [x0 + 110, y0 + 80, 170],
                ],
            });
        }
        created.sketch.frames.push(SketchFrame {
            id: format!("f-0194f1a2b300{:04x}00000001", page),
            layer: SketchLayerId::Ink,
            x: 110,
            y: 120,
            w: 780,
            h: 520,
            poly: Some(vec![[110, 130], [890, 120], [860, 640], [120, 610]]),
        });
        created.sketch.frames.push(SketchFrame {
            id: format!("f-0194f1a2b300{:04x}00000002", page),
            layer: SketchLayerId::Ink,
            x: 110,
            y: 680,
            w: 780,
            h: 600,
            poly: Some(vec![[120, 680], [860, 710], [890, 1280], [110, 1260]]),
        });
        project
            .storyboard_sketch_save(&created.rel_path, created.sketch, &created.rev_hash)
            .unwrap();
        body.push_str(&format!(
            "## Page \u{2014} Page {:02}\n![rough](../{})\n\n### Panel\nAction beat {page}.\n\n",
            page + 1,
            created.rel_path
        ));
    }
    let doc = project.doc_read(&ch_id).unwrap();
    project.doc_write(&ch_id, &body, &doc.hash).unwrap();
    let setup_ms = t_setup.elapsed().as_millis() as u64;

    let psd_parent = out_dir.join("psd-batch");
    fs::create_dir_all(&psd_parent).unwrap();
    let opts = DrawingExportOptions {
        format: DrawingExportFormat::Psd,
        blue_pencil: true,
        include_guides: true,
        include_underlay: true,
        include_empty_pages: false,
        background: DrawingExportBackground::WhitePaper,
        size: DrawingExportSize::Print300,
        folder_mode: DrawingExportFolderMode::AddMissing,
    };

    let t_export = Instant::now();
    let res = project
        .storyboard_export_drawing_to_parent(&ch_id, &psd_parent, &opts, Some("en"))
        .unwrap();
    let export_ms = t_export.elapsed().as_millis() as u64;
    assert_eq!(res.written, 40);

    let mut total_bytes = 0u64;
    for entry in fs::read_dir(&res.output_path).unwrap() {
        total_bytes += entry.unwrap().metadata().unwrap().len();
    }
    let peak_kib = peak_rss_kib();
    println!(
        "qa_torture psd_batch: {} pages, {} MiB total in {export_ms}ms (peak VmHWM={:?} KiB)",
        res.written,
        total_bytes / (1024 * 1024),
        peak_kib
    );

    json!({
        "pages": res.written,
        "setup_ms": setup_ms,
        "export_ms": export_ms,
        "total_bytes": total_bytes,
        "peak_rss_kib": peak_kib,
    })
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut custom_out: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--out-dir" && i + 1 < args.len() {
            custom_out = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else {
            i += 1;
        }
    }

    let _tmp_guard;
    let out_dir = if let Some(dir) = custom_out {
        fs::create_dir_all(&dir).unwrap();
        dir
    } else {
        _tmp_guard = tempfile::tempdir().unwrap();
        _tmp_guard.path().to_path_buf()
    };

    let t_all = Instant::now();
    let prose = run_prose_phase(&out_dir);
    let psd = run_psd_phase(&out_dir);
    let summary = json!({
        "total_ms": t_all.elapsed().as_millis() as u64,
        "peak_rss_kib": peak_rss_kib(),
        "prose": prose,
        "psd_batch": psd,
    });
    fs::write(
        out_dir.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();
    println!(
        "qa_torture summary: {}",
        serde_json::to_string(&summary).unwrap()
    );
}
